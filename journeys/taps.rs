//! The table in `docs/decisions/005-join.md`: what each tap of the owner is compared with.

pub const LEAVE_REPAIR: &str = "POST /api/tasks/:id/leave-repair";

pub struct Tap {
    /// Such as `POST /api/tasks/:id/design`.
    pub route: String,
    /// The fields of its body that have to be true when the change is made.
    pub compared: Vec<String>,
    /// The fields that the owner chose or wrote.
    pub own: Vec<String>,
}

pub fn table() -> Vec<Tap> {
    let text = include_str!("../docs/decisions/005-join.md");
    let rows = text.lines().filter(|line| line.starts_with("| `POST "));
    let taps: Vec<_> = rows.map(tap).collect();
    assert!(taps.len() > 10, "the table is not there");
    taps
}

fn tap(row: &str) -> Tap {
    let cells: Vec<_> = row.trim_matches('|').split('|').map(names).collect();
    let [route, compared, own] = <[_; 3]>::try_from(cells).expect(row);
    Tap {
        route: route.concat(),
        compared,
        own,
    }
}

/// Everything between backticks.
fn names(cell: &str) -> Vec<String> {
    let parts = cell.split('`').skip(1).step_by(2);
    parts.map(str::to_owned).collect()
}
