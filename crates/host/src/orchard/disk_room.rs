//! Room on the owner's disk: whoever starts waits for it here, and what nobody needs any more goes.
//! The numbers are in [`orchard_core::room`], and decision 020 says why it works like this.

use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError, RwLock, RwLockReadGuard},
    time::{Duration, SystemTime},
};

use orchard_core::{
    RunFor,
    room::{self, Disk, Kept, Lack},
};
use orchard_runner::{Chosen, SAVES_LEAVE, Size, move_away, sweep_copy};
use orchard_store::{Begins, Ending, LogKind, ProjectCheck, Reason, Worker};
use serde::{Deserialize, Serialize};
use tokio::{
    sync::watch,
    time::{Instant, sleep},
};

use super::{
    Orchard, Reply, SPACE, blocking, downloads, fault, lock, places,
    runs::{End, Key, Why, key},
};
use crate::types::{Problem, Refusal};

/// How often whoever waits looks again.
const LOOK: Duration = Duration::from_secs(5);
/// How often the time of a run of a Lead or a thread begins anew while it waits. It has to be much
/// shorter than what such a run may take.
const ANEW: Duration = Duration::from_secs(60);
/// A copy that somebody asked for since is not looked at, whatever its files say.
const JUST_ASKED: Duration = Duration::from_secs(60 * 60);

/// What this Host remembers about it.
#[derive(Default)]
pub struct DiskRoom {
    /// For starts that have not written everything yet.
    taken: Arc<Mutex<u64>>,
    /// The projects where something could not start by itself, with the least that one of them needs.
    starts: Mutex<HashMap<String, u64>>,
    /// What the checks of a project say while they wait, by the project.
    checks: Mutex<HashMap<String, String>>,
    /// The checks that ended once because the disk was full, by project, commit and command.
    crowded: Mutex<HashSet<(String, String, String)>>,
    /// How runs ended whose end the database did not take yet.
    ends: Mutex<HashMap<Key, End>>,
    /// Finished runs whose folders could not go yet.
    untidy: Mutex<Vec<Worker>>,
    /// A check that copies downloads holds this, and whoever clears some holds it alone.
    pub(super) downloads: RwLock<()>,
    /// When a thread asked last for the copy of a folder, by where the branches of that are.
    asked: Mutex<HashMap<String, Instant>>,
}

/// Room that a start has for itself until its files are written.
pub struct Taken {
    all: Arc<Mutex<u64>>,
    bytes: u64,
}

impl Drop for Taken {
    fn drop(&mut self) {
        *lock(&self.all) -= self.bytes;
    }
}

impl DiskRoom {
    /// `look` says how much is free. It looks in its turn, or room that somebody has filled meanwhile
    /// would count as free, and nobody has it any more.
    fn take(&self, own: u64, look: impl FnOnce() -> Option<Disk>) -> Result<Taken, Lack> {
        let mut taken = lock(&self.taken);
        if let Some(disk) = look() {
            disk.has_room(own, *taken)?;
        }
        *taken = taken.saturating_add(own);
        Ok(Taken {
            all: self.taken.clone(),
            bytes: own,
        })
    }

    /// Whether this check already had to end once for lack of room, on the same commit.
    pub fn was_crowded(&self, project: &str, commit: &str, check: &ProjectCheck) -> bool {
        !lock(&self.crowded).insert((project.into(), commit.into(), as_written(check)))
    }

    pub fn is_not_crowded(&self, project: &str, commit: &str, check: &ProjectCheck) {
        lock(&self.crowded).remove(&(project.into(), commit.into(), as_written(check)));
    }
}

/// The owner can give another command the same name.
fn as_written(check: &ProjectCheck) -> String {
    format!("{check:?}")
}

/// What came of waiting.
pub enum Door {
    Open,
    /// It was told to end, and nothing of it was made.
    Shut(Why),
    /// Orchard closes. The next start lets it wait again.
    Later,
}

/// What a start needs to know if Orchard starts again while it waits.
#[derive(Serialize, Deserialize)]
struct Waiting {
    account: String,
    who: Option<String>,
}

