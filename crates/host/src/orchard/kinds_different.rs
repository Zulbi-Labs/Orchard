//! What is different for the owner at an artifact type: one text, a look at what it would change, and the yes to
//! exactly that. What it means is in [`orchard_core::effective`].

use std::sync::Arc;

use orchard_core::{
    artifact::{Asker, Reach, Values, Who, shown},
    effective::{Effective, Layer, Override, Place, Resolved, resolve},
};
use orchard_packs::{self as packs, NoFit, json_of, parse_override, read_override};
use orchard_store::{ArtifactView, OverrideView, RuleHere};
use serde_json::json;
use sha2::{Digest, Sha256};

use super::{
    Orchard, Reply, SPACE, fault,
    kinds::{Known, condition, scalar},
    nothing_here,
    owner::{did, outdated, tap},
    runs::now,
    show::moment,
    who_may::read_all,
};
use crate::{secret, types::*};

#[derive(Clone)]
pub(super) struct Different {
    pub view: OverrideView,
    /// Or why nobody can read it any more. Then no action of the artifact type can happen.
    pub says: Result<Override, String>,
}

impl Different {
    pub fn of(kind: &packs::Kind, view: OverrideView) -> Self {
        let says = parse_override(&kind.name, &view.text).map_err(|why| {
            let why = said(why).into_iter().map(|one| one.why);
            format!(
                "What is different for you cannot be read any more: {}. Change it in Settings.",
                why.collect::<Vec<_>>().join(", ")
            )
        });
        Self { view, says }
    }

    pub fn places(&self) -> impl Iterator<Item = &String> {
        self.says.iter().flat_map(|over| over.places.keys())
    }
}

fn said(all: Vec<NoFit>) -> Vec<OverrideProblem> {
    let all = all.into_iter().map(|NoFit { at, why }| OverrideProblem {
        at,
        why: why.trim_end_matches('.').into(),
    });
    all.collect()
}

pub(super) fn from_you(layer: Layer) -> Option<FromYou> {
    match layer {
        Layer::Kind => None,
        Layer::Everywhere => Some(FromYou::Everywhere),
        Layer::Place => Some(FromYou::Place),
    }
}

/// The files alone if the owner changed nothing about this action here, so older rules go on.
pub(super) fn stands_for(files: &str, action: &Effective) -> String {
    if !action.changed && !action.may_differ {
        return files.into();
    }
    let fixed = action.fixed.iter();
    let fixed: Vec<_> = fixed
        .map(|(input, value)| (&input.name, json_of(value)))
        .collect();
    let said = |values: &Values| -> Vec<_> {
        let values = values.iter();
        values
            .map(|(name, value)| (name.clone(), json_of(value)))
            .collect()
    };
    let all = json!([
        files,
        [&action.name, &action.runs, &action.title, &action.says],
        fixed,
        said(&action.starts),
        said(&action.settings),
        action.may_differ,
        action.later.as_ref().map(|later| {
            let said = [&later.happened, &later.instead, &later.failed];
            let said = said.map(|all| all.iter().map(condition).collect::<Vec<_>>());
            let ends = [&later.also, &later.flaky, &later.real];
            json!([&later.part, later.minutes, ends, said])
        }),
    ]);
    secret::hex(&Sha256::digest(all.to_string()))
}

/// A sentence for each thing that is different: everywhere from the artifact type, and at a place from everywhere.
fn changes(known: &Known, over: &Override) -> Vec<String> {
    let of_kind = resolve(known.kind.says(), None, Place::Everywhere);
    let everywhere = known.at(Place::Everywhere);
    let mut all = differences(known, &of_kind, &everywhere, Place::Everywhere);
    for name in over.places.keys() {
        let place = Place::At(name);
        let there = differences(known, &everywhere, &known.at(place), place);
        all.extend(there);
    }
    all
}

