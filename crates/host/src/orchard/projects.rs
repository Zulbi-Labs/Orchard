//! Orchard's own copy of each project, and the owner's repository beside it.

use std::{
    collections::BTreeSet,
    io,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use orchard_core::{RunFor, identity};
use orchard_runner::{
    Branch, Chosen, Commit, Error, Project, Repository, Size, move_away, remove_what_moved,
};
use orchard_store::{
    self as store, Deleted, Given, HowToTry, LogKind, Owed, ProjectView, UpstreamView, Worker,
};

use tokio::{
    sync::{OwnedMutexGuard, OwnedRwLockReadGuard, OwnedRwLockWriteGuard, RwLock},
    time::{Instant, timeout},
};

use super::{
    Orchard, Reply, SPACE, blocking,
    disk_room::{note_copy_of, refused as no_room},
    fault, lock,
    merges::{Attempt, Done},
    owner::{outdated, refused},
    places, runner, sentence, show,
};
use crate::types::{CheckCommand, CheckState, Problem, ProjectIdentity, Refusal, Trial};

/// How long the newest commit of a base branch is believed for showing it. Before work starts it
/// is always read again.
const FRESH: Duration = Duration::from_secs(3);

/// How long a page waits for it.
const SOON: Duration = Duration::from_secs(5);

/// How long the tap that deletes a project waits for the looks into its folders.
const LOOKS_END: Duration = Duration::from_secs(10);

#[derive(Clone)]
pub struct Head {
    done: Done,
    /// Something changed since, so nobody goes by it. It is only still shown.
    forgotten: bool,
    /// The settings that it was read by.
    pub base: String,
    pub upstream: Option<UpstreamView>,
    /// Each branch by itself. The other one is empty if there is none, or it was never read.
    pub own: Reply<String>,
    pub theirs: Reply<Option<String>>,
    /// The newer one of the two, where new work starts.
    pub commit: Reply<String>,
    /// Why there is no newer one, if each has something of its own.
    pub apart: Option<String>,
}

impl Head {
    /// Whether it was read by the present settings.
    fn is_of(&self, project: &ProjectView) -> bool {
        self.base == project.base && self.upstream == project.upstream
    }
}

const MOST_CHECKS: usize = 32;

fn refuse<T>(why: impl Into<String>) -> Reply<T> {
    Err(Refusal::new(Problem::Invalid, why))
}

/// The real path of a folder the owner typed. Refuses odd cases in plain words.
pub fn real_folder(repo: &str) -> Reply<PathBuf> {
    let path = Path::new(repo);
    if !path.is_absolute() {
        return refuse("Enter the full path of the repository, starting with \"/\".");
    }
    let Ok(real) = path.canonicalize() else {
        return refuse(format!("There is no folder {repo}."));
    };
    if real.to_str().is_none() {
        return refuse("The repository's path has characters Orchard cannot keep.");
    }
    if is_repository(&real) {
        return Ok(real);
    }
    let mut why = format!("{repo} is not the top folder of a git repository.");
    match real.ancestors().skip(1).find(|above| is_repository(above)) {
        Some(top) => {
            why += &format!(
                " It is inside the one at {}. Enter that folder.",
                top.display()
            );
            refuse(why)
        }
        None => refuse(why),
    }
}

/// Whether it looks like the top folder of one.
pub fn is_repository(folder: &Path) -> bool {
    folder.join(".git").exists() || folder.join("HEAD").is_file()
}

/// The page can then say how to make a repository of it.
pub fn is_without_git(folder: &str) -> bool {
    let real = Path::new(folder).canonicalize();
    real.is_ok_and(|real| real.is_dir() && !real.ancestors().any(is_repository))
}

/// The repository a folder belongs to. Runs nothing of it.
pub fn repository_of(folder: &Path) -> Reply<Repository> {
    let found = Repository::of(folder)
        .map_err(|error| Refusal::new(Problem::Invalid, sentence(&error.to_string())))?;
    match found.git.to_str() {
        Some(_) => Ok(found),
        None => refuse("The repository's path has characters Orchard cannot keep."),
    }
}

/// It, if it still is the one that the owner saw and confirmed.
pub async fn same_repository(folder: &Path, git: &str) -> Reply<Repository> {
    let folder = folder.to_owned();
    let found = blocking(move || repository_of(&folder)).await??;
    if found.git.to_str() == Some(git) {
        return Ok(found);
    }
    let now = found.git.display();
    Err(outdated(&format!(
        "This folder belongs to the repository at {now}, not to the one the page showed."
    )))
}

pub fn check_new(name: &str, checks: &[CheckCommand]) -> Reply<()> {
    if name.trim().is_empty() || name.chars().count() > 100 {
        return refuse("Give the project a name of at most 100 characters.");
    }
    if checks.len() > MOST_CHECKS {
        return refuse(format!("A project has at most {MOST_CHECKS} checks."));
    }
    for (n, check) in checks.iter().enumerate() {
        if !plain(&check.name) || check.name.chars().count() > 100 {
            return refuse("Each check needs a name of at most 100 characters.");
        }
        if checks[..n].iter().any(|other| other.name == check.name) {
            return refuse(format!("Two checks are called {}.", check.name));
        }
        if !is_command(&check.command) {
            return refuse(format!(
                "The check {} needs a program and its arguments.",
                check.name
            ));
        }
    }
    Ok(())
}

/// As it is kept: the key in capitals, and the emoji in its full form.
pub fn checked_identity(new: &ProjectIdentity) -> Reply<store::Identity> {
    let Some(key) = identity::key(&new.key) else {
        return refuse(
            "A key has 2 to 4 characters: a letter from A to Z, and then more letters or digits.",
        );
    };
    let Some(color) = identity::color(&new.color) else {
        return refuse("A color is a # and six digits from 0 to f, such as #4338ca.");
    };
    let emoji = match new.emoji.as_deref().map(str::trim) {
        None => None,
        Some(typed) => match emojis::get(typed) {
            Some(emoji) => Some(emoji.as_str().to_owned()),
            None => return refuse("Choose exactly one emoji, and no other text."),
        },
    };
    let new = ProjectIdentity {
        icon: new.icon,
        emoji,
        color,
        key,
    };
    Ok(show::stored_identity(&new))
}

fn plain(text: &str) -> bool {
    !text.trim().is_empty() && !text.chars().any(char::is_control)
}

fn is_command(words: &[String]) -> bool {
    !words.is_empty() && words.iter().all(|word| plain(word))
}

pub fn check_how_to_try(how: &HowToTry) -> Reply<()> {
    if !is_command(&how.command) {
        return refuse("Trying a result needs a program and its arguments.");
    }
    // Another start could lead a browser to another server.
    let opens = &how.opens;
    let here = opens.starts_with('/') && !opens.starts_with("//") && !opens.contains('\\');
    if !here || !plain(opens) || opens.contains(char::is_whitespace) || opens.len() > 500 {
        return refuse(
            "The address to open starts with one \"/\", such as /needs, and has no spaces. Orchard \
             puts the name and the port before it.",
        );
    }
    if how.note.chars().any(char::is_control) || how.note.chars().count() > 200 {
        return refuse("The line beside it is one line of at most 200 characters.");
    }
    Ok(())
}

/// The owner's repository, unless the folder leads to another one than they connected.
fn connected<'a>(repo: &'a Path, git: &'a Path) -> orchard_runner::Result<Chosen<'a>> {
    if !repo.exists() {
        return Err(Error::Refused(format!(
            "The folder of this project is not there: {}. Put it back, or add the project again \
             from where it is now",
            repo.display()
        )));
    }
    let now = Repository::of(repo)?.git;
    if now != git {
        return Err(Error::Refused(format!(
            "{} belongs to the repository at {} now. You connected the one at {}, so Orchard \
             neither reads this one nor adds anything to it. Put the folder back as it was, or \
             add it as a new project",
            repo.display(),
            now.display(),
            git.display()
        )));
    }
    // The runner looks once more, and accepts only this path.
    Ok(Chosen {
        folder: repo,
        confirmed: Some(git),
    })
}

impl Orchard {
    /// A receipt only tells us where the work once was. Without a fresh answer the owner
    /// must be warned, even if the whole repository is missing.
    pub(super) async fn on_branches(&self, project: &store::ArchivedProject) -> BTreeSet<String> {
        let commits: Vec<_> = project
            .delivered()
            .into_iter()
            .filter_map(|id| Commit::parse(id).ok())
            .collect();
        if commits.is_empty() {
            return BTreeSet::new();
        }
        let (repo, git) = (PathBuf::from(&project.repo), PathBuf::from(&project.git));
        // A filesystem read can outlive the timeout. It holds its own trial folder and the
        // project's reading turn, so it neither races cleanup nor piles up with later looks.
        let window = self.places.project(&places::trial());
        let until = Instant::now() + SOON;
        let lookup = async {
            let reading = self.reading(&project.id).lock_owned().await;
            runner(move || {
                let _reading = reading;
                let owner = connected(&repo, &git)?;
                let left = until.saturating_duration_since(Instant::now());
                let found = Repository::on_local_branches(owner, &window, &commits, left)?;
                Ok(commits
                    .into_iter()
                    .zip(found)
                    .filter(|(_, there)| *there)
                    .map(|(commit, _)| commit.to_string())
                    .collect())
            })
            .await
        };
        match tokio::time::timeout_at(until, lookup).await {
            Ok(Ok(found)) => found,
            _ => BTreeSet::new(),
        }
    }

    /// Whether something that Orchard started for it still reads or writes there. Its workers are in the
    /// store.
    pub(super) fn uses_its_folders(&self, project: &str) -> bool {
        // Checks that wait for room use nothing, and deleting a project can make that room.
        let checks = self.checks.is_busy(project) && self.checks_wait(project).is_none();
        let tried = |trial: &Trial| trial.state == CheckState::Running;
        checks || self.trials_of(project).iter().any(tried) || self.preview_uses(project)
    }

    fn looking_at(&self, project: &str) -> Arc<RwLock<()>> {
        let mut looking = lock(&self.looking);
        looking.entry(project.into()).or_default().clone()
    }

    /// As long as somebody has this, the project is not deleted. Nobody takes it twice at a time, or a
    /// deletion that waits in between holds both up.
    pub(super) async fn hold_folders(&self, project: &str) -> OwnedRwLockReadGuard<()> {
        self.looking_at(project).read_owned().await
    }

    /// The same for a look that nobody needs once the owner archived the project. Whoever listed it
    /// before that gets `None`.
    pub(super) async fn may_look(&self, project: &str) -> Option<OwnedRwLockReadGuard<()>> {
        let held = self.hold_folders(project).await;
        self.is_in_use(project).await.then_some(held)
    }

    pub(super) async fn is_in_use(&self, project: &str) -> bool {
        self.project_view(project).await.is_ok()
    }

    /// Waits for every look that is under way. A new one waits for this.
    pub(super) async fn alone_with(&self, project: &str) -> Reply<OwnedRwLockWriteGuard<()>> {
        let limit = fault::limit("looks end", LOOKS_END);
        let alone = timeout(limit, self.looking_at(project).write_owned()).await;
        alone.map_err(|_| refused(store::Refusal::StillRuns))
    }

    /// The folders of deleted projects. What is left over is tried again at the next start, and here are
    /// the runs that it is of. `None` if nobody can tell.
    pub(super) async fn remove_deleted(&self) -> Option<Vec<Worker>> {
        let deleted = match self.store.deletions(SPACE).await {
            Ok(deleted) => deleted,
            Err(error) => {
                eprintln!("Folders of deleted projects can still be there: {error}");
                return None;
            }
        };
        let mut not_removed = Vec::new();
        for Deleted {
            project,
            runs,
            conversations,
        } in deleted
        {
            let removed = async {
                if fault::fails("deleted folders removed") {
                    return Err(Refusal::new(Problem::Failed, "A test wants this to fail."));
                }
                // One that cannot go, such as without its tool, keeps no folder here.
                let mut forgotten = Ok(());
                for one in &conversations {
                    forgotten = forgotten.and(self.forget_one(one).await);
                }
                let folders = self.places.of_project(&project, &runs);
                for folder in &folders {
                    self.places.only_inside(folder)?;
                }
                let mut open = self.copies.lock().await;
                folders.iter().for_each(|folder| drop(open.remove(folder)));
                drop(open);
                let scratch: Vec<_> = runs.iter().map(|run| self.places.scratch(run)).collect();
                // One that cannot go keeps none of the others here.
                let gone = blocking(move || {
                    let ways = scratch
                        .iter()
                        .map(|one| orchard_runner::remove_short_way(one));
                    let ways: Vec<_> = ways.collect();
                    let away: Vec<_> = folders.iter().map(|one| move_away(one)).collect();
                    fault::point("deleted folders moved away");
                    let gone: Vec<_> = folders.iter().map(|one| remove_what_moved(one)).collect();
                    away.into_iter().try_for_each(|one| one.map(drop))?;
                    gone.into_iter().collect::<orchard_runner::Result<()>>()?;
                    Ok::<_, orchard_runner::Error>(ways.into_iter().collect::<io::Result<()>>()?)
                });
                gone.await??;
                forgotten?;
                self.store.deleted(SPACE, &project).await?;
                Ok::<_, Refusal>(())
            };
            if let Err(why) = removed.await {
                eprintln!(
                    "Some folders of the deleted project {project} are still there: {}",
                    why.message
                );
                not_removed.extend(runs);
            }
        }
        Some(not_removed)
    }

    /// A demo touches nothing of the owner's.
    pub(super) fn not_in_a_demo(&self, folder: &Path) -> Reply<()> {
        if self
            .options
            .demo
            .as_ref()
            .is_none_or(|own| folder.starts_with(own))
        {
            return Ok(());
        }
        let why = "This is a demo, and it works only in its own projects. Start Orchard without \
                   --demo to add a repository of yours.";
        Err(Refusal::new(Problem::Blocked, why))
    }

    /// Orchard's copy of a project. It is made again if it is missing, because it holds nothing
    /// that the owner's repository and the saves do not.
    pub(super) async fn copy_of(&self, project: &str) -> Reply<Project> {
        self.open_copy(self.places.project(project), Some(project))
            .await
    }

    pub(super) async fn notes_of(&self, project: &str) -> Reply<Project> {
        self.open_copy(self.places.notes(project), Some(project))
            .await
    }

    /// Every thread begins with its empty commit. What an agent leaves in its folder is set aside
    /// here.
    pub(super) async fn empty_place(&self) -> Reply<Project> {
        self.open_copy(self.places.threads(), None).await
    }

    /// Orchard's copy of a repository that threads read. It is made again if it is missing.
    pub(super) async fn copy_to_read(&self, git: &str) -> Reply<Project> {
        self.asked_to_read(git);
        self.open_copy(self.places.read_by_threads(git), None).await
    }

    /// The last commit in a folder that a thread reads, on the branch where it stands now. This can
    /// take long, so no tap waits for it. `last` is the commit that the thread read before. A
    /// repository without it is another one, although it is at the same place.
    pub(super) async fn read_folder(
        &self,
        folder: &store::Folder,
        last: Option<&str>,
    ) -> Reply<store::ReadAt> {
        fault::point("folder asked");
        // The first time all of its history arrives, and later only what is new.
        let _room = match self.places.read_by_threads(&folder.git).exists() {
            true => None,
            false => {
                let objects = PathBuf::from(&folder.git).join("objects");
                let size = blocking(move || Size::of(&objects)).await?;
                let own = size.map_or(0, |size| size.bytes);
                Some(self.take_room(own).map_err(no_room)?)
            }
        };
        let copy = self.copy_to_read(&folder.git).await?;
        let reading = self.reading(&folder.git);
        let _reading = reading.lock().await;
        let (at, of) = (self.places.read_by_threads(&folder.git), folder.clone());
        blocking(move || note_copy_of(&at, &of)).await??;
        let store::Folder { path, git } = folder.clone();
        let (path, git) = (PathBuf::from(path), PathBuf::from(git));
        let last = last.map(Commit::parse).transpose()?;
        let read = runner(move || {
            // The runner looks once more, and accepts only this path.
            let chosen = Chosen {
                folder: &path,
                confirmed: Some(&git),
            };
            let mut branch = stands_on(&path, &git)?;
            if let Some(last) = &last
                && !copy.is_there(chosen, last)?
            {
                return Err(Error::Refused(format!(
                    "This looks like another repository than the one that this thread read: {} \
                     does not have the last commit that it got. Start another thread to read this \
                     one",
                    path.display()
                )));
            }
            // The owner can check out another branch meanwhile.
            for _ in 0..2 {
                let commit = copy.fetch_base(chosen, &branch);
                fault::point("folder read");
                let now = stands_on(&path, &git)?;
                if now == branch {
                    let commit = commit?.as_str().to_owned();
                    return Ok(store::ReadAt { branch, commit });
                }
                branch = now;
            }
            Err(Error::Refused(format!(
                "{} changed to another branch while Orchard read it. Try it again",
                path.display()
            )))
        });
        read.await
    }

    /// `of` is the project that the folder is a part of.
    pub(super) async fn open_copy(&self, folder: PathBuf, of: Option<&str>) -> Reply<Project> {
        fault::point("copy wanted");
        let mut copies = self.copies.lock().await;
        fault::point("copies held");
        if let Some(copy) = copies.get(&folder).filter(|_| folder.join("HEAD").exists()) {
            return Ok(copy.clone());
        }
        // Whoever began before the project was deleted would bring back a folder that nobody removes.
        if let Some(project) = of
            && !self.store.has_project(SPACE, project).await?
        {
            return Err(super::nothing_here("project"));
        }
        let place = folder.clone();
        let copy = runner(move || Project::open(&place)).await?;
        copies.insert(folder, copy.clone());
        Ok(copy)
    }

    /// Tries the repository and its branch in a copy that is thrown away, so a mistake leaves
    /// nothing behind.
    pub(super) async fn try_repository(
        &self,
        repo: PathBuf,
        git: PathBuf,
        base: String,
    ) -> Reply<()> {
        let folder = self.places.project(&places::trial());
        // Its history arrives as a whole, and is as large here as there.
        let objects = git.join("objects");
        let size = blocking(move || Size::of(&objects)).await?;
        let _room = (self.take_room(size.map_or(0, |size| size.bytes))).map_err(no_room)?;
        runner(move || {
            let tried = Project::open(&folder)
                .and_then(|trial| trial.fetch_base(connected(&repo, &git)?, &base));
            orchard_runner::remove(&folder)?;
            tried.map(|_| ())
        })
        .await
        .map_err(|refusal| Refusal::new(Problem::Invalid, refusal.message))
    }

    /// Reads the newest commit of the base branch from the owner's repository, now. If what is known
    /// of the project's upstream is newer, it is that one.
    pub(super) async fn read_head(&self, project: &ProjectView) -> Reply<String> {
        self.read_heads(project).await.commit
    }

    pub(super) async fn read_heads(&self, project: &ProjectView) -> Head {
        let wanted = Instant::now();
        let reading = self.reading(&project.id);
        let _reading = reading.lock().await;
        // Everybody who waited takes the first read that began after they wanted it. Otherwise a
        // slow repository would be read once more for each of them.
        let known = lock(&self.heads).get(&project.id).cloned();
        match known.filter(|head| head.done.began >= wanted && !head.forgotten) {
            Some(head) => head,
            None => self.read_head_now(project).await,
        }
    }

    /// The newest base commit by the last read, if nothing changed since.
    pub(super) fn known_head(&self, project: &str) -> Option<String> {
        let heads = lock(&self.heads);
        let head = heads.get(project).filter(|head| !head.forgotten)?;
        head.commit.as_ref().ok().cloned()
    }

    /// What was read last, for a try that the repository is too slow for.
    pub(super) fn head_for(&self, project: &ProjectView, attempt: &Attempt) -> Option<Head> {
        let heads = lock(&self.heads);
        let head = heads.get(&project.id)?;
        let counts = !head.forgotten && head.is_of(project) && head.done.counts_for(attempt);
        counts.then(|| head.clone())
    }

    /// Git refuses to read a branch twice at once. Other projects never wait for this one.
    pub(super) fn reading(&self, project: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut reading = lock(&self.reading_head);
        reading.entry(project.into()).or_default().clone()
    }

    /// The newest commit of any branch of the owner's repository.
    pub(super) async fn newest_of(&self, project: &ProjectView, branch: String) -> Reply<String> {
        let reading = self.reading(&project.id);
        let _reading = reading.lock().await;
        self.read_branch(project, branch).await
    }

    async fn read_branch(&self, project: &ProjectView, branch: String) -> Reply<String> {
        let copy = self.copy_of(&project.id).await?;
        let (repo, git) = (PathBuf::from(&project.repo), PathBuf::from(&project.git));
        let read = runner(move || copy.fetch_base(connected(&repo, &git)?, &branch)).await;
        read.map(|commit| commit.as_str().to_owned())
    }

    /// Nobody believes what was known about the base branch any more.
    pub(super) fn forget_head(&self, project: &str) {
        if let Some(head) = lock(&self.heads).get_mut(project) {
            head.forgotten = true;
        }
    }

    /// Why nobody knows where to start, as far as it was read by these settings.
    pub(super) fn apart(&self, project: &ProjectView) -> Option<String> {
        let heads = lock(&self.heads);
        let head = heads.get(&project.id)?;
        head.apart.clone().filter(|_| head.is_of(project))
    }

    async fn read_head_now(&self, project: &ProjectView) -> Head {
        let began = Instant::now();
        let own = self.read_branch(project, project.base.clone()).await;
        let theirs = self.known_theirs(project).await;
        let newer = match (&own, &theirs) {
            (Ok(own), Ok(Some(theirs))) => self.newer(project, own, theirs).await,
            (own, Ok(_)) => own.clone().map(Ok),
            (own, Err(refusal)) => own.clone().and(Err(refusal.clone())),
        };
        let (commit, apart) = match newer {
            Ok(Ok(commit)) => (Ok(commit), None),
            Ok(Err(why)) => (Err(Refusal::new(Problem::Blocked, why.clone())), Some(why)),
            Err(refusal) => (Err(refusal), None),
        };
        let head = Head {
            done: Done::now(began, commit.is_ok()),
            forgotten: false,
            base: project.base.clone(),
            upstream: project.upstream.clone(),
            own,
            theirs,
            commit,
            apart: apart.clone(),
        };
        let before = lock(&self.heads).insert(project.id.clone(), head.clone());
        // Nothing of this is stored, so no page would hear of it.
        if before.and_then(|head| head.apart) != apart {
            self.everything_changed();
        }
        head
    }

    /// The same for showing it, at most a few seconds old. If it cannot be read soon, it is the one from
    /// before, or `None`. The newer one is shown when it is there.
    pub(super) async fn head(&self, project: &ProjectView) -> Option<Reply<String>> {
        let mut read = {
            let (project, orchard) = (project.clone(), self.clone());
            tokio::spawn(async move { orchard.shown_head(&project).await })
        };
        if let Ok(read) = timeout(SOON, &mut read).await {
            return read.ok();
        }
        let before = {
            let heads = lock(&self.heads);
            let head = heads.get(&project.id);
            head.filter(|head| !head.forgotten && head.is_of(project))
                .map(|head| head.commit.clone())
        };
        let (project, orchard) = (project.id.clone(), self.clone());
        let shown = before.clone().map(Result::ok);
        tokio::spawn(async move {
            // Nothing of this is stored, so no page would hear of it. Each page loads everything again then.
            // So it hears only of what is new, or two slow projects would have each other read for ever.
            if let Ok(now) = read.await
                && shown != Some(now.ok())
            {
                orchard.tell_project(&project);
            }
        });
        before
    }

    async fn shown_head(&self, project: &ProjectView) -> Reply<String> {
        let known = || {
            let heads = lock(&self.heads);
            let head = heads.get(&project.id)?;
            let fresh = head.done.ended.elapsed() < FRESH && !head.forgotten;
            fresh.then(|| head.commit.clone())
        };
        if let Some(head) = known() {
            return head;
        }
        let reading = self.reading(&project.id);
        let _reading = reading.lock().await;
        // Another page may have read it meanwhile.
        if let Some(head) = known() {
            return head;
        }
        self.read_head_now(project).await.commit
    }

    /// The branch of a phase, in Orchard's copy and in the owner's repository.
    pub(super) async fn branch_of(&self, task: &str, phase: &str) -> Reply<Branch> {
        let tasks = self.store.tasks(SPACE).await?;
        let task = tasks.into_iter().find(|t| t.id == task);
        let task = task.ok_or_else(|| super::nothing_here("task"))?;
        let position = task.phases.iter().position(|p| p.id == phase);
        let position = position.ok_or_else(|| super::nothing_here("phase"))?;
        let (task, phase) = show::branch_parts(&task, position);
        Ok(Branch::new(&places::name(&task)?, &places::name(&phase)?))
    }

    /// The last step of a save: the branch follows what the database already says. A branch that
    /// is on an earlier save of this phase follows too, also after earlier work was reopened.
    pub(super) async fn move_branch(&self, phase: &str, commit: &str) -> Reply<()> {
        let place = self.store.place(SPACE, phase).await?;
        let place = place.ok_or_else(|| super::nothing_here("phase"))?;
        let (branch, copy) = match place {
            RunFor::Task { project, task } => (
                self.branch_of(&task, phase).await?,
                self.copy_of(&project).await?,
            ),
            RunFor::Lead { project } => (
                Branch::new(&places::name("lead")?, &places::name("notes")?),
                self.notes_of(&project).await?,
            ),
            // Its files never change, so no branch has to follow.
            RunFor::Thread | RunFor::Logs { .. } | RunFor::ReviewRequest { .. } => return Ok(()),
        };
        let to = Commit::parse(commit)?;
        let step = (copy.clone(), branch.clone(), to.clone());
        let at = match blocking_catch_up(step).await? {
            Ok(_) => return Ok(()),
            Err(Error::Moved(Some(at))) => at,
            Err(error) => return Err(error.into()),
        };
        // Only a commit that this phase saved may be left behind.
        if self.store.compared_with(SPACE, phase, &at).await?.is_none() {
            return Err(Refusal::new(
                Problem::Failed,
                format!(
                    "Orchard's branch {} holds {at}, which no worker of this phase saved.",
                    branch.as_str()
                ),
            ));
        }
        runner(move || copy.move_branch(&branch, Some(&Commit::parse(&at)?), &to)).await
    }

    /// Adds every accepted commit that is still missing to the owners' repositories, as branches.
    pub(super) async fn give_all_accepted(&self) {
        let owed = self.store.owed(SPACE).await.unwrap_or_default();
        let projects: BTreeSet<_> = owed.into_iter().map(|owed| owed.project).collect();
        let giving = projects.into_iter().map(|project| {
            // One slow repository keeps no other project waiting.
            self.spawn(|orchard| async move { orchard.give_accepted(&project).await })
        });
        for one in giving.collect::<Vec<_>>() {
            let _ = one.await;
        }
    }

    /// The same for one project.
    pub(super) async fn give_accepted(&self, project: &str) {
        let Ok(owed) = self.store.owed(SPACE).await else {
            return;
        };
        for owed in owed
            .into_iter()
            .filter(|owed| owed.project == project && !owed.rests)
        {
            self.give_result(&owed.result).await;
        }
    }

    /// Adds only this result, if it is still missing.
    pub(super) async fn give_result(&self, result: &str) {
        let Some(project) = self.owes(result).await.map(|owed| owed.project) else {
            return;
        };
        let _turn = self.turn_to_give(&project).await;
        self.give(result).await;
    }

    pub(super) async fn turn_to_give(&self, project: &str) -> OwnedMutexGuard<()> {
        let giving = lock(&self.giving)
            .entry(project.into())
            .or_default()
            .clone();
        giving.lock_owned().await
    }

    async fn owes(&self, result: &str) -> Option<Owed> {
        let owed = self.store.owed(SPACE).await.unwrap_or_default();
        owed.into_iter().find(|owed| owed.result == result)
    }

    /// The same for whoever has the turn. The one before may have added it.
    pub(super) async fn give(&self, result: &str) {
        let Some(owed) = self.owes(result).await else {
            return;
        };
        let Ok(own) = self.branch_of(&owed.task, &owed.phase).await else {
            return;
        };
        let name = going_to(&owed, &own);
        let _held = self.hold_folders(&owed.project).await;
        let given = self.add_to_repository(&owed, &own, name).await;
        fault::point("accept given");
        if given.is_ok() {
            fault::point("branch added");
        }
        let problem = given.err().map(|refusal| refusal.message);
        let given = problem.as_deref().map_or(Given::There, Given::Failed);
        // Without the record it is still owed, so it is tried again.
        let _ = self.record_given(&owed, name, given).await;
    }

    /// Before a result gets another name than `name`: the Host may have died after git had it and
    /// before that was written down. Then it is recorded, and it needs no other name. If that cannot
    /// be recorded, it gets no other name either.
    pub(super) async fn look_for(&self, result: &str, name: &str) -> Reply<()> {
        let Some(owed) = self.owes(result).await else {
            return Ok(());
        };
        let own = self.branch_of(&owed.task, &owed.phase).await?;
        let last = going_to(&owed, &own);
        if last == name {
            return Ok(());
        }
        let project = self.project_view(&owed.project).await?;
        let (repo, git) = (PathBuf::from(project.repo), PathBuf::from(project.git));
        let copy = self.copy_of(&owed.project).await?;
        let (branch, commit) = (branch_named(&own, last)?, Commit::parse(&owed.commit)?);
        if runner(move || copy.holds(connected(&repo, &git)?, &branch, &commit)).await? {
            self.record_given(&owed, last, Given::There).await?;
        }
        Ok(())
    }

    async fn record_given(&self, owed: &Owed, branch: &str, given: Given<'_>) -> Reply<()> {
        let recorded = (self.store).record_given(SPACE, &owed.result, branch, given);
        if !recorded.await? {
            return Ok(());
        }
        let worker = Worker {
            space: SPACE.into(),
            phase: owed.phase.clone(),
            generation: owed.generation,
        };
        let (kind, line) = match given {
            Given::Failed(why) => (
                LogKind::Problem,
                format!(
                    "The accepted commit is not in your repository yet. {} Orchard keeps it and \
                     tries again every minute.",
                    sentence(why)
                ),
            ),
            Given::There => (
                LogKind::Orchard,
                format!("Added the branch {branch} to your repository."),
            ),
        };
        self.write_down(&worker, &[(kind, &line)]).await;
        Ok(())
    }

    async fn add_to_repository(&self, owed: &Owed, own: &Branch, name: &str) -> Reply<()> {
        let project = self.project_view(&owed.project).await?;
        let copy = self.copy_of(&owed.project).await?;
        let (branch, commit) = (branch_named(own, name)?, Commit::parse(&owed.commit)?);
        let there = owed.branch.as_deref() == Some(name);
        let before = owed.before.as_deref().filter(|_| there);
        let before = before.map(Commit::parse).transpose()?;
        let (repo, git) = (PathBuf::from(project.repo), PathBuf::from(project.git));
        runner(move || copy.accept(connected(&repo, &git)?, &branch, &commit, before.as_ref()))
            .await
    }
}

/// The name that was chosen for this result, or else where the earlier one of its phase is.
fn going_to<'a>(owed: &'a Owed, own: &'a Branch) -> &'a str {
    let known = owed.chosen.as_deref().or(owed.branch.as_deref());
    known.unwrap_or(own.as_str())
}

/// The branch of a phase with this name. If it is not the usual one, it says which result it was
/// made for.
fn branch_named(own: &Branch, name: &str) -> Reply<Branch> {
    if name == own.as_str() {
        return Ok(own.clone());
    }
    let result = name.strip_prefix(&show::other_name(own.as_str(), ""));
    let unknown = || {
        let message = format!("Orchard never gives this phase a branch named {name}.");
        Refusal::new(Problem::Failed, message)
    };
    Ok(own.beside(&places::name(result.ok_or_else(unknown)?)?))
}

async fn blocking_catch_up(
    (copy, branch, to): (Project, Branch, Commit),
) -> Reply<orchard_runner::Result<bool>> {
    super::blocking(move || copy.catch_up(&branch, &to)).await
}

/// The branch in a folder that a thread reads, as long as it is still the repository at `git`.
fn stands_on(path: &Path, git: &Path) -> orchard_runner::Result<String> {
    let there = path.display();
    if !path.exists() {
        return Err(Error::Refused(format!(
            "The folder of this thread is not there: {there}. Put it back, or start another thread"
        )));
    }
    let found = Repository::of(path)?;
    if found.git != git {
        return Err(Error::Refused(format!(
            "{there} belongs to the repository at {} now, and this thread reads the one at {}. Put \
             the folder back as it was, or start another thread",
            found.git.display(),
            git.display()
        )));
    }
    found.branch.ok_or_else(|| {
        Error::Refused(format!(
            "{there} stands on no branch, so Orchard cannot tell its last commit. Check out a \
             branch there first"
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_projects_are_refused_with_a_reason() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("src")).unwrap();
        let repo = repo.to_str().unwrap();
        let check = |name: &str, command: &[&str]| CheckCommand {
            name: name.into(),
            command: command.iter().map(|word| (*word).into()).collect(),
            loopback: None,
        };
        let test = check("test", &["true"]);
        let try_new = |name: &str, repo: &str, checks: &[CheckCommand]| {
            check_new(name, checks).and_then(|()| real_folder(repo))
        };
        let refused = |name: &str, repo: &str, checks: &[CheckCommand], why: &str| {
            let refusal = try_new(name, repo, checks).unwrap_err();
            assert_eq!(refusal.error, Problem::Invalid);
            assert!(refusal.message.contains(why), "{}", refusal.message);
        };
        assert!(try_new("Radio", repo, std::slice::from_ref(&test)).is_ok());
        refused(" ", repo, &[], "a name");
        refused("Radio", "repo", &[], "full path");
        refused("Radio", "/no/such/folder", &[], "no folder");
        refused("Radio", &format!("{repo}/src"), &[], "top folder");
        refused("Radio", repo, &[check("", &["true"])], "a name");
        refused("Radio", repo, &[check("test", &[])], "a program");
        refused("Radio", repo, &[check("test", &["cargo", ""])], "a program");
        refused("Radio", repo, &[test.clone(), test], "Two checks");
    }
}
