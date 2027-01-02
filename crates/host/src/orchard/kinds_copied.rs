//! The artifact types that the owner brought in by naming a folder. Orchard runs a copy of its own, so whatever
//! somebody writes in that folder later changes nothing here. A copy gives no right: only the owner's
//! yes to its files does.
//!
//! Each copy lies in `<data>/kinds-copied/<maker>.<name>/<digest>`. Beside them, `copies.json` says
//! which ones count and which came last. A yes in the store names one of them, so an update takes
//! effect with the yes alone, and a crash leaves either the old files or the new ones in force.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use orchard_core::artifact::Who;
use orchard_packs as packs;
use orchard_store::KindYes;
use serde::{Deserialize, Serialize};

use super::{
    Orchard, Reply, SPACE, blocking,
    kinds::{AllKinds, Known},
    owner::{did, outdated, tap},
    places,
};
use crate::{data, secret, types::*};

const LIST: &str = "copies.json";
/// A crash can leave this one while the list is written.
const HALF_LIST: &str = "copies.new";
/// Where the files of somebody else lie until all of them are there. No artifact type has such a name.
const UNFINISHED: &str = ".new-";
/// How many random bytes follow that.
const NUMBER: usize = 8;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Copy {
    /// All of its files as one text, and the name of its folder.
    digest: String,
    /// As the owner wrote it.
    from: String,
    /// A rename can reuse the running copy. Remember the spelling at import without
    /// changing its files or looking in the owner's folder again.
    #[serde(skip_serializing_if = "Option::is_none")]
    old_manifest: Option<bool>,
}

impl Copy {
    fn describe(&self, known: &mut Known) {
        known.copied_from = Some(self.from.clone());
        if let Some(old) = self.old_manifest {
            known.rename_manifest = old;
        }
    }
}

/// The copies of one artifact type, the newest last.
pub(super) struct Copies {
    folder: PathBuf,
    all: Vec<Copy>,
}

impl Copies {
    /// Those of every artifact type. A list in an unfinished copy is not Orchard's.
    pub fn read(place: &Path) -> Vec<Self> {
        let entries = fs::read_dir(place).into_iter().flatten().flatten();
        let entries = entries.filter(|entry| !is_unfinished(entry));
        let mut all: Vec<_> = entries.map(|entry| Self::at(entry.path())).collect();
        all.retain(|one| !one.all.is_empty());
        all.sort_by(|a, b| a.folder.cmp(&b.folder));
        all
    }

    fn at(folder: PathBuf) -> Self {
        let list = data::read_private(&folder.join(LIST)).ok();
        let all = list.and_then(|text| serde_json::from_str(&text).ok());
        let all: Vec<Copy> = all.unwrap_or_default();
        Self { folder, all }
    }

    /// The one that the owner agreed to, or else the newest.
    pub fn main(&self, yeses: &[KindYes]) -> PathBuf {
        let agreed = self.all.iter().find(|copy| {
            let mut yeses = yeses.iter();
            yeses.any(|yes| yes.holds && yes.digest == copy.digest)
                && packs::Kind::load(&self.path(copy)).is_ok()
        });
        agreed
            .or(self.all.last())
            .map(|copy| self.path(copy))
            .unwrap_or_default()
    }

    fn path(&self, copy: &Copy) -> PathBuf {
        self.folder.join(&copy.digest)
    }

    /// Says of an artifact type where it came from, and what newer copy waits.
    pub fn join(&self, known: &mut Known) {
        let is_here = |copy: &&Copy| {
            let path = self.path(copy).canonicalize();
            path.is_ok_and(|path| path == known.kind.folder())
        };
        let Some(copy) = self.all.iter().find(is_here) else {
            return;
        };
        copy.describe(known);
        let Some(last) = self.all.last().filter(|last| *last != copy) else {
            return;
        };
        let newer = packs::Kind::load(&self.path(last));
        let newer = newer.and_then(|kind| Known::of(kind, false, known.yes.clone()));
        known.newer = newer.ok().map(|mut newer| {
            last.describe(&mut newer);
            if last.from == copy.from {
                newer.rename_manifest = false;
            }
            Box::new(newer)
        });
    }

    /// Whether this artifact type is one of these.
    fn holds(&self, known: &Known) -> bool {
        known.kind.folder().parent() == self.folder.canonicalize().ok().as_deref()
    }

    fn save(&self) -> io::Result<()> {
        data::write_private(
            &self.folder.join(LIST),
            &serde_json::json!(self.all).to_string(),
        )
    }

