//! What the owner wants from a project that has no Lead yet, or that is not there yet. One tap makes
//! what is missing and starts the Lead with their words.

use std::{
    env,
    path::{Path, PathBuf},
};

use orchard_runner::{begin_repository, take_back_repository};
use orchard_store::{self as store, Begin, In, Word};

use super::{
    Orchard, SPACE, asks,
    asks::For,
    blocking,
    drafts::with_draft,
    fault,
    owner::{Did, did, fits, needs_words, outdated, pause_shown, tap},
    plans,
    projects::{check_how_to_try, check_new, real_folder, repository_of, same_repository},
    runner, show,
};
use crate::{
    desk::Reply,
    types::{
        BeginWithLead, Begun, Checkout, CreateFolder, LONGEST_MESSAGE, NewFolder, Problem, Refusal,
    },
};

/// The branch that `begin_repository` makes.
const BASE: &str = "main";

const UNREADABLE: &str = "The path of the new folder has characters Orchard cannot keep.";

/// Longer names of folders are hard to read in one line.
const MOST_IN_A_NAME: usize = 40;

fn invalid(why: impl Into<String>) -> Refusal {
    Refusal::new(Problem::Invalid, why)
}

/// What a folder for a project with this name is called, in letters that every system and tool takes.
fn folder_name(name: &str) -> String {
    let mut plain = String::new();
    for c in name.chars() {
        match c {
            _ if plain.len() >= MOST_IN_A_NAME => break,
            _ if c.is_ascii_alphanumeric() => plain.push(c.to_ascii_lowercase()),
            // It belongs to the word around it, as in "Drew's".
            '\'' | '’' => {}
            _ if plain.is_empty() || plain.ends_with('-') => {}
            _ => plain.push('-'),
        }
    }
    match plain.trim_end_matches('-') {
        "" => "project".into(),
        name => name.into(),
    }
}

/// Where a project has its repository or had it, also one that is archived or whose disk is not here
/// now. Another repository at that place would pass for its own.
struct Used {
    project: String,
    at: PathBuf,
}

fn user_of<'a>(used: &'a [Used], folder: &Path) -> Option<&'a Used> {
    used.iter().find(|one| one.at.starts_with(folder))
}

/// The first of these names that nothing has there. Blocks.
fn free_in(parent: &Path, name: &str, used: &[Used]) -> PathBuf {
    let numbered = (2..).map(|n| parent.join(format!("{name}-{n}")));
    let mut all = std::iter::once(parent.join(name)).chain(numbered);
    let is_free =
        |path: &PathBuf| path.symlink_metadata().is_err() && user_of(used, path).is_none();
    let free = all.find(is_free);
    free.expect("the numbers do not end")
}

/// The path as it really is, except for the folder itself, which is still to be made.
fn to_be_made(path: &str) -> Reply<PathBuf> {
    let path = Path::new(path);
    let name = path.file_name().and_then(|name| name.to_str());
    let (true, Some(parent), Some(name)) = (path.is_absolute(), path.parent(), name) else {
        return Err(invalid(
            "Enter the full path of the new folder, starting with \"/\".",
        ));
    };
    if name.chars().any(char::is_control) {
        return Err(invalid("The name of the folder has hidden characters."));
    }
    match parent.canonicalize() {
        Ok(real) if real.to_str().is_none() => Err(invalid(UNREADABLE)),
        Ok(real) if real.is_dir() => Ok(real.join(name)),
        _ => Err(invalid(format!("There is no folder {}.", parent.display()))),
    }
}

pub(super) struct Ready {
    path: String,
    git: String,
    base: String,
    checks: Vec<store::ProjectCheck>,
    how: Option<store::HowToTry>,
}

impl Ready {
    fn empty((path, git): (String, String)) -> Self {
        Self {
            path,
            git,
            base: BASE.into(),
            checks: vec![],
            how: None,
        }
    }

    pub(super) fn project<'a>(&'a self, name: &'a str) -> store::NewProject<'a> {
        store::NewProject {
            name: name.trim(),
            repo: &self.path,
            git: &self.git,
            base: &self.base,
            checks: &self.checks,
            how_to_try: self.how.as_ref(),
        }
    }
}