fn differences(known: &Known, was: &Resolved, now: &Resolved, place: Place<'_>) -> Vec<String> {
    let kind = &known.kind;
    let mut all = Vec::new();
    // These sentences name the place themselves.
    let mut allowed = Vec::new();
    let mut say = |what: String| {
        all.push(match place {
            Place::At(name) => format!("For {name}: {what}"),
            _ => what,
        });
    };
    for (input, _) in &kind.settings {
        let value = &now.settings[&input.name];
        if was.settings[&input.name] != *value {
            let value = shown(value, &input.value_titles);
            say(format!("“{}” is “{value}”.", input.title));
        }
    }
    for (before, field) in was.fields.iter().zip(&now.fields) {
        let title = &field.title;
        if before.title != *title {
            say(format!("“{}” is called “{title}”.", before.title));
        }
        for (value, new) in &field.value_titles {
            let before = before.value_titles.get(value).unwrap_or(value);
            if before != new {
                say(format!("At “{title}”, “{before}” is called “{new}”."));
            }
        }
    }
    for one in &now.hidden {
        if was.hidden.iter().any(|before| before.name == one.name) {
            continue;
        }
        let title = was.action(&one.name).map(|one| &one.title);
        let title = title.or(kind.described(&one.name).map(|own| &own.title));
        let title = title.unwrap_or(&one.title);
        say(format!(
            "Nobody can see or trigger “{title}”, not even you."
        ));
    }
    // One that rests does nothing, and stands under the reasons for that.
    for action in now.all().filter(|one| one.rests.is_none()) {
        let before = was.action(&action.name);
        if before.is_some_and(|before| before.is_like(action)) {
            continue;
        }
        if before.is_none_or(|before| {
            let same_choice = Effective {
                who: action.who.clone(),
                ..before.clone()
            };
            !same_choice.is_like(action)
        }) {
            itself(kind, before, action, &mut say);
        }
        if let Some(choice) = &action.who {
            allowed.push(action.rule(choice, reach(place), &now.fields));
        }
    }
    all.append(&mut allowed);
    all
}

/// What this action is now, besides who may trigger it.
fn itself(
    kind: &packs::Kind,
    before: Option<&Effective>,
    action: &Effective,
    say: &mut dyn FnMut(String),
) {
    let title = &action.title;
    let own = kind.described(&action.name);
    let runs = kind.action(&action.runs);
    let runs = runs.map_or(&action.runs, |runs| &runs.title);
    let fixed = action.fixed.iter().map(|(input, value)| {
        let value = shown(value, &input.value_titles);
        format!("“{}” is always “{value}”", input.title)
    });
    let starts = action.starts.iter().filter_map(|(name, value)| {
        let input = action.inputs.iter().find(|input| input.name == *name)?;
        let value = shown(value, &input.value_titles);
        Some(format!("“{}” begins with “{value}”", input.title))
    });
    let with: Vec<_> = fixed.chain(starts).collect();
    let with = match with.is_empty() {
        true => String::new(),
        false => format!(" There {}.", with.join(", and ")),
    };
    // What it was before, unless it does another thing now.
    let same = before.filter(|before| before.runs == action.runs);
    let is_other = same.is_none_or(|same| {
        (&same.title, &same.fixed, &same.starts) != (title, &action.fixed, &action.starts)
    });
    match (own, &action.stands_in_for) {
        (Some(own), Some(_)) if is_other => {
            let more = action.unprotected.as_deref().unwrap_or_default();
            say(format!(
                "“{title}” takes the place of “{}”, and nobody can reach that one. It does \
                 “{runs}”.{with} {more}",
                own.title
            ));
        }
        (None, _) if is_other => {
            let is_new = if before.is_none() { " is new. It" } else { "" };
            say(format!("“{title}”{is_new} does “{runs}”.{with}"));
        }
        (Some(own), None) => {
            if before.is_some() && same.is_none() {
                say(format!("“{}” is the one of the artifact type.", own.title));
            }
            if before.is_none() {
                say(format!("“{}” is there.", own.title));
            }
            let was = same.map_or(&own.title, |same| &same.title);
            if was != title {
                say(format!("“{was}” is called “{title}”."));
            }
            let was = same.map(|same| (&same.fixed, &same.starts));
            if !with.is_empty() && was != Some((&action.fixed, &action.starts)) {
                say(format!("“{title}” is filled in.{with}"));
            }
        }
        _ => {}
    }
    let was = same.map(|same| &same.says);
    let of_kind = kind.described(&action.runs).map(|runs| &runs.says);
    if was.or(of_kind) != Some(&action.says) {
        say(format!("“{title}” says: {}", action.says));
    }
    if action.from.contains_key("later")
        && let Some(later) = &action.later
        && same.is_none_or(|same| same.later.as_ref() != Some(later))
    {
        let tells = match &later.part {
            Some(part) => format!("“{part}” tells how it went"),
            None => "What Orchard reads there tells how it went".into(),
        };
        say(format!(
            "“{title}” only asks for it. {tells}, and after {} minutes there is no answer.",
            later.minutes
        ));
    }
}