    /// Deletes every copy that is not in the list any more, such as what a crash left behind. What else
    /// lies there is the owner's.
    fn sweep(&self) -> io::Result<()> {
        for entry in fs::read_dir(&self.folder)? {
            let entry = entry?;
            let name = entry.file_name();
            let is_list = name == LIST || name == HALF_LIST;
            if is_list || self.all.iter().any(|copy| *copy.digest == *name) {
                continue;
            }
            match name.to_str().is_some_and(is_digest) && entry.file_type()?.is_dir() {
                true => fs::remove_dir_all(entry.path())?,
                false => places::say_that_it_stays(&entry.path()),
            }
        }
        if !self.all.is_empty() {
            return Ok(());
        }
        for list in [LIST, HALF_LIST] {
            match fs::remove_file(self.folder.join(list)) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        match fs::remove_dir(&self.folder) {
            Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => Ok(()),
            removed => removed,
        }
    }
}

fn is_digest(name: &str) -> bool {
    secret::from_hex(name).is_some_and(|bytes| bytes.len() == 32)
}

fn is_unfinished(entry: &fs::DirEntry) -> bool {
    let name = entry.file_name();
    name.as_encoded_bytes().starts_with(UNFINISHED.as_bytes())
}

/// Deletes what a Host left that died while it copied. Nothing copies while Orchard opens.
fn drop_unfinished(place: &Path) -> io::Result<()> {
    if !place.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(place)? {
        let entry = entry?;
        let path = entry.path();
        let number = places::name_of(&path).strip_prefix(UNFINISHED);
        let number = number.and_then(secret::from_hex);
        if number.is_some_and(|number| number.len() == NUMBER) {
            fs::remove_dir_all(path)?;
        } else if is_unfinished(&entry) {
            places::say_that_it_stays(&path);
        }
    }
    Ok(())
}

fn is_intact(copy: &Path, digest: &str) -> bool {
    let known = packs::Kind::load(copy).and_then(|kind| Known::of(kind, false, None));
    known.is_ok_and(|known| known.digest == digest)
}

/// Copies the folder and lists it as the newest. `new` is where it lies until all of it is right.
fn copy_in(place: &Path, new: &Path, from: &str, all: &AllKinds) -> Reply<(String, Copies)> {
    let refuse = |why: String| Refusal::new(Problem::Invalid, format!("Nothing was copied. {why}"));
    let copied = packs::Kind::copy(Path::new(from), new)
        .and_then(|kind| Known::of(kind, false, None))
        .map_err(|no| refuse(format!("{} {}.", no.path.display(), no.why)))?;
    let name = copied.kind.name.clone();
    let mut copies = Copies::at(place.join(name.replace('/', ".")));
    let known = all.named(&name);
    if let Some(known) = known.filter(|known| !copies.holds(known)) {
        return Err(refuse(match known.own {
            true => format!("The artifact type {name} came with Orchard."),
            false => format!(
                "You put the artifact type {name} into {} yourself. Change it there, or take that folder away \
                 first.",
                known.kind.folder().display()
            ),
        }));
    }
    // Beside the new one stays only what is in force.
    let runs = known.filter(|known| known.may_run());
    let runs = runs.map(|known| known.digest.clone());
    copies
        .all
        .retain(|copy| Some(&copy.digest) == runs.as_ref());
    if let Some(active) = copies.all.first_mut().filter(|one| one.from == from) {
        active.old_manifest = Some(copied.rename_manifest);
    }
    let imported = Copy {
        digest: copied.digest.clone(),
        from: from.into(),
        old_manifest: Some(copied.rename_manifest),
    };
    if let Some(same) = copies
        .all
        .first_mut()
        .filter(|one| one.digest == copied.digest)
    {
        *same = imported;
    } else {
        copies.all.push(imported);
        data::private_folder(&copies.folder)?;
        let to = copies.folder.join(&copied.digest);
        // An earlier one can still lie there, and its program can still run.
        if !is_intact(&to, &copied.digest) {
            if to.exists() {
                fs::remove_dir_all(&to)?;
            }
            fs::rename(new, &to)?;
        }
    }
    copies.save()?;
    Ok((name, copies))
}

impl Orchard {
    pub(super) fn copied_kinds(&self) -> PathBuf {
        self.places.root().join("kinds-copied")
    }

    pub(super) async fn drop_unfinished_copies(&self) {
        let place = self.copied_kinds();
        let dropped = blocking(move || drop_unfinished(&place)).await;
        let why = match dropped {
            Ok(Ok(())) => return,
            Ok(Err(error)) => error.to_string(),
            Err(refusal) => refusal.message,
        };
        eprintln!("An unfinished copy of an artifact type is still there: {why}");
    }