impl Orchard {
    pub(super) async fn prepare_checkout(
        &self,
        tap: store::Tap<'_>,
        name: &str,
        folder: &str,
        checkout: Checkout,
    ) -> Reply<Ready> {
        check_new(name, &checkout.checks)?;
        let how = checkout.how_to_try.map(show::stored_how_to_try);
        if let Some(how) = &how {
            check_how_to_try(how)?;
        }
        let made = self.store.was_made(tap).await?;
        let repo = match real_folder(folder) {
            Err(_) if made => Path::new(folder).components().collect(),
            found => found?,
        };
        self.not_in_a_demo(&repo)?;
        let path = repo.to_string_lossy().into_owned();
        let base = checkout.base.trim().to_owned();
        if !made {
            let found = same_repository(&repo, &checkout.git).await?;
            self.not_connected_yet(&checkout.git, &base).await?;
            // Copying the history can take long, so no other tap waits for it.
            self.try_repository(repo, found.git, base.clone()).await?;
        }
        Ok(Ready {
            path,
            git: checkout.git,
            base,
            checks: show::stored_checks(checkout.checks),
            how,
        })
    }

    pub(super) async fn confirm_checkout(&self, folder: &str, ready: &Ready) -> Reply<()> {
        let repo = real_folder(folder)?;
        if repo != Path::new(&ready.path) {
            return Err(outdated("The folder has changed."));
        }
        same_repository(&repo, &ready.git).await?;
        self.not_connected_yet(&ready.git, &ready.base).await
    }

    pub(super) async fn empty_project(&self, owner: &str, new: CreateFolder) -> Reply<String> {
        check_new(&new.name, &[])?;
        let tap = tap(owner, &new.request_id);
        let _turn = self.owner_turn.lock().await;
        let ready = self.new_place(&new.folder, tap).await?;
        let result = self
            .store
            .create_empty_project(tap, ready.project(&new.name), &new.folder)
            .await;
        match result.map_err(Refusal::from).and_then(did) {
            Ok(Did::Now(id) | Did::Before(id)) => {
                self.changed();
                Ok(id)
            }
            Err(why) => {
                self.undo_new(ready, tap).await;
                Err(why)
            }
        }
    }

    async fn new_place(&self, folder: &str, tap: store::Tap<'_>) -> Reply<Ready> {
        if self.store.was_made(tap).await? {
            return Ok(Ready::empty(Default::default()));
        }
        self.make_folder(folder, tap.request)
            .await
            .map(Ready::empty)
    }

    async fn undo_new(&self, ready: Ready, tap: store::Tap<'_>) {
        if !ready.path.is_empty() && matches!(self.store.was_made(tap).await, Ok(false)) {
            self.take_back_folder(ready.path.into(), tap.request).await;
        }
    }

    /// Where the owner's projects are: beside the one that was added last, or in their home folder.
    pub(super) async fn beside_projects(&self) -> Reply<PathBuf> {
        let known = self.store.projects(SPACE).await?;
        // The one that was added last is most likely where the next one is.
        let beside = known.last().and_then(|one| Path::new(&one.repo).parent());
        let beside = beside.filter(|folder| folder.is_dir()).map(Path::to_owned);
        let beside = beside.or_else(env::home_dir).unwrap_or_else(|| "/".into());
        // As it really is, because that is how a project keeps it.
        blocking(move || beside.canonicalize().unwrap_or(beside)).await
    }

    async fn used_folders(&self) -> Reply<Vec<Used>> {
        let known = self.store.projects(SPACE).await?;
        let known = known.into_iter().map(|p| (p.name, p.repo, p.git));
        let gone = self.store.archived_projects(SPACE).await?;
        let gone = gone.into_iter().map(|p| (p.name, p.repo, p.git));
        let both = known.chain(gone).flat_map(|(project, repo, git)| {
            [repo, git].map(|at| Used {
                project: project.clone(),
                at: at.into(),
            })
        });
        Ok(both.collect())
    }

    /// Makes nothing. Something can be there by the time of the tap, and then that is refused.
    pub(super) async fn free_folder(&self, name: &str) -> Reply<NewFolder> {
        let parent = self.beside_projects().await?;
        self.not_in_a_demo(&parent)?;
        let name = folder_name(name);
        let used = self.used_folders().await?;
        let free = blocking(move || free_in(&parent, &name, &used)).await?;
        let path = free.to_str().map(str::to_owned);
        Ok(NewFolder {
            path: path.ok_or_else(|| invalid(UNREADABLE))?,
        })
    }

