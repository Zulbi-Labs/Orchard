//! The artifact types: their folders, and the owner's yes to exactly the files in one. Only with it
//! Orchard runs a program from there. See `contracts/artifact`.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use orchard_core::{
    artifact::{
        Condition as OfCore, Drafted, How as HowOfCore, OF_CHANGES, OF_REQUESTS, Reach, Test,
        Titled, Type, Value, Values, condition_says,
    },
    effective::{Effective, Layer, Override, Place, Resolved, Where, resolve, same_as},
};
use orchard_packs::{self as packs, CREATE, Invalid, json_of, parse_override};
use orchard_store::{
    ArtifactView, CanAct, ChosenOver, ComesLater, KindYes, OfEvent, OfKind, OverrideView,
};
use sha2::{Digest, Sha256};

use super::{
    Orchard, Reply, SPACE, blocking,
    kinds_copied::Copies,
    kinds_different::{Different, from_you, stands_for},
    nothing_here,
    owner::{did, outdated, tap},
    show::moment,
};
use crate::{secret, types::*};

/// One artifact type as its folder is now.
#[derive(Clone)]
pub(super) struct Known {
    pub kind: Arc<packs::Kind>,
    /// All of its files as one text.
    pub digest: String,
    files: BTreeMap<String, String>,
    panel: Option<Vec<u8>>,
    pub own: bool,
    pub yes: Option<KindYes>,
    /// The folder that the owner named, if this is Orchard's own copy of it.
    pub copied_from: Option<String>,
    pub rename_manifest: bool,
    /// A newer copy, which waits for the owner's yes.
    pub newer: Option<Box<Known>>,
    pub different: Option<Different>,
}

impl Known {
    pub fn of(kind: packs::Kind, own: bool, yes: Option<KindYes>) -> Result<Self, Invalid> {
        let files = kind.files()?;
        let each = files.iter().map(|(place, content)| {
            let place = place.to_string_lossy().into_owned();
            (place, secret::hex(&Sha256::digest(content)))
        });
        Ok(Self {
            digest: digest(&files),
            files: each.collect(),
            panel: packs::Kind::panel(&files).map(<[u8]>::to_vec),
            own,
            yes,
            kind: Arc::new(kind),
            copied_from: None,
            rename_manifest: files.iter().any(|(path, _)| path == Path::new("kind.json")),
            newer: None,
            different: None,
        })
    }

    /// The same files with what is different for the owner.
    pub fn with(mut self, over: Option<OverrideView>) -> Self {
        if let Some(newer) = self.newer.take() {
            self.newer = Some(Box::new(newer.with(over.clone())));
        }
        self.different = over.map(|over| Different::of(&self.kind, over));
        self
    }

    /// The owner agreed to exactly these files, so its program may run.
    pub fn may_run(&self) -> bool {
        let yes = self.yes.as_ref();
        yes.is_some_and(|yes| yes.holds && yes.digest == self.digest)
    }

    /// It ran before, and stands still now until the owner has looked at its files again.
    pub fn asks_again(&self) -> bool {
        !self.may_run() && self.yes.as_ref().is_some_and(|yes| yes.holds)
    }

    /// Why its program does not run.
    pub fn why_not(&self) -> Option<String> {
        let title = &self.kind.title;
        if self.may_run() {
            return None;
        }
        Some(match self.asks_again() {
            true => format!(
                "The files of the artifact type {title} have changed. Orchard runs nothing of it before you \
                 agree to it again in Settings."
            ),
            false => format!(
                "You did not agree to the artifact type {title}. Orchard runs nothing of it before you do that \
                 in Settings."
            ),
        })
    }