/// For something that does not wait by itself.
pub(super) fn refused(lack: Lack) -> Refusal {
    let why = format!("{}. Make room, and then try again.", lack.words());
    Refusal::new(Problem::Blocked, why)
}

impl Orchard {
    /// `None` if the system does not say. Then everything starts as if there was room, and says itself
    /// what went wrong.
    pub(super) fn disk(&self) -> Option<Disk> {
        let found = rustix::fs::statvfs(self.places.root()).ok()?;
        Some(fault::disk(Disk {
            free: found.f_bavail.saturating_mul(found.f_frsize),
            whole: found.f_blocks.saturating_mul(found.f_frsize),
        }))
    }

    /// Whether what runs now has to end, because the rest is for the database and for saves.
    pub(super) fn is_crowded(&self) -> bool {
        self.disk().is_some_and(|disk| disk.free < room::CROWDED)
    }

    pub(super) fn take_room(&self, own: u64) -> Result<Taken, Lack> {
        self.disk_room.take(own, || self.disk())
    }

    /// What a folder with the files of this copy takes. Nothing, if there is no copy yet.
    async fn as_a_folder(&self, copy: PathBuf) -> u64 {
        let size = blocking(move || Size::of(&copy)).await;
        let size = size.ok().and_then(Result::ok);
        size.map_or(0, |size| room::for_a_folder(size.bytes))
    }

    /// For a start that nobody tapped. It comes before the store, so that no yes and no try is used
    /// up while there is no room.
    pub(super) async fn disk_for_start(&self, project: &str) -> Reply<Taken> {
        let own = self.as_a_folder(self.places.project(project)).await;
        self.take_room(own).map_err(|lack| {
            let mut starts = lock(&self.disk_room.starts);
            let least = starts.entry(project.into()).or_insert(own);
            *least = own.min(*least);
            let why = format!("{}.", lack.words());
            Refusal::new(Problem::Blocked, why)
        })
    }

    async fn folder_needs(&self, worker: &Worker) -> Reply<u64> {
        let standing = self.standing(worker).await?;
        let copy = match (&standing.is_for, &standing.reads) {
            (RunFor::Task { project, .. } | RunFor::Lead { project }, _) => {
                self.places.project(project)
            }
            (RunFor::Thread, Some(reads)) => self.places.read_by_threads(&reads.folder.git),
            (RunFor::Thread, None) | (RunFor::Logs { .. } | RunFor::ReviewRequest { .. }, _) => {
                return Ok(0);
            }
        };
        Ok(self.as_a_folder(copy).await)
    }