    /// Copies the folder that the owner named. Nothing of it runs, and what they agreed to before stays
    /// in force until they agree to the new files.
    pub(super) async fn copy_kind(&self, new: BringKind) -> Reply<Kinds> {
        let from = new.folder.trim().to_owned();
        if !from.starts_with('/') {
            let why = "Write the full path of the folder, starting with “/”.";
            return Err(Refusal::new(Problem::Invalid, why));
        }
        let _turn = self.owner_turn.lock().await;
        let all = self.all_kinds().await?;
        let place = self.copied_kinds();
        let (name, copies) = blocking(move || {
            data::private_folder(&place)?;
            let new = place.join(format!("{UNFINISHED}{}", secret::random::<NUMBER>()));
            let done = copy_in(&place, &new, &from, &all);
            if new.exists() {
                fs::remove_dir_all(&new)?;
            }
            done
        })
        .await??;
        self.sweep_soon(name, copies.folder);
        self.changed();
        self.show_kinds().await
    }

    /// Ends the owner's yes and deletes Orchard's copies. What is linked stays as it was read last.
    /// If what was on screen is only an update that waits, just that one goes.
    pub(super) async fn take_out(&self, owner: &str, kind: &str, out: TakeOutKind) -> Reply<Kinds> {
        let _turn = self.owner_turn.lock().await;
        let all = self.all_kinds().await?;
        // The same tap again, after its answer was lost.
        let Some(known) = all.named(kind) else {
            return self.show_kinds().await;
        };
        let mut copies = Copies::read(&self.copied_kinds()).into_iter();
        let Some(mut copies) = copies.find(|copies| copies.holds(known)) else {
            let why = "Orchard deletes only a copy that it made itself.";
            return Err(Refusal::new(Problem::Blocked, why));
        };
        if (known.newer.as_ref()).is_some_and(|newer| newer.digest == out.shown) {
            copies.all.retain(|copy| copy.digest != out.shown);
            copies.save()?;
            self.sweep_soon(kind.into(), copies.folder);
            self.changed();
            return self.show_kinds().await;
        }
        let uses = self.uses_of(known).await?;
        let uses: Vec<_> = uses.into_iter().map(|one| one.id).collect();
        if known.digest != out.shown || uses != out.uses {
            return Err(outdated("Its files or what uses it have changed since."));
        }
        if let Some(yes) = known.yes.as_ref().filter(|yes| yes.holds) {
            let tap = tap(owner, &out.request_id);
            did(self.store.take_back_kind(tap, kind, yes.at).await?)?;
        }
        fs::remove_file(copies.folder.join(LIST))?;
        self.sweep_soon(kind.into(), copies.folder);
        self.changed();
        self.show_kinds().await
    }

    /// Deletes the copies that count no more, once no program runs in one of them.
    fn sweep_soon(&self, kind: String, folder: PathBuf) {
        self.spawn(|orchard| async move {
            let swept: Reply<()> = async {
                for one in orchard.store.artifacts(SPACE).await? {
                    if one.kind == kind {
                        drop(orchard.artifacts.turn(&one.id).await);
                    }
                }
                let _turn = orchard.owner_turn.lock().await;
                Ok(blocking(move || Copies::at(folder).sweep()).await??)
            }
            .await;
            if let Err(refusal) = swept {
                eprintln!(
                    "An old copy of an artifact type is still there: {}",
                    refusal.message
                );
            }
        });
    }

    /// What of the owner's work stands still without this artifact type.
    pub(super) async fn uses_of(&self, known: &Known) -> Reply<Vec<KindUse>> {
        let name = &known.kind.name;
        let linked = self.store.artifacts(SPACE).await?.into_iter();
        let linked = linked.filter(|one| one.kind == *name && !one.links.is_empty());
        let mut uses: Vec<_> = linked
            .map(|one| KindUse {
                says: one.title,
                artifact_id: Some(one.id.clone()),
                id: one.id,
            })
            .collect();
        // The one that changed last comes first there, and that is no change of what uses it.
        uses.sort_by(|a, b| a.id.cmp(&b.id));
        if let Some(different) = &known.different {
            uses.push(KindUse {
                id: format!("override {}", different.view.number),
                says: "What is different for you".into(),
                artifact_id: None,
            });
        }
        for rule in Self::everywhere(known) {
            uses.push(KindUse {
                id: format!("rule override {} {:?}", rule.action, rule.place),
                says: rule.says,
                artifact_id: None,
            });
        }
        for project in self.store.projects(SPACE).await? {
            let rules = self.store.rules(SPACE, &project.id).await?.into_iter();
            let rules = rules.filter(|rule| rule.kind == *name && rule.choice.who != Who::Owner);
            uses.extend(rules.map(|rule| KindUse {
                id: format!("rule {} {}", project.id, rule.number),
                says: rule.says,
                artifact_id: None,
            }));
        }
        Ok(uses)
    }
}