    pub fn place<'a>(&self, there: &'a ArtifactView) -> Place<'a> {
        match self.kind.place {
            Some(_) => there.place.counts(),
            None => Place::Everywhere,
        }
    }

    /// Where rules can count for one without another word of the owner. If nobody said where it is,
    /// that is any place, because the next look can say it.
    pub fn places<'a>(&'a self, of: &'a Where) -> Vec<Place<'a>> {
        if let Some(place) = of.counted().filter(|_| self.kind.place.is_some()) {
            return vec![Place::At(place)];
        }
        let named = (self.different.iter()).flat_map(super::kinds_different::Different::places);
        let named = named.map(|name| Place::At(name));
        let named = named.filter(|_| self.kind.place.is_some());
        [Place::Everywhere].into_iter().chain(named).collect()
    }

    /// What anybody can do at this artifact. Those that rest are there with the reason.
    pub fn actions_at(&self, there: &ArtifactView) -> Vec<Effective> {
        self.actions_in(self.place(there))
    }

    pub fn action_at(&self, there: &ArtifactView, name: &str) -> Option<Effective> {
        named(self.actions_at(there), name)
    }

    /// The same where there is no artifact, such as for a rule of a project, or before one is created.
    pub fn actions_in(&self, place: Place<'_>) -> Vec<Effective> {
        self.at(place).actions
    }

    pub fn at(&self, place: Place<'_>) -> Resolved {
        let mut all = resolve(self.kind.says(), self.over(), place);
        // Orchard never goes back to what the owner may have forbidden.
        if let Some(Err(why)) = self.different.as_ref().map(|one| &one.says) {
            let all = all.actions.iter_mut().chain(&mut all.creates);
            all.for_each(|one| one.rests = Some(why.clone()));
        }
        all
    }

    pub fn action_in(&self, place: Place<'_>, name: &str) -> Option<Effective> {
        named(self.actions_in(place), name)
    }

    pub fn action_everywhere(&self, name: &str) -> Option<Effective> {
        self.action_in(Place::Everywhere, name)
    }

    /// How it opens a new one at this place. This is no action, because those are for what is there.
    pub fn creates_in(&self, place: &str) -> Option<Effective> {
        self.at(Place::At(place)).creates
    }

    /// The same, or why it opens none there.
    pub fn opens_at(&self, place: &str) -> Result<Effective, String> {
        let kind = &self.kind.title;
        let hidden = (self.over()).is_some_and(|over| over.hides(CREATE, place));
        match (&self.kind.creates, self.creates_in(place)) {
            (_, Some(one)) => match &one.rests {
                None => Ok(one),
                Some(why) => Err(format!(
                    "What is different for you at the artifact type {kind} does not fit, so it opens nothing \
                     at {place}. {why}"
                )),
            },
            (own, None) if hidden => {
                let title = own.as_ref().map_or("Open a new one", |own| &own.title);
                Err(hid(title, kind, place))
            }
            (_, None) => Err(format!("The artifact type {kind} opens nothing any more.")),
        }
    }

    /// The one that looked exactly like this, everywhere or at a place that the owner named.
    pub fn action_shown(&self, name: &str, shown: &str) -> Option<Effective> {
        let places = self.different.iter().flat_map(Different::places);
        let places = places.map(|place| Place::At(place));
        let all = [Place::Everywhere, Place::Unknown]
            .into_iter()
            .chain(places);
        let mut all = all.filter_map(|place| self.action_in(place, name));
        all.find(|one| self.shown(one) == shown)
    }

    /// Stands for this action as it is here, so a yes to it is one to exactly that.
    pub fn shown(&self, action: &Effective) -> String {
        stands_for(&self.digest, action)
    }

    fn over(&self) -> Option<&Override> {
        self.different
            .as_ref()
            .and_then(|one| one.says.as_ref().ok())
    }

    pub fn fields_in(&self, place: Place<'_>) -> Vec<Titled> {
        self.at(place).fields
    }

    pub fn fields_at(&self, there: &ArtifactView) -> Vec<Titled> {
        self.fields_in(self.place(there))
    }

    pub fn settings_in(&self, place: Place<'_>) -> Values {
        self.at(place).settings
    }

    /// The title of another action here that these words would trigger as well, see [`same_as`].
    pub fn same_as(&self, there: &ArtifactView, what: (&Effective, &Values)) -> Option<String> {
        let over = self.over()?;
        let (action, given) = what;
        let body = action.draft_body(given, super::acting::posting_name(there).as_deref());
        same_as(&self.kind.actions, over, self.place(there), (action, &body))
    }

    /// Why this cannot work now, as far as the last look knows.
    pub fn impossible(&self, there: &ArtifactView, action: &Effective) -> Option<String> {
        if there.gone || there.why.is_some() {
            return None;
        }
        let no = action.impossible(&there.fields)?;
        let only_if = condition_says(no, &self.fields_at(there));
        Some(format!("That works only if {only_if}."))
    }

    /// Whether this merges, with what the owner said already.
    pub fn merges(&self, kind: (&str, &OfKind), action: &Effective) -> bool {
        orchard_store::merges(kind, &action.name, &action.fixed_at(None))
    }

    /// Whether it is or was a draft, so that the owner's rules rest there.
    pub fn drafted(&self, there: &ArtifactView) -> Drafted {
        let nothing = Values::new();
        let fields = match there.gone || there.why.is_some() {
            true => &nothing,
            false => &there.fields,
        };
        Drafted::of(self.kind.draft.as_ref(), fields, there.draft)
    }

    /// The owner's yes to what is there is still to come, and that one names what acts. So no yes before
    /// it has to, such as one to a link. Once it is given, whatever comes after it names that itself. Where its artifact type is silent about drafts, nothing acts at all.
    pub fn names_later(&self, there: &ArtifactView) -> bool {
        if there.draft.given {
            return false;
        }
        match self.drafted(there) {
            Drafted::Still | Drafted::Unapproved | Drafted::Untold => true,
            Drafted::No | Drafted::Unknown => there.draft.was,
        }
    }

    /// It ends a draft, so only the owner's own tap does it: from then on their rules act there.
    pub fn is_yes_after_draft(&self, action: &Effective) -> bool {
        (self.kind.draft.as_ref()).is_some_and(|draft| draft.ends == action.runs)
    }

    pub fn can_name_actions(&self, there: &ArtifactView) -> bool {
        self.may_run()
            && orchard_core::merging::confirmed::can_ask_about_rules(&there.kind, &there.fields)
            && self.digest == there.digest
            && !there.gone
            && there.why.is_none()
            && there.read_at.is_some()
            && self.different.as_ref().is_none_or(|over| over.says.is_ok())
    }

    pub fn draft_places(&self, there: &ArtifactView) -> Vec<OfKind> {
        self.places(&there.place)
            .into_iter()
            .map(|place| self.of_kind_in(place))
            .collect()
    }

    /// As it is for this artifact and its version now. What the owner fixed can name the version, and only
    /// the words that are sent tell what they do.
    pub fn of_kind(&self, there: &ArtifactView) -> OfKind {
        self.of_kind_at(self.place(there), Some(&there.version))
    }

    pub fn of_kind_in(&self, place: Place<'_>) -> OfKind {
        self.of_kind_at(place, None)
    }

    fn of_kind_at(&self, place: Place<'_>, version: Option<&str>) -> OfKind {
        let here = self.at(place);
        let titled = here.fields;
        let reach = |action: &Effective| match (action.from.get("who"), place) {
            (Some(Layer::Place), Place::At(place)) => Reach::Place(place),
            _ => Reach::Everywhere,
        };
        let rollout_inputs = self.kind.share.as_ref().map(|share| {
            here.actions
                .iter()
                .find(|one| one.name == share.set)
                .map(|one| one.inputs.clone())
                .unwrap_or_default()
        });
        let acts = here.actions.into_iter();
        let acts = acts.filter(|one| one.rests.is_none()).map(|one| {
            let who = one.who.as_ref().zip(self.different.as_ref());
            let who = who
                .filter(|(choice, different)| {
                    !different.view.grants_rest || choice.who == orchard_core::artifact::Who::Owner
                })
                .map(|(choice, different)| ChosenOver {
                    says: one.rule(choice, reach(&one), &titled),
                    choice: choice.clone(),
                    by: different.view.by.clone(),
                    at: different.view.at,
                });
            use orchard_core::effective::Effect;
            let effect_of = |name: &str| {
                self.kind
                    .action(name)
                    .and_then(|one| one.effect)
                    .or_else(|| {
                        self.own
                            .then(|| bundled_effect(&self.kind.name, &self.digest, name))
                            .flatten()
                    })
                    .unwrap_or_default()
            };
            let effect = effect_of(&one.runs);
            let replaces_merge = effect_of(&one.name) == Effect::Merge;
            let act = CanAct {
                accepts_words: one
                    .inputs
                    .iter()
                    .any(|i| matches!(i.of, Type::Text | Type::LongText)),
                effect: if replaces_merge {
                    Effect::Merge
                } else {
                    effect
                },
                digest: self.shown(&one),
                fixed: one.fixed_at(version),
                later: one.later.clone().map(|later| ComesLater {
                    later,
                    holds: one.stands_in_for.is_some() || one.tells_asked,
                }),
                runs: one.runs,
                may_differ: one.may_differ,
                who,
            };
            (one.name, act)
        });
        let events = self.kind.events.iter().map(|one| OfEvent {
            event: one.event.clone(),
            says: one.says.clone(),
            suggests: one.suggests,
        });
        OfKind {
            review: self.kind.supports.is_some(),
            digest: self.digest.clone(),
            fields: self
                .kind
                .fields
                .iter()
                .map(|one| one.field.clone())
                .collect(),
            events: events.collect(),
            draft: self.kind.draft.clone(),
            checks: self.kind.checks.clone(),
            merge: self.kind.merge.clone(),
            sets: (self.kind.actions.iter())
                .map(|one| (one.name.clone(), one.sets.clone()))
                .collect(),
            acts: acts.collect(),
            settings: here.settings,
            share: self.kind.share.clone(),
            rollout_inputs,
            over: self.different.as_ref().map_or(0, |one| one.view.number),
        }
    }

    /// What a task can want to hear of, besides that it is gone or that something is missing.
    pub fn events(&self) -> Vec<KindEvent> {
        let own = self.kind.events.iter().map(|one| KindEvent {
            name: one.event.name.clone(),
            says: one.says.clone(),
            suggests: how(one.suggests),
        });
        let places = self.different.iter().flat_map(Different::places);
        let mut places = [Place::Everywhere]
            .into_iter()
            .chain(places.map(|place| Place::At(place)));
        let asks = places.any(|place| {
            let mut all = self.actions_in(place).into_iter();
            all.any(|one| one.later.is_some())
        });
        let of_requests = OF_REQUESTS.iter().filter(|_| asks);
        let of_requests = of_requests.map(|(name, says)| KindEvent {
            name: (*name).into(),
            says: (*says).into(),
            suggests: HowOfCore::of_own(name).map_or(How::Batch, how),
        });
        let of_changes = OF_CHANGES.iter().filter(|_| self.kind.contains);
        let of_changes = of_changes.map(|(name, says)| KindEvent {
            name: (*name).into(),
            says: (*says).into(),
            suggests: HowOfCore::of_own(name).map_or(How::Batch, how),
        });
        own.chain(of_requests).chain(of_changes).collect()
    }

    /// The files that are other ones than those of the last yes.
    fn changed(&self) -> Vec<String> {
        let Some(yes) = &self.yes else { return vec![] };
        let mut before = yes.files.clone();
        for (old, new) in [
            ("kind.json", "artifact-type.json"),
            ("artifact-type.json", "kind.json"),
        ] {
            if self.files.contains_key(new)
                && !before.contains_key(new)
                && let Some(hash) = before.remove(old)
            {
                before.insert(new.into(), hash);
            }
        }
        let all: BTreeSet<_> = before.keys().chain(self.files.keys()).collect();
        let changed = all.into_iter();
        changed
            .filter(|place| before.get(*place) != self.files.get(*place))
            .cloned()
            .collect()
    }
}