    /// The door that every run passes before anything of it is made. `again` if it passed already, but
    /// the disk filled up before anything of it ran.
    pub(super) async fn wait_for_room(
        &self,
        worker: &Worker,
        account: &str,
        who: Option<&String>,
        told: &mut watch::Receiver<Option<Why>>,
        again: bool,
    ) -> Door {
        if again {
            fault::point("back for room");
        }
        let note = self.places.waits(worker);
        // By the last Host, which wrote it into the log too.
        let mut said = note.exists();
        let mut noted = false;
        let mut anew: Option<Instant> = None;
        loop {
            if let Some(why) = *told.borrow_and_update() {
                if why == Why::Closing && note.exists() {
                    return Door::Later;
                }
                self.forget_wait(worker);
                return Door::Shut(why);
            }
            // If this fails, the start fails for the same reason and says it.
            let own = self.folder_needs(worker).await.unwrap_or(0);
            let line = match self.take_room(own) {
                Ok(taken) => {
                    // Pause and Hold read the live list under this same lock. No waiter may
                    // disappear between that snapshot and the transaction that uses it.
                    let turn = if said || again {
                        Some(self.owner_turn.lock().await)
                    } else {
                        None
                    };
                    if told.borrow().is_some() {
                        continue;
                    }
                    let begins = if turn.is_some() {
                        self.check_wait(worker).await
                    } else {
                        Some(Begins::Now)
                    };
                    match begins {
                        Some(Begins::Now) => {
                            self.live.holds(worker, taken);
                            // A crash after this is one of a start, as if it had never waited.
                            self.forget_wait(worker);
                            let changed = self.live.waits(worker, None);
                            drop(turn);
                            if changed {
                                self.tell_of(worker).await;
                            }
                            fault::point("room found");
                            return Door::Open;
                        }
                        Some(Begins::Paused) => return Door::Shut(Why::Paused),
                        Some(Begins::No) => {
                            drop(taken);
                            drop(turn);
                            return self.wait_ended(told).await;
                        }
                        None => {
                            drop(taken);
                            anew = Some(Instant::now());
                            "Orchard could not check whether this run may still begin. It will check again.".into()
                        }
                    }
                }
                Err(lack) => format!(
                    "{}, so it starts by itself once there is room.",
                    lack.words()
                ),
            };
            if !noted {
                let waiting = Waiting {
                    account: account.into(),
                    who: who.cloned(),
                };
                match self.note_wait(&note, &waiting) {
                    Ok(()) => noted = true,
                    // It waits all the same, but ends if Orchard is closed.
                    Err(why) => eprintln!("That a run waits was not written down: {why}"),
                }
            }
            if !said {
                said = true;
                self.write_down(worker, &[(LogKind::Orchard, &line)]).await;
            }
            fault::point("before publishing the wait");
            if self.live.waits(worker, Some(line)) {
                self.tell_of(worker).await;
            }
            fault::point("waits for room");
            // After it is known that this one waits, so that no pause in between misses it.
            if anew.is_none_or(|at| at.elapsed() >= ANEW) {
                // A stop records the fence and then tells this run why, in one owner turn.
                let turn = self.owner_turn.lock().await;
                if told.borrow().is_some() {
                    continue;
                }
                match self.check_wait(worker).await {
                    Some(Begins::Paused) => return Door::Shut(Why::Paused),
                    Some(Begins::No) => {
                        drop(turn);
                        return self.wait_ended(told).await;
                    }
                    Some(Begins::Now) => anew = Some(Instant::now()),
                    None => anew = None,
                }
            }
            tokio::select! {
                () = sleep(fault::limit("look for room", LOOK)) => {}
                _ = told.changed() => {}
            }
        }
    }

    /// A message to an overdue Lead or thread can fence it before the regular pass tells it why.
    /// Run that pass without holding room or the owner turn. A fence alone says nothing about who stopped it.
    async fn wait_ended(&self, told: &watch::Receiver<Option<Why>>) -> Door {
        if told.borrow().is_none() {
            self.stop_overdue_leads().await;
        }
        Door::Shut(told.borrow().unwrap_or(Why::Fenced))
    }

    /// A failed comparison keeps the wait, even if there is room already.
    async fn check_wait(&self, worker: &Worker) -> Option<Begins> {
        let begins = if fault::fails("compare pause") {
            Err(orchard_store::Error::PoolTimedOut)
        } else {
            self.store.begins_now(worker).await
        };
        match begins {
            Ok(found) => {
                if found == Begins::Paused {
                    fault::point("ended by the pause");
                }
                if found != Begins::Now {
                    self.forget_wait(worker);
                }
                Some(found)
            }
            Err(error) => {
                eprintln!("Could not check the disk wait of {}: {error}", worker.phase);
                None
            }
        }
    }

    fn note_wait(&self, note: &Path, waiting: &Waiting) -> io::Result<()> {
        crate::data::private_folder(note.parent().unwrap_or(note))?;
        crate::data::replace(note, serde_json::to_vec(waiting)?)
    }

    pub(super) fn forget_wait(&self, worker: &Worker) {
        if let Err(error) = fs::remove_file(self.places.waits(worker))
            && error.kind() != io::ErrorKind::NotFound
        {
            eprintln!("That {} waited is still noted: {error}", worker.phase);
        }
    }

    /// Takes up a run that waited when the last Host ended. Nothing of it was made. False if it did not
    /// wait. Before Orchard listens it only stays as it is.
    pub(super) async fn goes_on_waiting(&self, worker: &Worker) -> bool {
        let Ok(note) = fs::read(self.places.waits(worker)) else {
            return false;
        };
        let Ok(Waiting { account, who }) = serde_json::from_slice(&note) else {
            return false;
        };
        // Nobody could make room for it meanwhile, so this was not its time.
        if matches!(
            self.check_wait(worker).await,
            Some(Begins::Paused | Begins::No)
        ) {
            return false;
        }
        if self.outside.get().is_some() {
            self.launch(worker.clone(), account, who);
        }
        true
    }