fn reach(place: Place<'_>) -> Reach<'_> {
    match place {
        Place::At(place) => Reach::Place(place),
        Place::Everywhere | Place::Unknown => Reach::Everywhere,
    }
}

impl Known {
    /// Whether something would happen without a tap at a task of this artifact now.
    async fn at_once(&self, orchard: &Orchard, there: &ArtifactView) -> Reply<Vec<RuleHere>> {
        let none = Values::new();
        let of_kind = self.of_kind(there);
        let here = orchard.store.rules_here(SPACE, &there.id, &of_kind, now());
        let mut here = here.await?;
        here.retain(|one| {
            let act = of_kind.acts.get(&one.rule.action);
            let later = act.and_then(|act| act.later.as_ref());
            let part = later.and_then(|one| one.later.part.as_deref());
            let choice = &one.rule.choice;
            let may = choice.allows(Asker::Orchard, &none, &one.fields, one.standing, part);
            let action = self.action_at(there, &one.rule.action);
            may.is_ok() && action.is_some_and(|action| self.impossible(there, &action).is_none())
        });
        Ok(here)
    }

    pub(super) fn shown_settings(&self) -> Vec<KindSetting> {
        let said = self
            .different
            .as_ref()
            .and_then(|one| one.says.as_ref().ok());
        let mut values = self.settings_in(Place::Everywhere);
        let all = self.kind.settings.iter().filter_map(|(input, _)| {
            let from_you =
                said.is_some_and(|over| over.defaults.settings.contains_key(&input.name));
            Some(KindSetting {
                name: input.name.clone(),
                title: input.title.clone(),
                value: scalar(&values.remove(&input.name)?),
                from: from_you.then_some(FromYou::Everywhere),
            })
        });
        all.collect()
    }

    pub(super) fn shown_different(&self, there: &[ArtifactView]) -> Option<KindOverride> {
        let Different { view, says } = self.different.as_ref()?;
        let is_used = |place: &&String| {
            let mut there = there.iter().filter(|one| one.kind == view.kind);
            there.any(|one| {
                let its = one.place.place.as_ref();
                its.is_some_and(|its| its.to_lowercase() == place.to_lowercase())
            })
        };
        let unused = says.iter().flat_map(|over| over.places.keys());
        Some(KindOverride {
            number: view.number,
            text: view.text.clone(),
            changes: says
                .as_ref()
                .map_or_else(|_| vec![], |over| changes(self, over)),
            rests: match read_override(&self.kind, &view.text) {
                Ok(_) if view.grants_rest && !Orchard::everywhere(self).is_empty() => {
                    vec![OverrideProblem {
                        at: "Rules".into(),
                        why: "The files changed. Save these rules again to let them run".into(),
                    }]
                }
                Ok(_) => vec![],
                Err(why) => said(why),
            },
            unused_places: unused.filter(|place| !is_used(place)).cloned().collect(),
            by: view.by.clone(),
            at: moment(view.at),
        })
    }
}

impl Orchard {
    /// The artifact type as it would be with this text, or with none.
    fn with_text(known: &Known, text: Option<&str>) -> Result<Known, Vec<OverrideProblem>> {
        let Some(text) = text else {
            return Ok(known.clone().with(None));
        };
        read_override(&known.kind, text).map_err(said)?;
        let now = known.different.as_ref().map_or(0, |one| one.view.number);
        let view = OverrideView {
            grants_rest: false,
            kind: known.kind.name.clone(),
            number: now,
            text: text.into(),
            files: known.digest.clone(),
            by: String::new(),
            at: 0,
        };
        Ok(known.clone().with(Some(view)))
    }

    pub(super) async fn would_change(&self, kind: &str, text: Option<&str>) -> Reply<OverrideLook> {
        let all = self.all_kinds().await?;
        let known = all
            .named(kind)
            .ok_or_else(|| nothing_here("artifact type"))?;
        let mut look = OverrideLook {
            problems: vec![],
            changes: vec![],
            at_once: vec![],
        };
        let would = match Self::with_text(known, text) {
            Ok(would) => would,
            Err(problems) => {
                look.problems = problems;
                return Ok(look);
            }
        };
        if let Some(Ok(over)) = would.different.as_ref().map(|one| &one.says) {
            look.changes = changes(&would, over);
        }
        if !would.may_run() {
            return Ok(look);
        }
        let mut tasks = Vec::new();
        for there in self.store.artifacts(SPACE).await? {
            if there.kind == kind && !there.links.is_empty() {
                let at_once = would.at_once(self, &there).await?;
                tasks.extend(at_once.into_iter().map(|one| one.task));
            }
        }
        if !tasks.is_empty() {
            let lines = self.store.task_lines(SPACE, None).await?.into_iter();
            let lines = lines.filter(|line| tasks.contains(&line.id));
            let lines = lines.map(|line| TaskAtOnce {
                task_id: line.id,
                title: line.title,
            });
            look.at_once = lines.collect();
        }
        Ok(look)
    }

    pub(super) async fn change_kind(
        &self,
        owner: &str,
        kind: &str,
        new: SetOverride,
    ) -> Reply<Kinds> {
        let _turn = self.owner_turn.lock().await;
        let all = self.all_kinds().await?;
        let known = all
            .named(kind)
            .ok_or_else(|| nothing_here("artifact type"))?;
        let tap = tap(owner, &new.request_id);
        if !self.store.was_made(tap).await? {
            if known.digest != new.files {
                return Err(outdated(
                    "The files of this artifact type have changed since.",
                ));
            }
            if let Err(problems) = Self::with_text(known, Some(&new.text)) {
                let all = problems
                    .into_iter()
                    .map(|one| format!("{}: {}.", one.at, one.why));
                let why = all.collect::<Vec<_>>().join(" ");
                return Err(Refusal::new(Problem::Invalid, why));
            }
        }
        let (text, files) = (Some(&*new.text), &new.files);
        let set = (self.store).set_override(tap, kind, text, files, new.after, now());
        did(set.await?)?;
        self.kind_is_different(kind).await;
        self.show_kinds().await
    }

    pub(super) async fn change_nothing(
        &self,
        owner: &str,
        kind: &str,
        remove: RemoveOverride,
    ) -> Reply<Kinds> {
        let _turn = self.owner_turn.lock().await;
        let tap = tap(owner, &remove.request_id);
        if !self.store.was_made(tap).await? {
            let all = self.all_kinds().await?;
            // Without it rules for these files can act again.
            let other = |known: &Arc<Known>| known.digest != remove.files;
            if all.named(kind).is_some_and(other) {
                return Err(outdated(
                    "The files of this artifact type have changed since.",
                ));
            }
        }
        let (files, after) = (&remove.files, remove.after);
        let set = (self.store).set_override(tap, kind, None, files, after, now());
        did(set.await?)?;
        self.kind_is_different(kind).await;
        self.show_kinds().await
    }

    /// Its program may need other settings now, and what may happen by itself can be there already.
    async fn kind_is_different(&self, kind: &str) {
        self.changed();
        self.look_for_rules(kind.into(), None).await;
        self.create_soon();
    }

    pub(super) async fn is_there(
        &self,
        owner: &str,
        artifact: &str,
        confirm: ConfirmPlace,
    ) -> Reply<Artifact> {
        let tap = tap(owner, &confirm.request_id);
        let turn = self.owner_turn.lock().await;
        let all = self.all_kinds().await?;
        if !self.store.was_made(tap).await? {
            let there = self.store.artifact(SPACE, artifact).await?;
            let there = there.ok_or_else(|| nothing_here("artifact"))?.artifact;
            // Another place than the one on screen is refused below.
            if let Some(known) = all.named(&there.kind) {
                let then = self.acts_once_there(known, &there, &confirm.place).await?;
                read_all(confirm.by_itself.as_deref(), &then)?;
            }
        }
        fault::point("place compared");
        did((self.store.confirm_place(tap, artifact, &confirm.place)).await?)?;
        drop(turn);
        self.changed();
        // What counts there may be another value that its program needs. If nobody can look now, the
        // artifact itself says why.
        if let Err(refusal) = self.look_now(&all, artifact).await {
            eprintln!("Nobody looked at a new place: {}", refusal.message);
        }
        self.rules_soon(artifact);
        self.create_soon();
        self.show_artifact(&all, artifact).await
    }

    /// What somebody but the owner may trigger, everywhere or at a place, as an override says it.
    pub(super) fn everywhere(known: &Known) -> Vec<RuleEverywhere> {
        let places = known.different.iter().flat_map(Different::places);
        let places = [Place::Everywhere]
            .into_iter()
            .chain(places.map(|place| Place::At(place)));
        let mut all = Vec::new();
        let everywhere = known.at(Place::Everywhere);
        for place in places {
            for action in known.actions_in(place) {
                let wider = everywhere.action(&action.name);
                let wider = wider.filter(|_| place != Place::Everywhere);
                let choice = action.who.as_ref().filter(|choice| {
                    choice.who != Who::Owner && wider.is_none_or(|wider| wider.who != action.who)
                });
                let Some(choice) = choice else { continue };
                all.push(RuleEverywhere {
                    kind_id: known.kind.name.clone(),
                    who: super::who_may::who(choice.who),
                    says: action.rule(choice, reach(place), &known.fields_in(place)),
                    action: action.name,
                    title: action.title,
                    place: match place {
                        Place::At(place) => Some(place.into()),
                        _ => None,
                    },
                });
            }
        }
        all
    }
}