fn hid(title: &str, kind: &str, place: &str) -> String {
    format!(
        "You hid “{title}” of the artifact type {kind} for {place}, so nobody can use it there."
    )
}

fn named(all: Vec<Effective>, name: &str) -> Option<Effective> {
    all.into_iter().find(|one| one.name == name)
}

pub(super) struct AllKinds {
    pub known: Vec<Arc<Known>>,
    pub refused: Vec<Invalid>,
    /// The artifact types whose yes the owner did not take back, also if their folder is not there.
    holding: BTreeSet<String>,
    /// What is different for the owner at artifact types that are not in `known`, such as one whose folder somebody
    /// edits right now.
    lost: Vec<(String, Override)>,
}

/// Every artifact that belongs to a task, with the artifact types if there is one.
pub(super) struct Linked {
    artifacts: Vec<ArtifactView>,
    kinds: Option<AllKinds>,
}

impl Linked {
    /// The artifact types with changed files that the owner used so far.
    pub fn standing(&self) -> Vec<String> {
        let known = self.kinds.iter().flat_map(|all| &all.known);
        let standing = known.filter(|known| {
            let mut there = self.artifacts.iter();
            known.asks_again() && there.any(|one| one.kind == known.kind.name)
        });
        standing.map(|known| known.kind.name.clone()).collect()
    }