    pub(super) async fn begin_with_lead(
        &self,
        owner: &str,
        mut new: BeginWithLead,
    ) -> Reply<Begun> {
        let says = with_draft(new.text.as_deref(), new.draft);
        let says = says.ok_or_else(|| invalid("Say what you want."))?;
        needs_words("The message", says)?;
        fits("The message", says.trim(), LONGEST_MESSAGE)?;
        let checkout = new.project.as_mut().and_then(|fresh| fresh.checkout.take());
        let (known, fresh) = match (&new.project_id, &new.project) {
            (Some(id), None) => (Some(id), None),
            (None, Some(fresh)) => (None, Some(fresh)),
            _ => return Err(invalid("Name a project, or a new one. Not both.")),
        };
        if let Some(fresh) = fresh {
            check_new(&fresh.name, &[])?;
            if new.initiative.is_some() {
                return Err(invalid("A new project has no initiative yet."));
            }
        }
        let aim = plans::new_aim(&new.new_initiative, &new.initiative)?;
        let sign_ins = self.store.sign_ins(SPACE, &[&new.account_id]).await?;
        let tap = tap(owner, &new.request_id)
            .checking(&sign_ins)
            .starting(&new.warning);
        let asks = asks::asked(new.asks.as_ref());
        if !self.store.was_made(tap).await? {
            // This can ask a tool, so it comes before the lock.
            self.ask_before_start(&new.account_id).await?;
            let account = self.account(&new.account_id).await?;
            self.can_ask(&account, &asks, For::Tap).await?;
        }
        let checkout = match (fresh, checkout) {
            (Some(fresh), Some(checkout)) => Some(
                self.prepare_checkout(tap, &fresh.name, &fresh.folder, checkout)
                    .await?,
            ),
            _ => None,
        };
        let _turn = self.owner_turn.lock().await;
        let made = self.store.was_made(tap).await?;
        let account = if made {
            self.account(&new.account_id).await?
        } else {
            let account = self.usable(&new.account_id).await?;
            if let Some(known) = known {
                self.same_pause(known, new.pause).await?;
                if self.project_view(known).await?.lead.is_some() {
                    return Err(outdated("This project has a Lead by now."));
                }
            }
            self.same_person(&account.id, &new.signed_in)?;
            account
        };
        let empty = self.empty_place().await?;
        let base = runner(move || empty.empty_base()).await?;
        let mut empty = None;
        let place = match (fresh, &checkout) {
            (Some(fresh), Some(ready)) => {
                if !made {
                    self.confirm_checkout(&fresh.folder, ready).await?;
                }
                In::Checkout {
                    project: ready.project(&fresh.name),
                    folder: &fresh.folder,
                }
            }
            (Some(fresh), None) => {
                let ready = empty.insert(self.new_place(&fresh.folder, tap).await?);
                In::New {
                    project: ready.project(&fresh.name),
                    folder: &fresh.folder,
                }
            }
            _ => In::Project(known.map_or("", |id| id)),
        };
        let begin = Begin {
            place,
            word: Word {
                says,
                thread: new.thread.as_ref().map(|up_to| store::UpTo {
                    thread: &up_to.thread_id,
                    newest: up_to.newest,
                }),
                about: None,
                initiative: new.initiative.as_deref(),
                aim,
                draft: new.draft,
            },
            base: base.as_str(),
            order: store::Order {
                pause: pause_shown(new.pause, None),
                ..self.order(&account, 0, 0, &asks)
            },
        };
        let begun = self.store.begin_with_lead(tap, begin).await;
        let begun = begun.map_err(Refusal::from).and_then(did);
        let (project_id, initiative_id) = match begun {
            Ok(Did::Before(made)) => self.store.begun(SPACE, made).await?,
            Ok(Did::Now(begun)) => {
                fault::point("lead started");
                // The run looks for its beginning there, and this is the first one.
                if let Err(why) = self.empty_notes(&begun.project).await {
                    eprintln!(
                        "The notes of {} are not there: {}",
                        begun.project, why.message
                    );
                }
                self.launch(begun.handed.worker, account.id, new.signed_in);
                (begun.project, begun.initiative)
            }
            Err(why) => {
                // Without a project nobody would find the folder, and the next tap could not take it.
                if let Some(empty) = empty {
                    self.undo_new(empty, tap).await;
                }
                return Err(why);
            }
        };
        self.changed();
        if new.draft.is_some() {
            // It waits no more, and that belongs to no project.
            self.everything_changed();
        }
        Ok(Begun {
            project_id,
            initiative_id,
        })
    }

