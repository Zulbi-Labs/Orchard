//! A hold on one merge, for the page of an artifact and for the owner's taps. The store asks for it before
//! anything merges, so nothing here decides whether something may happen. See decision 023.

use orchard_core::{
    artifact::Values,
    merging::{HeldThere, Place, held_there},
};
use orchard_store::{self as store, ArtifactView, HeldElsewhere, HoldView};

use super::{
    Orchard, Reply, SPACE,
    kinds::{AllKinds, Known, scalar},
    owner::{did, outdated, tap},
    show::moment,
};
use crate::types::*;

const TAKE_AWAY: &str = "Take the hold away first if you want it merged.";

fn latest(known: &Known, view: &store::MergeView) -> HeldThere {
    if view.held_at_source {
        HeldThere::Yes
    } else {
        held_there(known.kind.merge.as_ref(), &view.fields)
    }
}

fn elsewhere(kinds: &AllKinds, merge: &store::MergeView) -> Option<Elsewhere> {
    let view = merge.elsewhere.clone()?;
    let by = merge
        .sources
        .iter()
        .find(|one| one.id == view.id && view.held)
        .and_then(|one| holder(kinds.named(&one.kind)?, &one.fields));
    Some(Elsewhere { view, by })
}

pub(super) fn merge_below(title: &str) -> String {
    if title.is_empty() {
        orchard_core::merging::Merging::ON_OPEN.into()
    } else {
        format!("Merge “{title}” first.")
    }
}

/// Why nothing merges it now, also not by a tap.
fn stops(
    (own, other): (Option<&HoldView>, Option<&Elsewhere>),
    known: &Known,
    view: &store::MergeView,
) -> Option<String> {
    if view.repair {
        return Some(
            "Orchard reopened this work for a review. Accept the result before merging.".into(),
        );
    }
    if let Some(own) = own {
        let at = moment(own.at);
        return Some(match &own.on {
            None => format!(
                "{} put this on hold in Orchard, at {at}. {TAKE_AWAY}",
                own.by
            ),
            Some((_, None)) => format!(
                "{} put this change on hold in Orchard, at {at}, in a project that is deleted now. {TAKE_AWAY}",
                own.by
            ),
            Some((_, Some(title))) => format!(
                "{} put “{title}” on hold in Orchard, at {at}, and that is the same change. {TAKE_AWAY}",
                own.by
            ),
        });
    }
    match latest(known, view) {
        HeldThere::NoSuch | HeldThere::No if other.is_none() && view.place.stops_tap() => Some(merge_below(&view.below)),
        HeldThere::NoSuch | HeldThere::No => other.map(|other| match other.view.held {
            true => format!(
                "It is on hold: {}. {TAKE_AWAY} If nobody needs that other one any more, unlink it.",
                said_by(other)
            ),
            false => format!(
                "Nobody can tell now whether somebody holds this merge, so it waits. “{}” is the same change \
                 in Orchard, and what it says about a hold is not known. Look at that one again, or \
                 unlink it if nobody needs it any more.",
                other.view.title
            ),
        }),
        HeldThere::Yes => Some(match holder(known, &view.fields) {
            Some(by) => format!("It is on hold: {by}. {TAKE_AWAY}"),
            None => format!("Somebody put it on hold where it is. {TAKE_AWAY}"),
        }),
        HeldThere::Unknown => Some(
            "Nobody can tell now whether somebody holds this merge, so it waits. Look at it again."
                .into(),
        ),
    }
}

/// Something else that knows the same change, with what holds it as that one says it.
struct Elsewhere {
    view: HeldElsewhere,
    by: Option<String>,
}

fn said_by(other: &Elsewhere) -> String {
    let title = &other.view.title;
    match &other.by {
        Some(by) => format!("{by}, as “{title}” says, which is the same change in Orchard"),
        None => format!("“{title}” is the same change in Orchard, and says that somebody holds it"),
    }
}