    pub fn for_confirmations(&self) -> BTreeMap<String, Vec<OfKind>> {
        self.artifacts
            .iter()
            .filter_map(|one| {
                let known = self.kinds.as_ref()?.named(&one.kind)?;
                known.kind.merge.as_ref()?;
                Some((one.id.clone(), known.draft_places(one)))
            })
            .collect()
    }

    pub fn for_access(&self) -> BTreeMap<String, OfKind> {
        self.artifacts
            .iter()
            .filter_map(|one| {
                let known = self.kinds.as_ref()?.named(&one.kind)?;
                known
                    .may_run()
                    .then(|| (one.id.clone(), known.of_kind(one)))
            })
            .collect()
    }

    pub fn unavailable(&self) -> impl Iterator<Item = (&ArtifactView, BTreeMap<String, String>)> {
        self.artifacts.iter().filter_map(|there| {
            let known = self.kinds.as_ref()?.named(&there.kind)?;
            if !known.may_run() || there.why.is_some() && !there.gone {
                return None;
            }
            let actions: BTreeMap<_, _> = known
                .actions_at(there)
                .into_iter()
                .filter_map(|action| {
                    let why = if there.gone {
                        "It is gone.".into()
                    } else {
                        known
                            .impossible(there, &action)
                            .or_else(|| action.rests.clone())?
                    };
                    Some((
                        action.name,
                        format!("“{}” cannot be done now. {why}", action.title),
                    ))
                })
                .collect();
            (!actions.is_empty()).then_some((there, actions))
        })
    }

    pub fn title(&self, artifact: &str) -> Option<&str> {
        self.artifacts
            .iter()
            .find(|one| one.id == artifact)
            .map(|one| one.title.as_str())
    }

    pub fn known(&self, name: &str) -> Option<&Arc<Known>> {
        self.kinds.as_ref()?.named(name)
    }

    pub fn pull_requests(&self) -> impl Iterator<Item = &ArtifactView> {
        self.artifacts.iter().filter(|one| {
            let known = self.known(&one.kind);
            known.is_some_and(|known| known.kind.icon.as_deref() == Some("pull_request"))
        })
    }
}

impl AllKinds {
    pub fn named(&self, name: &str) -> Option<&Arc<Known>> {
        self.known.iter().find(|one| one.kind.name == name)
    }

    /// The one with this name, if its program may run.
    pub fn usable(&self, name: &str) -> Reply<&Arc<Known>> {
        let known = self
            .named(name)
            .ok_or_else(|| nothing_here("artifact type"))?;
        match known.why_not() {
            Some(why) => Err(Refusal::new(Problem::Blocked, why)),
            None => Ok(known),
        }
    }

    /// Why nobody opens anything new at this place by themselves: the owner hid that at an artifact type for it,
    /// or nobody can read any more whether they did. That counts also while the artifact type may not run.
    pub fn hides_create(&self, place: &str, address: &str) -> Option<String> {
        let mut known = self.known.iter().filter(|one| one.kind.may_know(address));
        let known = known.find(|one| match one.different.as_ref().map(|one| &one.says) {
            None => false,
            Some(Ok(over)) => over.hides(CREATE, place),
            Some(Err(_)) => one.kind.creates.is_some(),
        });
        if let Some(known) = known {
            return known.opens_at(place).err();
        }
        let (kind, _) = (self.lost.iter()).find(|(_, over)| over.hides(CREATE, place))?;
        Some(hid("Open a new one", kind, place))
    }

    /// Those that may run and may know this address.
    pub fn that_know(&self, address: &str) -> Vec<&Arc<Known>> {
        let mut all: Vec<_> = self.known.iter().collect();
        all.retain(|one| one.may_run() && one.kind.may_know(address));
        all
    }

    /// The artifact types for which it is worth waiting. One whose files changed only stands still, and a
    /// folder that somebody edits right now can be any of them.
    pub fn worth_waiting_for(&self) -> BTreeSet<String> {
        let there = |name: &&String| !self.refused.is_empty() || self.named(name).is_some();
        self.holding.iter().filter(there).cloned().collect()
    }
}

const UNSURE: &str = "Nobody knows for sure where this is, and at some places you changed this action. So it can be \
                      another one than you would want here.";

/// Each folder in here that says that it is an artifact type.
fn inside(folder: &Path) -> Vec<PathBuf> {
    let old = folder.with_file_name("kinds");
    let roots = [
        Some(folder),
        (folder.ends_with("artifact-types")).then_some(old.as_path()),
    ];
    let entries = roots
        .into_iter()
        .flatten()
        .filter_map(|root| fs::read_dir(root).ok())
        .flatten()
        .flatten();
    let mut all: Vec<_> = entries.map(|entry| entry.path()).collect();
    all.retain(|folder| {
        folder.join("artifact-type.json").exists() || folder.join("kind.json").exists()
    });
    all.sort();
    all
}