    /// The new folder and where its branches are, both as real paths.
    async fn make_folder(&self, path: &str, tap: &str) -> Reply<(String, String)> {
        let asked = path.to_owned();
        let folder = blocking(move || to_be_made(&asked)).await??;
        self.not_in_a_demo(&folder)?;
        // Also for the same tap after a crash: somebody can have added the folder as a project since.
        if let Some(one) = user_of(&self.used_folders().await?, &folder) {
            let why = format!(
                "There is already something at {}: it is the place of the project {}, also if its folder is not there now. Choose another folder.",
                folder.display(),
                one.project
            );
            return Err(Refusal::new(Problem::Blocked, why));
        }
        let mark = tap.to_owned();
        let made = runner(move || begin_repository(&folder, &mark).map(|_| folder));
        let folder = made.await?;
        fault::point("folder made");
        let new = folder.clone();
        let found = blocking(move || {
            let real = real_folder(&new.to_string_lossy())?;
            let git = repository_of(&real)?.git;
            Ok::<_, Refusal>((real, git))
        });
        let (real, git) = match found.await.and_then(|found| found) {
            Ok(found) => found,
            Err(why) => {
                self.take_back_folder(folder, tap).await;
                return Err(why);
            }
        };
        let text = |path: PathBuf| path.to_string_lossy().into_owned();
        Ok((text(real), text(git)))
    }

    async fn take_back_folder(&self, folder: PathBuf, tap: &str) {
        let mark = tap.to_owned();
        let gone = runner(move || take_back_repository(&folder, &mark));
        if let Err(why) = gone.await {
            eprintln!("A new folder that nobody needs is left: {}", why.message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_named_after_its_project() {
        for (name, folder) in [
            ("Garden planner", "garden-planner"),
            ("  Mum's recipes!  ", "mums-recipes"),
            ("../../etc", "etc"),
            (".git", "git"),
            ("-rf", "rf"),
            ("Üben & Spielen", "ben-spielen"),
            ("天気", "project"),
            ("", "project"),
        ] {
            assert_eq!(folder_name(name), folder, "{name}");
        }
        assert_eq!(folder_name(&"a b ".repeat(40)).len(), MOST_IN_A_NAME - 1);
    }

    #[test]
    fn a_name_that_is_taken_gets_a_number() {
        let dir = tempfile::tempdir().unwrap();
        let free = || free_in(dir.path(), "garden", &[]);
        assert_eq!(free(), dir.path().join("garden"));
        std::fs::write(free(), "").unwrap();
        // It leads nowhere, and is still something.
        std::os::unix::fs::symlink("nowhere", dir.path().join("garden-2")).unwrap();
        assert_eq!(free(), dir.path().join("garden-3"));
        // The folder of a project can be gone for now, and what is in it is a project too.
        let used = ["garden-3/.git", "garden-4/shed"].map(|at| Used {
            project: "Garden".into(),
            at: dir.path().join(at),
        });
        let next = free_in(dir.path(), "garden", &used);
        assert_eq!(next, dir.path().join("garden-5"));
    }

    #[cfg_attr(on_a_mac_too, doc = "Its temporary folders have two names")]
    #[test]
    fn a_new_folder_has_a_full_path_in_one_that_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().canonicalize().unwrap();
        let at = |path: &str| to_be_made(&format!("{}/{path}", dir.path().display()));
        assert_eq!(at("new").ok(), Some(real.join("new")));
        assert_eq!(at("new/").ok(), Some(real.join("new")));
        for wrong in ["no/new", "new/..", "a\nb"] {
            assert!(at(wrong).is_err(), "{wrong:?}");
        }
        // Such a name can stand behind a link that looks harmless. A Mac makes no such folder.
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::{ffi::OsStrExt, fs::symlink};
            let odd = dir.path().join(std::ffi::OsStr::from_bytes(b"odd\xff"));
            std::fs::create_dir(&odd).unwrap();
            symlink(odd, dir.path().join("link")).unwrap();
            assert!(at("link/new").is_err());
        }
        assert!(to_be_made("new").is_err());
        assert!(to_be_made("/").is_err());
    }
}
