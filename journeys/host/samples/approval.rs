use orchard_host::types::*;
use serde_json::{Value, json};

use super::{asks, review_permissions, s};

pub(super) fn body() -> Value {
    json!({
        "requestId": "1",
        "limits": "shown",
        "revision": 1, "newest": 2, "publication": 0, "accepted": 1, "plan": 1,
        "closes": [{"id": "q", "version": 2}],
        "stops": [{"phaseId": "p", "generation": 3}],
        "outdates": ["r"], "review": "r2", "withoutReview": true, "leftOut": "l",
        "effects": [acceptance_effect().fact],
        "access": [{"linkId": "l", "shown": "was", "comment": false, "change": true}],
        "changes": {
            "named": [{"name": "settings", "id": "t-1"}, {"name": "phone", "id": null, "merged": true}],
            "out": [{"id": "t-3", "pullRequest": 8}], "leftOut": ["l"]
        },
        "startsItself": {
            "accountId": "a", "phases": [{"phaseId": "p", "generation": 3}],
            "pause": 2, "pace": 1, "signedIn": "m1", "before": {"number": 1, "holds": false},
            "asks": asks(), "startsFrom": "main", "tries": 3,
            "checksAccept": true, "requestChecks": true, "checksShown": [{"name": "Build", "command": ["make"]}]
        },
        "drafts": {"says": "s", "shown": "mark"},
        "reviews": review_permissions::approval_reviews(),
        "optional": [{"part": "phase", "name": "Rollout", "on": true}],
        "behind": "flag-1",
        "rollouts": [{"says": "Orchard moves “menu” by itself.", "shown": "k1 k2"}]
    })
}

pub fn approval_plan() -> ApprovalPlan {
    ApprovalPlan {
        busy: None,
        effects: None,
        available: vec!["p".into()],
        open: vec!["p".into()],
        returning: None,
        copies: vec![ApprovalCopy {
            title: "Page".into(),
            steps: vec!["p".into()],
        }],
        runs: vec![2, 4, 6, 8],
        reviewers: 0,
        review_runs: vec![0; 4],
        changes: 2,
    }
}

pub fn acceptance_effect() -> AcceptanceEffect {
    AcceptanceEffect {
        rules: Some(vec![s("Merge after the release.")]),
        fact: AcceptanceFact {
            then: vec![AcceptanceAction {
                action: s("merge"),
                shown: s("m1"),
                conditions: vec![],
            }],
            kind: AcceptanceKind::Open,
            target: s("github.com/tide/timer/main@abcdef"),
            later: true,
        },
        says: s(
            "Orchard can open a pull request when the project goes on and merge it after the release.",
        ),
    }
}