    /// Whether a run that could not start only lacked room, so that it can wait instead.
    pub(super) async fn lacks_room(&self, worker: &Worker) -> bool {
        let own = self.folder_needs(worker).await.unwrap_or(0);
        self.take_room(own).is_err()
    }

    /// What the end of an agent means if there was no room for its work. No try counts for it, and the
    /// owner reads why.
    pub(super) fn with_the_disk(&self, end: End) -> End {
        let is_unclear = matches!(
            end.reason,
            Some(Reason::NoResult | Reason::NotReached | Reason::Crashed)
        );
        let full = self.disk().filter(|disk| disk.free < SAVES_LEAVE);
        let Some(disk) = full.filter(|_| is_unclear && end.ending == Ending::Failed) else {
            return end;
        };
        let detail = format!(
            "The disk had only {} GB free when it ended, so it may not have been able to work or to \
             save. What it had saved is kept. Make room, and then continue it. {}",
            room::in_gb(disk.free, false),
            end.detail
        );
        End {
            // Nothing starts again because of an end without a reason.
            reason: end.reason.filter(|reason| *reason != Reason::NoResult),
            detail: detail.trim_end().into(),
            ..end
        }
    }

    /// The database did not take this end. The next try says the same and not that Orchard stopped.
    pub(super) fn remember_end(&self, worker: &Worker, end: End) {
        lock(&self.disk_room.ends).entry(key(worker)).or_insert(end);
    }

    pub(super) fn remembered_end(&self, worker: &Worker) -> Option<End> {
        lock(&self.disk_room.ends).get(&key(worker)).cloned()
    }

    pub(super) fn forget_end(&self, worker: &Worker) {
        lock(&self.disk_room.ends).remove(&key(worker));
    }

    /// Whatever could not start by itself for lack of room is tried again now that there is some.
    pub(super) fn start_what_waits_for_room(&self) {
        let has_room = |own: u64| self.take_room(own).is_ok();
        let mut starts = lock(&self.disk_room.starts);
        let ready: Vec<_> = starts.extract_if(|_, own| has_room(*own)).collect();
        drop(starts);
        if !ready.is_empty() {
            self.maybe_free.notify_one();
        }
        for (project, _) in ready {
            self.spawn(|orchard| async move { orchard.wake_lead(&project).await });
        }
    }

    /// What a check needs: its folders, and the downloads that are copied there.
    pub(super) async fn room_for_check(&self, project: &str) -> Result<Taken, Lack> {
        let own = self.as_a_folder(self.places.project(project)).await;
        let prepared = self.places.prepared(project);
        let downloads = blocking(move || copied(&prepared)).await.unwrap_or(0);
        self.take_room(own.saturating_add(downloads))
    }

    /// Why the checks of this project do not run now.
    pub(super) fn checks_wait(&self, project: &str) -> Option<String> {
        lock(&self.disk_room.checks).get(project).cloned()
    }

    /// Whether that is news.
    pub(super) fn check_waits(&self, project: &str, lack: Option<Lack>) -> bool {
        let mut waits = lock(&self.disk_room.checks);
        let line = lack.map(for_a_check);
        let before = match &line {
            Some(line) => waits.insert(project.into(), line.clone()),
            None => waits.remove(project),
        };
        before != line
    }

    /// Hold it while downloads are copied.
    pub(super) fn use_downloads(&self) -> RwLockReadGuard<'_, ()> {
        let held = self.disk_room.downloads.read();
        held.unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn untidy(&self, worker: &Worker) {
        let mut all = lock(&self.disk_room.untidy);
        if !all.contains(worker) {
            all.push(worker.clone());
        }
    }

