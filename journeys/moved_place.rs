// Decides: rights, start
// Guards rights, tap, data: every automatic action waits at each new place until confirmation or a return
//! One table, played against the ticket, review and flag fixtures in their own journeys.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Movement {
    Away,
    Return,
    Twice,
    Reopen,
}

#[test]
fn each_automatic_action_waits_for_its_place() {
    use Movement::*;
    let table = [
        ("tickets", &["comment", "change", "merge"][..]),
        ("reviews", &["review"][..]),
        ("flags", &["rollout", "log"][..]),
    ];
    let (_, actions) = table
        .into_iter()
        .find(|(fixture, _)| *fixture == super::FIXTURE)
        .unwrap();
    for &action in actions {
        for step in [Away, Return, Twice, Reopen] {
            eprintln!("{action} {step:?}");
            super::after_move(action, step);
        }
    }
}