// These bundled contracts predate effect. Their approved files stay valid. Changing even one file
// makes a missing declaration count as Change, also for an action that borrowed a familiar name.
fn bundled_effect(
    kind: &str,
    digest: &str,
    action: &str,
) -> Option<orchard_core::effective::Effect> {
    use orchard_core::effective::Effect::*;
    match (kind, digest, action) {
        (
            "orchard/flag-file",
            "0477eb856e4f013e2c8ae86efef986c712cd7760678384b517e101f67e58bc1b",
            "switch" | "set_share" | "advance" | "roll_out" | "set_default" | "finish_rollout",
        ) => Some(Change),
        (
            "orchard/jira-ticket",
            "07a0047eec178052233ff4a1c6813ccad682356dfac308e58cc2dc2c4248eae2",
            "comment",
        ) => Some(Comment),
        (
            "orchard/jira-ticket",
            "07a0047eec178052233ff4a1c6813ccad682356dfac308e58cc2dc2c4248eae2",
            "move" | "assign",
        ) => Some(Change),
        (
            "orchard/pull-request",
            "727bc3a73b240ccc7fcf1f0f9aeebed1b507ee11e5c8ec4721a4d1deab72c062"
            | "3e0557fa5fa0e6fbcdc7bc0867333e9155e77618772c116db9313f4987a4bc31",
            action,
        ) => match action {
            "comment" | "answer" => Some(Comment),
            "ask_review" | "close" | "make_ready" => Some(Change),
            "merge" => Some(Merge),
            _ => None,
        },
        (
            "orchard/slack-thread",
            "064ee70d65444ed0e6f126c6c8f3601fd97a44798bc383beb8a423f8d2237dca",
            "answer",
        ) => Some(Comment),
        (
            "orchard/slack-thread",
            "064ee70d65444ed0e6f126c6c8f3601fd97a44798bc383beb8a423f8d2237dca",
            "call" | "react",
        ) => Some(Change),
        _ => None,
    }
}

