// Decides: rights, start
//! What accepting this change means for people who already have its flag.
use std::collections::BTreeSet;

use super::{
    Orchard, Reply, SPACE,
    rollouts::{inside_quotes, quoted},
};
use crate::types::{AcceptanceEffect, AcceptanceFact, AcceptanceKind, Behind, DesignRevision};
use orchard_core::{artifact::Contains, behind::Reach};
use orchard_store::{Binding, FinishedStep, OneChange};

fn named(one: &Binding, change: Option<&str>) -> String {
    let mut parts = vec![];
    if let Some(name) = change {
        parts.push(quoted(name));
    }
    parts.push(format!(
        "Flag {} in {}",
        quoted(&one.flag.title),
        quoted(&one.place.title)
    ));
    if let Some(variant) = &one.variant {
        parts.push(format!("Variant {}", quoted(variant)));
    }
    parts.join(" · ")
}

pub(super) fn review_name(action: orchard_store::ReviewAction) -> (&'static str, &'static str) {
    use orchard_store::ReviewAction::*;
    match action {
        Read => ("read_reviews", "Read reviews from chosen people"),
        Reply => ("reply_reviews", "Reply to reviews"),
        Repair => ("repair_reviews", "Repair within the approved design"),
    }
}

pub(super) fn review_effect(rule: &orchard_store::ReviewRule) -> AcceptanceEffect {
    let (action, title) = review_name(rule.action);
    AcceptanceEffect {
        says: title.into(),
        fact: AcceptanceFact {
            kind: AcceptanceKind::Action,
            target: format!("{}@{action}", rule.identity),
            later: false,
            then: vec![],
        },
        rules: None,
    }
}

impl Orchard {
    pub(super) async fn behind(
        &self,
        task: &str,
        design: &DesignRevision,
    ) -> Reply<Option<Behind>> {
        if orchard_core::behind::named(&design.text).is_ok_and(|v| v.is_empty()) {
            return Ok(None);
        }
        let kinds = self.linked().await?.for_access();
        let behind = match self
            .store
            .flags_in_design(SPACE, task, design.number, &kinds)
            .await?
        {
            Ok(all) if all.is_empty() => return Ok(None),
            Ok(all) => Behind {
                says: all
                    .iter()
                    .map(|one| named(one, one.change.as_deref()))
                    .collect(),
                shown: Some(serde_json::to_string(&all).expect("flag links are JSON")),
            },
            Err(why) => Behind {
                says: vec![why],
                shown: None,
            },
        };
        Ok(Some(behind))
    }

    pub(super) async fn binding_for(
        &self,
        view: &OneChange,
        revision: Option<i64>,
    ) -> Reply<Option<(i64, Binding)>> {
        if let Some(revision) = revision
            && let Some(current) = &view.summary.publication
            && revision != current.revision
        {
            if !view.revisions.iter().any(|v| v.number == revision) {
                return Ok(None);
            }
            let kinds = self.linked().await?.for_access();
            let proposed = self
                .store
                .proposed_flag(SPACE, &view.summary.id, revision, &view.line.id, &kinds)
                .await?;
            return Ok(proposed.map(|binding| (current.number + 1, binding)));
        }
        Ok(self.store.flag_of_change(SPACE, &view.line.id).await?)
    }

    pub(super) async fn consequences(
        &self,
        view: &OneChange,
        result: &FinishedStep,
        revision: Option<i64>,
    ) -> Reply<Vec<AcceptanceEffect>> {
        let mut effects = self.linked_merges(view, &result.id).await?;
        if revision.is_none()
            && let Some(artifact) = view
                .line
                .sending
                .as_ref()
                .filter(|s| s.of_design)
                .and_then(|s| s.artifact.as_deref())
        {
            let rules = self
                .store
                .reviews_after_accepting(SPACE, artifact, &result.id)
                .await?;
            effects.extend(
                rules
                    .iter()
                    .filter(|r| r.task == view.summary.id && r.armed)
                    .map(review_effect),
            );
        }
        effects.extend(
            self.audience(view, result, revision, &BTreeSet::new())
                .await?,
        );
        Ok(effects)
    }

    pub(super) async fn audience(
        &self,
        view: &OneChange,
        result: &FinishedStep,
        revision: Option<i64>,
        changing: &BTreeSet<String>,
    ) -> Reply<Vec<AcceptanceEffect>> {
        let mut effects = vec![];
        let Some(approved) = self.binding_for(view, revision).await? else {
            return Ok(effects);
        };
        let kinds = self.linked().await?.for_access();
        let now = self
            .store
            .exposure(SPACE, approved, &result.commit, &kinds)
            .await?;
        let name = named(
            &now.binding,
            Some(view.line.title.as_deref().unwrap_or(&view.summary.title)),
        );
        let may_move = changing.contains(&now.binding.flag.id);
        let reach = match now.reach {
            _ if may_move => "A rule may change who gets it. Orchard cannot tell who will get it.",
            Reach::Off => "Off for everyone.",
            Reach::SomePeople => "This change may reach people as soon as it goes live.",
            Reach::Unknown => "Cannot tell who would get this change.",
            Reach::UnnamedVariant => {
                "Orchard can't tell who gets this. The design does not name the variant."
            }
        };
        let live = match now.live {
            Contains::Yes => "This commit is live.",
            Contains::No => "This commit is not live.",
            Contains::CannotTell => "Deployment unknown.",
        };
        let words = now
            .audience
            .as_deref()
            .filter(|_| !may_move)
            .map(|text| format!(" “{}”.", inside_quotes(text)))
            .unwrap_or_default();
        effects.push(AcceptanceEffect {
            says: format!("{name} · {reach}{words} {live}"),
            fact: AcceptanceFact {
                kind: AcceptanceKind::Exposure,
                target: format!("{}@{}@{may_move}", result.id, now.shown),
                later: false,
                then: vec![],
            },
            rules: None,
        });
        Ok(effects)
    }
}
