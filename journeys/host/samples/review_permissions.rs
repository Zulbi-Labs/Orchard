use orchard_host::types::*;
use serde_json::{Value, json};

use super::{AT, artifact_entry, s};

pub(super) fn handle_reviews() -> Value {
    json!({"phaseId":"p1","accountId":"codex","repair":true,"reviewers":["github.com/102"],"starts":2,"rounds":1,"answer":false})
}

pub(super) fn approval_reviews() -> Value {
    json!({"phaseId":"p","accountId":"a","reviewers":["github.com/102"],"starts":2,"rounds":1,"answer":false})
}

pub(super) fn repair() -> ReviewRepair {
    ReviewRepair {
        why: Some(s("The conversation was resolved.")),
        earlier: Some(EarlierRepairResult {
            result_id: s("r1"),
            generation: 2,
            save: 1,
        }),
        accepted_at: s(AT),
        owner: true,
        head: s("71cc3117"),
        attempt: 1,
        writer: s("Aster"),
        request: s("Keep the alarm on."),
        state: s("Repair stopped"),
        draft: Some(s("71cc3117")),
    }
}

pub(super) fn permission() -> HandleReviews {
    HandleReviews {
        phase_id: s("p1"),
        account_id: s("a"),
        reviewers: vec![s("github.com/102")],
        starts: 2,
        rounds: 1,
        repair: Some(true),
        answer: true,
    }
}

pub fn review_conversation() -> ReviewConversation {
    ReviewConversation {
        project_limit: None,
        assessment: Some(s("This needs a larger change.")),
        needs_owner: Some(s("This change goes beyond the design.")),
        answered: Some(false),
        place: Some(s("clock.js:3")),
        id: s("thread-1"),
        resolved: false,
        outdated: false,
        partial: false,
        comments: vec![artifact_entry()],
    }
}