/// What holds it at its source, in words of others.
fn holder(known: &Known, now: &Values) -> Option<String> {
    let by = now.get(&known.kind.merge.as_ref()?.held_by)?;
    match scalar(by) {
        Scalar::Text(by) => Some(by).filter(|by| !by.trim().is_empty()),
        _ => None,
    }
}

impl Orchard {
    /// The same for a tap that merges, right after somebody looked.
    pub(super) async fn on_hold(
        &self,
        known: &Known,
        there: &ArtifactView,
    ) -> Reply<Option<String>> {
        let view = self
            .store
            .merge_view(SPACE, &there.id, (&there.kind, &known.of_kind(there)))
            .await?;
        let other = elsewhere(&self.all_kinds().await?, &view);
        Ok(stops((view.own.as_ref(), other.as_ref()), known, &view))
    }

    /// Absent if nothing here can merge it, or if it is merged. And why its merges cannot be tapped now.
    pub(super) async fn merge_hold(
        &self,
        kinds: &AllKinds,
        there: &ArtifactView,
        mut auto_merge: Vec<String>,
    ) -> Reply<(Option<MergeHold>, Option<String>, Place)> {
        let known = kinds.named(&there.kind);
        let of_kind = known.map(|known| known.of_kind(there)).unwrap_or_default();
        let kind = (&*there.kind, &of_kind);
        let view = self.store.merge_view(SPACE, &there.id, kind).await?;
        let own = &view.own;
        let shown = own.as_ref().map(|own| OwnHold {
            number: own.number,
            by: own.by.clone(),
            at: moment(own.at),
            on: own
                .on
                .as_ref()
                .map(|(_, title)| title.clone().unwrap_or_default()),
        });
        let mut queued = false;
        let mut stop_at = None;
        for one in &view.sources {
            let merge = kinds
                .named(&one.kind)
                .and_then(|known| known.kind.merge.as_ref());
            if one.queued || merge.is_some_and(|merge| merge.is_under_way(&one.fields)) {
                queued = true;
                stop_at = one.link.clone();
                break;
            }
        }
        // A hold belongs to the address, so releasing it can let a different card act.
        if own.is_some() {
            for other in view.sources.iter().filter(|one| one.id != there.id) {
                if let Some(card) = self.store.artifact(SPACE, &other.id).await? {
                    let (_, conditions) = self
                        .rules_at(kinds.named(&other.kind), &card.artifact)
                        .await?;
                    auto_merge.extend(conditions);
                }
            }
        }
        let taken_back = if view.repair {
            Some(
                "Orchard reopened this work for a review. Accept the result before merging."
                    .to_owned(),
            )
        } else {
            view.taken_back.map(|why| match why {
            store::TakenBack::Commit => "You took this work back. Orchard will not start a merge by itself.".to_owned(),
            store::TakenBack::OlderDraft => "You took back these files. Orchard cannot tell which commit it was. Accept this result yourself before it can merge by itself.".to_owned(),
        })
        };
        let below = match view.place {
            Place::Free => String::new(),
            Place::OnOpen => format!("“{}” is merged and ", view.below),
            Place::Out | Place::OnAnother | Place::Unread => {
                auto_merge.clear();
                String::new()
            }
        };
        if taken_back.is_some() {
            auto_merge.clear();
        }
        auto_merge.sort();
        auto_merge.dedup();
        let mut after_hold = auto_merge.first().map(|first| {
            let more = if first.is_empty() {
                String::new()
            } else {
                format!(" and {}", auto_merge.join(" or "))
            };
            format!("Without the hold it merges by itself once {below}checks and reviews are good{more}.")
        });
        if own.is_some() {
            let pending = self
                .store
                .confirmations_after_hold(SPACE, &there.id)
                .await?;
            let places = pending
                .iter()
                .map(|at| at.before.as_deref())
                .collect::<std::collections::BTreeSet<_>>();
            for before in places {
                let back = before.map_or_else(String::new, |place| {
                    format!("the artifact returns to “{place}” and ")
                });
                let mut confirmed = format!(
                    "Without the hold the merge you confirmed can go ahead once {back}{below}checks and reviews pass."
                );
                if view.place == Place::OnOpen {
                    confirmed.push(' ');
                    confirmed.push_str(super::confirmed::LOWER_MERGE);
                }
                after_hold = Some(match after_hold {
                    Some(rule) => format!("{confirmed} {rule}"),
                    None => confirmed,
                });
            }
        }
        let Some(known) = known else {
            let Some(own) = shown else {
                return Ok((None, None, view.place));
            };
            let only_own = Some(MergeHold {
                taken_back,
                by_itself: after_hold.as_ref().map(|_| true),
                after_hold,
                own: Some(own),
                there: None,
                unknown: false,
                under_way: view.under_way || queued,
                stop_at: stop_at.or_else(|| view.under_way.then_some(view.link).flatten()),
            });
            return Ok((only_own, None, view.place));
        };
        let other = elsewhere(kinds, &view);
        let now = &view.fields;
        let all = known.actions_at(there);
        let here = all.iter().filter(|one| known.merges(kind, one));
        // Somebody can merge it elsewhere, or by a comment, also if the owner hides the action for it.
        let none = Values::new();
        let own_ones = known.kind.actions.iter();
        let own_ones = own_ones.filter(|one| store::merges(kind, &one.name, &none));
        let merges = here.map(|one| one.later.as_ref());
        let merges: Vec<_> = merges
            .chain(own_ones.map(|one| one.later.as_ref()))
            .collect();
        let can = known.kind.merge.is_some() || !merges.is_empty();
        let is_merged = merges.into_iter().flatten().any(|later| {
            let all = &later.happened;
            !all.is_empty() && all.iter().all(|one| one.holds(now) == Some(true))
        });
        if shown.is_none() && (!can || is_merged) {
            return Ok((None, None, view.place));
        }
        let source = latest(known, &view);
        let asked = !is_merged && view.under_way;
        let hold = MergeHold {
            taken_back,
            by_itself: after_hold.as_ref().map(|_| true),
            after_hold,
            there: match source {
                HeldThere::Yes => Some(holder(known, now).unwrap_or_default()),
                _ => other.as_ref().filter(|one| one.view.held).map(said_by),
            },
            unknown: source == HeldThere::Unknown
                || other.as_ref().is_some_and(|one| !one.view.held),
            // An unsuccessful look gives no permission and cannot cancel a known queue entry.
            under_way: asked || queued,
            stop_at: stop_at.or_else(|| {
                if asked || queued {
                    view.link.clone()
                } else {
                    None
                }
            }),
            own: shown,
        };
        let why = stops((own.as_ref(), other.as_ref()), known, &view);
        Ok((Some(hold), why, view.place))
    }