    /// Tries once more to remove what finished runs left.
    pub(super) async fn tidy_again(&self) {
        let all = std::mem::take(&mut *lock(&self.disk_room.untidy));
        for worker in all {
            if self.live.has(&worker) || self.is_closing() {
                self.untidy(&worker);
                continue;
            }
            match self.tidy(&worker).await {
                Ok(()) => {}
                // A project can be deleted meanwhile. That looks after its folders itself.
                Err(why) if why.error == Problem::NotFound => {}
                Err(why) => {
                    self.untidy(&worker);
                    self.not_finished(&worker, &why).await;
                }
            }
        }
    }

    /// A thread wants to read this folder.
    pub(super) fn asked_to_read(&self, git: &str) {
        lock(&self.disk_room.asked).insert(git.into(), Instant::now());
    }

    /// Everything that has a limit, and what a crash or a failure left. What is in use, not saved or
    /// the only one of its kind has no limit, so nothing here looks at it.
    pub(super) async fn clean_up(self) {
        fault::point("clean-up begins");
        let _alone = self.storage.clears_alone().await;
        let places = self.places.clone();
        let unnamed = fault::limit("half packs", room::HALF_PACKS);
        let swept = blocking(move || {
            for half in places.halves().into_iter().filter(|half| half.removed) {
                if let Err(error) = orchard_runner::remove(&half.place) {
                    eprintln!("{error}");
                }
            }
            for copy in places.copies() {
                sweep_copy(&copy, unnamed);
            }
        });
        if let Err(why) = swept.await {
            eprintln!("Leftovers were not looked for: {}", why.message);
        }
        self.look_for_what_was_left();
        fault::point("halves swept");
        let Some(disk) = self.disk() else { return };
        let orchard = self.clone();
        let limit = with_age("downloads", room::downloads(disk));
        let cleared = blocking(move || {
            let held = &orchard.disk_room.downloads;
            downloads::clear(&orchard.places, held, &limit, SystemTime::now());
        });
        if let Err(why) = cleared.await {
            eprintln!("Old downloads are still there: {}", why.message);
        }
        if let Err(why) = self.clear_read_copies(disk).await {
            eprintln!("Copies for threads could not be looked at: {}", why.message);
        }
    }

    /// Orchard's copies of folders that threads read. Only one whose every commit is still in the
    /// owner's repository goes, because otherwise it can be the last place that has them.
    async fn clear_read_copies(&self, disk: Disk) -> Reply<()> {
        let limit = with_age("read copies", room::read_copies(disk));
        let mut all = self.read_copies().await?;
        loop {
            let kept: Vec<_> = all.iter().map(|one| one.kept).collect();
            let Some(at) = limit.over(&kept).first().copied() else {
                return Ok(());
            };
            let one = &mut all[at];
            // Whatever comes of it, it is looked at once.
            one.kept.stays = true;
            fault::point("read copy is to go");
            if self.forget_read_copy(&one.folder, &one.copy).await? != Went::No {
                all.remove(at);
            }
        }
    }

    /// Those of which somebody knows what they are copies of: a thread, or only the copy itself. Such a
    /// one is there after a first message that was refused, and after going back to older data.
    pub(super) async fn read_copies(&self) -> Reply<Vec<ReadCopy>> {
        let used = self.store.folders_used(SPACE).await?;
        let places = self.places.clone();
        let mut known: Vec<_> = (used.into_iter())
            .map(|one| (one.folder, one.in_use))
            .collect();
        let noted = blocking(move || noted_copies(&places)).await?;
        for folder in noted {
            if known.iter().all(|(one, _)| one.git != folder.git) {
                known.push((folder, false));
            }
        }
        let mut all = Vec::new();
        for (folder, in_use) in known {
            let copy = self.places.read_by_threads(&folder.git);
            if !self.places.is_inside(&copy) || !is_folder(&copy) {
                continue;
            }
            let (orchard, there) = (self.clone(), copy.clone());
            let goes_on = move || !orchard.is_closing();
            let size = blocking(move || Size::of_while(&there, goes_on)).await?;
            let size = size.ok();
            let (bytes, unused) = size.map_or((0, Duration::ZERO), |size| {
                (size.bytes, ago(size.touched, SystemTime::now()))
            });
            let kept = Kept {
                bytes,
                unused,
                stays: in_use || self.was_just_asked(&folder.git),
            };
            all.push(ReadCopy {
                folder,
                copy,
                size,
                kept,
            });
        }
        Ok(all)
    }