#[test]
fn each_bundled_action_declares_what_permission_it_needs() {
    let folders = inside(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../artifact-types"));
    let kinds = packs::load_kinds(&folders);
    assert!(kinds.refused.is_empty());
    assert!(!kinds.ready.is_empty());
    for kind in kinds.ready {
        let mut files = kind.files().unwrap();
        let known = digest(&files);
        files[0].1.push(b' ');
        let changed = digest(&files);
        for action in kind.actions {
            assert!(
                action.effect.is_some()
                    || bundled_effect(&kind.name, &known, &action.name).is_some(),
                "{} {} {known}",
                kind.name,
                action.name
            );
            assert!(bundled_effect(&kind.name, &changed, &action.name).is_none());
        }
    }
}

/// All files of an artifact type as one text.
fn digest(files: &[(PathBuf, Vec<u8>)]) -> String {
    let mut all = Sha256::new();
    // Decision 018. Old approvals include the sorted path. Only the root description
    // has two spellings. The loader rejects a folder with both before we get here.
    let mut ordered: Vec<_> = files
        .iter()
        .map(|(place, content)| {
            let path = if place == Path::new("artifact-type.json") {
                Path::new("kind.json")
            } else {
                place.as_path()
            };
            (path, content.as_slice())
        })
        .collect();
    ordered.sort_unstable_by_key(|(path, _)| *path);
    for (place, content) in ordered {
        for part in [place.as_os_str().as_encoded_bytes(), content] {
            all.update(part.len().to_le_bytes());
            all.update(part);
        }
    }
    secret::hex(&all.finalize())
}

fn read(
    own: &Path,
    attached: &Path,
    copied: &Path,
    yeses: Vec<KindYes>,
    mut different: Vec<OverrideView>,
) -> AllKinds {
    let own: Vec<_> = inside(own);
    let copied = Copies::read(copied);
    let copies = copied.iter().map(|one| one.main(&yeses)).collect();
    let folders = [own.clone(), inside(attached), copies].concat();
    let own: BTreeSet<_> = (own.iter())
        .filter_map(|folder| folder.canonicalize().ok())
        .collect();
    let loaded = packs::load_kinds(&folders);
    let mut refused = loaded.refused;
    let mut yes: BTreeMap<_, _> = (yeses.into_iter())
        .map(|yes| (yes.kind.clone(), yes))
        .collect();
    let holding = yes.values().filter(|yes| yes.holds);
    let holding = holding.map(|yes| yes.kind.clone()).collect();
    let mut known = Vec::new();
    for kind in loaded.ready {
        let (is_own, yes) = (own.contains(kind.folder()), yes.remove(&kind.name));
        match Known::of(kind, is_own, yes) {
            Ok(one) => known.push(one),
            Err(invalid) => refused.push(invalid),
        }
    }
    for known in &mut known {
        copied.iter().for_each(|copies| copies.join(known));
    }
    let known = known.into_iter().map(|known| {
        let its = different
            .extract_if(.., |over| over.kind == known.kind.name)
            .next();
        Arc::new(known.with(its))
    });
    let known = known.collect();
    let lost = different.into_iter().filter_map(|over| {
        let says = parse_override(&over.kind, &over.text).ok()?;
        Some((over.kind, says))
    });
    AllKinds {
        known,
        refused,
        holding,
        lost: lost.collect(),
    }
}

impl Orchard {
    /// Where the owner puts an artifact type of somebody else.
    fn kinds_folder(&self) -> PathBuf {
        self.places.root().join("artifact-types")
    }

    pub(super) async fn read_kinds(&self) -> Reply<AllKinds> {
        let yeses = self.store.kind_yeses(SPACE).await?;
        let different = self.store.overrides(SPACE).await?;
        let (own, attached) = (self.options.own_kinds.clone(), self.kinds_folder());
        let copied = self.copied_kinds();
        blocking(move || read(&own, &attached, &copied, yeses, different)).await
    }

    pub(super) async fn all_kinds(&self) -> Reply<AllKinds> {
        let all = self.read_kinds().await?;
        let places: Vec<_> = all
            .known
            .iter()
            .filter(|one| one.kind.contains)
            .map(|one| one.kind.name.clone())
            .collect();
        self.store.deployment_kinds(SPACE, &places).await?;
        Ok(all)
    }

    /// Whether the owner's yes is still there and its files are still those. This is a look and no lock,
    /// so whoever starts the program looks right before.
    pub(super) async fn still_agreed(&self, known: &Arc<Known>) -> Result<(), String> {
        let yeses = self.store.kind_yeses(SPACE).await;
        let yeses = yeses.map_err(|error| Refusal::from(error).message)?;
        let holds = |yes: &KindYes| {
            yes.kind == known.kind.name
                && yes.holds
                && yes.digest == known.digest
                && known.yes.as_ref().is_some_and(|prior| prior.at == yes.at)
        };
        if !yeses.iter().any(holds) {
            return Err(format!(
                "You did not agree to these files of {}",
                known.kind.title
            ));
        }
        // Its program starts by path, so the folder that is there now counts, and not the one that was
        // opened before.
        let before = known.clone();
        let same = blocking(move || {
            let folder = before.kind.folder();
            let now = packs::Kind::load(folder).and_then(|kind| {
                let same_place = kind.folder() == folder;
                Ok(same_place && digest(&kind.files()?) == before.digest)
            });
            now.unwrap_or(false)
        });
        match same.await {
            Ok(true) => Ok(()),
            Ok(false) => Err(format!(
                "The files of {} have changed since your yes",
                known.kind.title
            )),
            Err(refusal) => Err(refusal.message),
        }
    }

    /// Reads the files of every artifact type, so only if something is linked at all.
    pub(super) async fn linked(&self) -> Reply<Linked> {
        let mut artifacts = self.store.artifacts(SPACE).await?;
        artifacts.retain(|one| !one.links.is_empty());
        let kinds = match artifacts.is_empty() {
            true => None,
            false => Some(self.all_kinds().await?),
        };
        Ok(Linked { artifacts, kinds })
    }

    /// The panel out of the files that the owner agreed to.
    pub(super) async fn panel_of(&self, kind: &str) -> Reply<Vec<u8>> {
        let all = self.all_kinds().await?;
        let panel = all.usable(kind)?.panel.clone();
        panel.ok_or_else(|| nothing_here("panel"))
    }

    pub(super) fn panel_at(&self, known: &Known) -> Option<PanelAt> {
        let has_one = known.may_run() && known.panel.is_some();
        has_one.then(|| PanelAt {
            address: self.panels.address(&known.kind.name, &known.digest),
            version: known.digest.clone(),
        })
    }

    pub(super) async fn show_kinds(&self) -> Reply<Kinds> {
        let folder = self.kinds_folder();
        let made = folder.clone();
        blocking(move || crate::data::private_folder(&made)).await??;
        let all = self.all_kinds().await?;
        let there = self.store.artifacts(SPACE).await?;
        let linked = there.iter().filter(|one| !one.links.is_empty());
        let mut missing: Vec<_> = linked.map(|one| one.kind.clone()).collect();
        missing.retain(|kind| all.named(kind).is_none());
        missing.sort();
        missing.dedup();
        let chosen = self.store.chosen_people(SPACE).await?;
        let mut attached = Vec::new();
        for known in &all.known {
            let why = self.artifacts.why(&known.kind.name);
            let mut one = show(known, &chosen, why, &there);
            if known.copied_from.is_some() || known.asks_again() {
                one.uses = self.uses_of(known).await?;
                if let Some(newer) = one.newer.as_mut() {
                    newer.uses.clone_from(&one.uses);
                }
            }
            attached.push(one);
        }
        Ok(Kinds {
            missing,
            attached,
            refused: (all.refused.into_iter())
                .map(|refused| Refused {
                    what: FolderKind::Kind,
                    folder: refused.path.display().to_string(),
                    why: refused.why,
                })
                .collect(),
            folder: folder.display().to_string(),
        })
    }

    pub(super) async fn agree_to_files(
        &self,
        owner: &str,
        kind: &str,
        agree: AgreeToKind,
    ) -> Reply<Kinds> {
        let _turn = self.owner_turn.lock().await;
        let all = self.all_kinds().await?;
        let known = all
            .named(kind)
            .ok_or_else(|| nothing_here("artifact type"))?;
        let newer = known.newer.as_deref();
        let known = newer
            .filter(|one| one.digest == agree.shown)
            .unwrap_or(known);
        let tap = tap(owner, &agree.request_id);
        let over = known.different.as_ref().map(|one| one.view.number);
        if (known.digest != agree.shown || over != agree.over) && !self.store.was_made(tap).await? {
            return Err(outdated(
                "Its files or what is different for you have changed since.",
            ));
        }
        let agreed = (self.store).agree_to_kind(tap, kind, &agree.shown, &known.files, agree.over);
        did(agreed.await?)?;
        self.changed();
        self.look_soon.notify_one();
        self.asks_anew_soon().await?;
        self.create_soon();
        self.show_kinds().await
    }

    pub(super) async fn take_back_files(
        &self,
        owner: &str,
        kind: &str,
        back: TakeBackKind,
    ) -> Reply<Kinds> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &back.request_id);
        let yeses = self.store.kind_yeses(SPACE).await?;
        let shown = yeses.iter().find(|yes| yes.kind == kind);
        // Zero is no moment at which anybody agreed, so the store refuses that as outdated.
        let shown = shown.filter(|yes| moment(yes.at) == back.at);
        let at = shown.map_or(0, |yes| yes.at);
        did(self.store.take_back_kind(tap, kind, at).await?)?;
        self.changed();
        self.show_kinds().await
    }

    pub(super) async fn choose(&self, owner: &str, kind: &str, new: ChoosePerson) -> Reply<Kinds> {
        let person = new.person.as_deref();
        let person = person.map(|id| (id, new.name.as_deref().unwrap_or(id)));
        let tap = tap(owner, &new.request_id);
        did((self.store.choose_person(tap, kind, person, new.choose)).await?)?;
        self.changed();
        self.show_kinds().await
    }
}