    pub(super) async fn hold_by_owner(
        &self,
        owner: &str,
        artifact: &str,
        new: HoldMerge,
    ) -> Reply<Artifact> {
        // It waits for no look and no action: what merges asks for it in the same database.
        let tap = tap(owner, &new.request_id);
        did(self.store.hold_merge(tap, artifact).await?)?;
        self.changed();
        self.rules_soon(artifact);
        self.show_artifact(&self.all_kinds().await?, artifact).await
    }

    pub(super) async fn end_hold_by_owner(
        &self,
        owner: &str,
        artifact: &str,
        end: EndHold,
    ) -> Reply<Artifact> {
        let turn = self.owner_turn.lock().await;
        let tap = tap(owner, &end.request_id);
        let all = self.all_kinds().await?;
        if !self.store.was_made(tap).await? {
            let card = self.show_artifact(&all, artifact).await?;
            if card.hold.and_then(|one| one.after_hold) != end.after_hold {
                return Err(outdated("What happens without the hold has changed."));
            }
        }
        did(self.store.end_hold(tap, artifact, end.number).await?)?;
        drop(turn);
        self.changed();
        // What came while it was held counts as held too, and only a look from after the end can tell.
        // Without one the next look does that.
        let _: Reply<()> = self.look_now(&all, artifact).await;
        self.rules_soon(artifact);
        self.show_artifact(&all, artifact).await
    }
}