    fn was_just_asked(&self, git: &str) -> bool {
        let asked = lock(&self.disk_room.asked).get(git).copied();
        asked.is_some_and(|at| at.elapsed() < fault::limit("just asked", JUST_ASKED))
    }

    pub(super) async fn forget_read_copy(
        &self,
        folder: &orchard_store::Folder,
        copy: &Path,
    ) -> Reply<Went> {
        // Opening makes one where none is.
        if !self.places.is_inside(copy) || !is_folder(copy) {
            return Ok(Went::No);
        }
        let project = self.open_copy(copy.to_owned(), None).await?;
        let (path, git) = (PathBuf::from(&folder.path), PathBuf::from(&folder.git));
        let limit = fault::limit("compare copy", Duration::from_secs(60));
        let is_there = blocking(move || {
            project.is_all_in_within(
                Chosen {
                    folder: &path,
                    confirmed: Some(&git),
                },
                limit,
            )
        });
        // Also if the owner moved the repository or their disk is not there now.
        match is_there.await? {
            Ok(true) => {}
            Ok(false) => {
                eprintln!(
                    "The thread copy in {} stays because Git could not confirm all its history in the original repository.",
                    copy.display()
                );
                return Ok(Went::No);
            }
            Err(why) => {
                eprintln!(
                    "The thread copy in {} stays because comparison failed: {why}",
                    copy.display()
                );
                return Ok(Went::No);
            }
        }
        fault::point("read copy compared");
        // Nobody gets this copy as long as this is held. Whoever waited here could be too late: the
        // owner's git asks nobody. It is looked at again the next time.
        let Ok(mut copies) = self.copies.try_lock() else {
            return Ok(Went::No);
        };
        let used = self.store.folders_used(SPACE).await?;
        let in_use = |one: &orchard_store::FolderUsed| one.folder.git == folder.git && one.in_use;
        if used.iter().any(in_use) || self.was_just_asked(&folder.git) {
            return Ok(Went::No);
        }
        copies.remove(copy);
        let (places, place) = (self.places.clone(), copy.to_owned());
        // Comparing can take minutes, and a link can stand there since.
        let old = blocking(
            move || match places.is_inside(&place) && is_folder(&place) {
                true => move_away(&place),
                false => Ok(None),
            },
        );
        let old = old.await??;
        drop(copies);
        fault::point("read copy moved away");
        match old {
            Some(old) => blocking(move || Went::once_removed(&old)).await,
            None => Ok(Went::No),
        }
    }
}

/// What came of clearing something.
#[derive(PartialEq, Eq)]
pub(super) enum Went {
    Yes,
    /// Nobody finds it any more, but it still takes room in these places until a later clean-up removes
    /// them.
    Later(Vec<PathBuf>),
    No,
}

impl Went {
    /// `old` was moved away to be removed. Blocks.
    pub fn once_removed(old: &Path) -> Self {
        let removed = match fault::fails("old removed") {
            true => Err("It was to fail.".into()),
            false => orchard_runner::remove(old).map_err(|error| error.to_string()),
        };
        match removed {
            Ok(()) => Self::Yes,
            Err(why) => {
                eprintln!("Something that was cleared still takes room: {why}");
                Self::Later(vec![old.to_owned()])
            }
        }
    }
}

/// One copy of a folder that threads read or once could.
pub(super) struct ReadCopy {
    pub folder: orchard_store::Folder,
    pub copy: PathBuf,
    /// `None` if a part of it cannot be read.
    pub size: Option<Size>,
    pub kept: Kept,
}

/// In such a copy, what it is a copy of. Its own name is only a hash of that.
const COPY_OF: &str = "orchard-copy-of";

#[derive(Serialize, Deserialize)]
struct CopyOf {
    path: String,
    git: String,
}

/// Before anything of the owner's repository arrives, so that a crash leaves none without it. Blocks.
pub(super) fn note_copy_of(copy: &Path, folder: &orchard_store::Folder) -> io::Result<()> {
    let of = CopyOf {
        path: folder.path.clone(),
        git: folder.git.clone(),
    };
    crate::data::replace(&copy.join(COPY_OF), serde_json::to_vec(&of)?)
}