fn show(
    known: &Known,
    chosen: &[orchard_store::ChosenPerson],
    why: Option<String>,
    there: &[ArtifactView],
) -> Kind {
    let kind = &known.kind;
    let mine = || chosen.iter().filter(|person| person.kind == kind.name);
    let agreed = known.yes.as_ref().filter(|_| known.may_run());
    let holds = known.yes.as_ref().filter(|yes| yes.holds);
    Kind {
        id: kind.name.clone(),
        version: kind.version.clone(),
        title: kind.title.clone(),
        description: kind.description.clone(),
        folder: kind.folder().display().to_string(),
        rename: match (
            kind.folder().parent().is_some_and(|root| root.ends_with("kinds")),
            known.rename_manifest,
        ) {
            (true, true) => Some("Move this folder from kinds to artifact-types and rename kind.json to artifact-type.json.".into()),
            (true, false) => Some("Move this folder from kinds to artifact-types.".into()),
            (false, true) if known.copied_from.is_some() => Some("Rename kind.json to artifact-type.json in the original folder for the next update.".into()),
            (false, true) => Some("Rename kind.json to artifact-type.json.".into()),
            _ => None,
        },
        own: known.own,
        command: kind.command.join(" "),
        service: kind.service.clone(),
        supports: kind.supports.as_ref().map(|s| ArtifactSupport {
            family: s.family.clone(),
            form: s.form.clone(),
            parts: s.parts.clone(),
            basis: s.basis.clone(),
            state: s.state.as_ref().map(|state| state.field.clone()),
            terminal: s
                .state
                .as_ref()
                .map(|state| state.terminal.clone())
                .unwrap_or_default(),
            again: s.state.as_ref().and_then(|state| state.again.clone()),
        }),
        reaches: kind.reaches.clone(),
        shown: known.digest.clone(),
        finds: (kind.finds.iter())
            .map(|one| KindFinds {
                says: one.says.clone(),
                example: one.example.clone(),
                starts: one.starts.clone(),
            })
            .collect(),
        fields: shown_fields(known.fields_in(Place::Everywhere)),
        entries: (kind.entries.iter())
            .map(|(name, title)| KindEntry {
                name: name.clone(),
                title: title.clone(),
            })
            .collect(),
        events: known.events(),
        actions: actions(known, known.actions_in(Place::Everywhere)),
        moments: kind.moments.iter().map(|one| one.name().into()).collect(),
        creates: kind.creates.is_some(),
        has_panel: known.panel.is_some(),
        contains: known.kind.contains,
        changed: known.changed(),
        people: mine()
            .filter_map(|person| {
                Some(ChosenPerson {
                    id: person.id.clone()?,
                    name: person.name.clone(),
                })
            })
            .collect(),
        everyone: mine().any(|person| person.id.is_none()),
        icon: kind.icon.clone(),
        token: kind.token.as_ref().map(|command| command.join(" ")),
        agreed_at: agreed.map(|yes| moment(yes.at)),
        yes_at: holds.map(|yes| moment(yes.at)),
        why: why.filter(|_| known.may_run()),
        uses: vec![],
        copied_from: known.copied_from.clone(),
        newer: (known.newer.as_ref()).map(|newer| Box::new(show(newer, &[], None, there))),
        settings: known.shown_settings(),
        over: known.shown_different(there),
        place: kind.place.as_ref().map(|place| KindPlace {
            title: place.title.clone(),
            example: place.example.clone(),
        }),
        parts: kind.parts.as_ref().map(|parts| KindParts {
            title: parts.title.clone(),
            outcomes: parts.outcomes.clone(),
        }),
    }
}

pub(super) fn shown_fields(all: Vec<Titled>) -> Vec<KindField> {
    let all = all.into_iter().map(|one| KindField {
        of: field_type(one.field.of),
        closed: one.field.of.is_closed(),
        name: one.field.name,
        title: one.title,
        values: one.values,
        value_titles: one.value_titles,
    });
    all.collect()
}