fn noted_copies(places: &places::Places) -> Vec<orchard_store::Folder> {
    let copies = places.inside(&places.private().join("folders"));
    let noted = copies.into_iter().filter_map(|copy| {
        let of = fs::read(copy.join(COPY_OF)).ok()?;
        let CopyOf { path, git } = serde_json::from_slice(&of).ok()?;
        Some(orchard_store::Folder { path, git })
    });
    noted.collect()
}

pub(super) fn for_a_check(lack: Lack) -> String {
    format!("{}, so it runs by itself once there is room.", lack.words())
}

pub(super) fn is_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|found| found.is_dir())
}

/// Nothing, if that is still to come: a clock that was set back must not make things old.
pub(super) fn ago(at: SystemTime, now: SystemTime) -> Duration {
    now.duration_since(at).unwrap_or_default()
}

/// A test need not wait for months.
fn with_age(name: &str, limit: room::Limit) -> room::Limit {
    let age = fault::limit(name, limit.age);
    room::Limit {
        age,
        fresh: limit.fresh.min(age),
        ..limit
    }
}

impl places::Places {
    /// Every folder of git that is Orchard's own, by the names that it gives. The owner can have put
    /// others beside them.
    pub(super) fn copies(&self) -> Vec<PathBuf> {
        let named = |folder: &str, is_own: fn(&str) -> bool| {
            let folder = self.private().join(folder);
            let entries = is_folder(&folder).then(|| fs::read_dir(folder));
            let entries = entries.into_iter().flatten().flatten().flatten();
            let own = entries.filter(move |entry| entry.file_name().to_str().is_some_and(is_own));
            own.map(|entry| entry.path())
        };
        let copies = named("projects", places::is_copy)
            .chain(named("notes", places::is_copy))
            .chain(named("folders", places::is_read_copy))
            .chain([self.threads()]);
        copies.filter(|copy| is_folder(copy)).collect()
    }
}

/// What of these prepared downloads each check gets as a copy. A Mac copies none.
fn copied(prepared: &Path) -> u64 {
    match cfg!(target_os = "macos") {
        true => 0,
        false => Size::of(prepared).map_or(0, |size| size.bytes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(on_a_mac_too, doc = "A check copies no downloads there")]
    #[test]
    fn only_downloads_that_are_copied_need_room() {
        let prepared = tempfile::tempdir().unwrap();
        fs::write(prepared.path().join("large"), vec![1; 1 << 20]).unwrap();
        let bytes = copied(prepared.path());
        assert_eq!(bytes == 0, cfg!(target_os = "macos"), "{bytes}");
        assert_eq!(copied(&prepared.path().join("none")), 0);
    }

    /// What one start took must be on the disk or still taken when the next one looks.
    #[test]
    fn nobody_else_takes_room_between_a_look_and_what_it_finds() {
        let room = DiskRoom::default();
        let look = || {
            assert!(room.taken.try_lock().is_err());
            Some(Disk {
                free: 15 * room::GB,
                whole: 500 * room::GB,
            })
        };
        let first = room.take(4 * room::GB, look);
        assert!(first.is_ok());
        assert!(room.take(4 * room::GB, look).is_err());
        drop(first);
        assert!(room.take(4 * room::GB, look).is_ok());
    }

    #[test]
    fn a_check_runs_again_once_in_its_own_project() {
        let room = DiskRoom::default();
        let [check, other] = ["test", "build"].map(|word| ProjectCheck {
            name: "Tests".into(),
            command: vec!["pnpm".into(), word.into()],
            loopback: false,
        });
        assert!(!room.was_crowded("p1", "c", &check));
        assert!(!room.was_crowded("p2", "c", &check));
        assert!(!room.was_crowded("p1", "c", &other), "replaced meanwhile");
        assert!(room.was_crowded("p1", "c", &check));
        room.is_not_crowded("p1", "c", &check);
        assert!(!room.was_crowded("p1", "c", &check));
        assert!(room.was_crowded("p2", "c", &check));
    }
}