pub(super) fn actions(known: &Known, all: Vec<Effective>) -> Vec<KindAction> {
    all.into_iter().map(|one| action(known, one)).collect()
}

fn action(known: &Known, action: Effective) -> KindAction {
    let kind = &known.kind;
    // An entry says the title of its sort, so its input does too.
    let sorts = |names: &[String]| {
        let sorts = kind.entries.iter().filter(|(name, _)| names.contains(name));
        sorts.map(|(_, title)| title.clone()).collect()
    };
    let input = action.inputs.iter().map(|input| KindInput {
        name: input.name.clone(),
        title: input.title.clone(),
        of: field_type(input.of),
        values: input.values.clone(),
        value_titles: input.value_titles.clone(),
        entries: sorts(&input.entries),
        starts_with: input.starts_with.clone(),
        values_from: input.values_from.clone(),
        optional: input.optional,
        at_least: input.at_least.map(|n| scalar(&Value::Number(n))),
        at_most: input.at_most.map(|n| scalar(&Value::Number(n))),
    });
    let title_of = |name: &String| kind.action(name).map(|of| of.title.clone());
    let from = action.from.iter();
    let given = |(name, value): (&String, &Value)| InputValue {
        name: name.clone(),
        value: scalar(value),
    };
    let only_you = known.is_yes_after_draft(&action).then_some(true);
    KindAction {
        input: input.collect(),
        shown: known.shown(&action),
        fixed: (action.fixed.iter())
            .map(|(input, value)| FixedInput {
                name: input.name.clone(),
                title: input.title.clone(),
                value: scalar(value),
                value_title: match value {
                    Value::Text(value) => input.value_titles.get(value).cloned(),
                    _ => None,
                },
            })
            .collect(),
        starts: action.starts.iter().map(given).collect(),
        from: from
            .filter_map(|(key, from)| Some((key.clone(), from_you(*from)?)))
            .collect(),
        can_ask: action.can_ask,
        stands_in_for: action.stands_in_for.as_ref().and_then(title_of),
        unprotected: action.unprotected,
        unsure: action.may_differ.then(|| UNSURE.into()),
        rests: action.rests.clone(),
        only_you,
        name: action.name,
        title: action.title,
        says: action.says,
        changes: action.changes,
        protects: action.protects,
        suggests: action.suggests.iter().map(condition).collect(),
        always: action.always.iter().map(condition).collect(),
        possible_if: action.possible_if.iter().map(condition).collect(),
        seen_by_others: action.seen_by_others,
        can_be_undone: action.can_be_undone,
        choices: (action.choices.iter())
            .map(|one| KindChoice {
                name: one.name.clone(),
                title: one.title.clone(),
                says: one.says.clone(),
                conditions: one.conditions.iter().map(condition).collect(),
            })
            .collect(),
        risk: action.risk,
        later: action.later.map(|later| KindLater {
            minutes: later.minutes.into(),
            part: later.part,
        }),
    }
}

pub(super) fn condition(condition: &OfCore) -> Condition {
    let number = |n: f64| Some(number(n));
    let (is, at_least, at_most) = match &condition.test {
        Test::Is(value) => (Some(scalar(value)), None, None),
        Test::AtLeast(n) => (None, number(*n), None),
        Test::AtMost(n) => (None, None, number(*n)),
    };
    Condition {
        field: condition.of.key().into_owned(),
        is,
        at_least,
        at_most,
    }
}

pub(super) fn number(n: f64) -> Scalar {
    scalar(&Value::Number(n))
}

/// What the owner or an agent sent for `name`.
pub(super) fn value(name: &str, given: &Scalar) -> Reply<Value> {
    let refuse = |why| Err(Refusal::new(Problem::Invalid, format!("{name} {why}")));
    match given {
        Scalar::YesNo(yes) => Ok(Value::YesNo(*yes)),
        Scalar::Number(n) => match n.as_f64() {
            Some(n) => Ok(Value::Number(n)),
            None => refuse("is no number that Orchard can hold."),
        },
        Scalar::Text(text) if packs::is_plain(text) => Ok(Value::Text(text.clone())),
        Scalar::Text(_) => refuse("has characters that nobody can see."),
    }
}

pub(super) fn scalar(value: &Value) -> Scalar {
    match json_of(value) {
        serde_json::Value::Bool(yes) => Scalar::YesNo(yes),
        serde_json::Value::Number(n) => Scalar::Number(n),
        serde_json::Value::String(text) => Scalar::Text(text),
        other => Scalar::Text(other.to_string()),
    }
}

pub(super) fn field_type(of: Type) -> FieldType {
    match of {
        Type::Number => FieldType::Number,
        Type::Choice => FieldType::Choice,
        Type::Time => FieldType::Time,
        Type::YesNo => FieldType::YesNo,
        Type::Text => FieldType::Text,
        Type::LongText => FieldType::LongText,
        Type::Link => FieldType::Link,
    }
}

pub(super) fn how(how: HowOfCore) -> How {
    match how {
        HowOfCore::Observe => How::Observe,
        HowOfCore::Batch => How::Batch,
        HowOfCore::Wake => How::Wake,
    }
}

pub(super) fn how_of(how: How) -> HowOfCore {
    match how {
        How::Observe => HowOfCore::Observe,
        How::Batch => HowOfCore::Batch,
        How::Wake => HowOfCore::Wake,
    }
}
