// Decides: rights, start
//! A project can hold work that was allowed elsewhere. It never grants a start.

use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    /// Zero is the owner's explicit choice of no limit. None predates that choice.
    pub tasks: Option<i64>,
    pub tokens: Option<i64>,
    pub running: BTreeSet<String>,
    pub used: i64,
    pub missing: i64,
    pub reviewed: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    Tasks(usize),
    Tokens,
    Unknown,
}

impl std::fmt::Display for Wait {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Tasks(1) => f.write_str("1 task running"),
            Self::Tasks(n) => write!(f, "{n} tasks running"),
            Self::Tokens => f.write_str("Token limit reached"),
            Self::Unknown => f.write_str("Token total unknown"),
        }
    }
}

impl std::error::Error for Wait {}

impl Limits {
    pub fn warning(&self) -> Option<Wait> {
        let limit = self.tokens.filter(|n| *n > 0)?;
        if self.used >= limit {
            Some(Wait::Tokens)
        } else if self.missing > self.reviewed {
            Some(Wait::Unknown)
        } else {
            None
        }
    }

    pub fn full(&self) -> Option<Wait> {
        let limit = self.tasks.filter(|n| *n > 0)?;
        (self.running.len() as u64 >= limit.unsigned_abs())
            .then_some(Wait::Tasks(self.running.len()))
    }

    /// The Lead has no task. Another worker of a running task uses the same place.
    pub fn wait(&self, task: Option<&str>, automatic: bool) -> Option<Wait> {
        if let Some(task) = task
            && !self.running.contains(task)
            && let Some(wait) = self.full()
        {
            return Some(wait);
        }
        if automatic { self.warning() } else { None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_can_go_over_but_cannot_take_another_place() {
        let mut limits = Limits {
            used: 40,
            missing: 1,
            ..Limits::default()
        };
        assert_eq!(limits.wait(Some("a"), true), None);
        limits.tokens = Some(50);
        assert_eq!(limits.wait(None, true), Some(Wait::Unknown));
        assert_eq!(limits.wait(None, false), None);
        limits.reviewed = 1;
        assert_eq!(limits.wait(None, true), None);
        limits.missing += 1;
        assert_eq!(limits.wait(None, true), Some(Wait::Unknown));
        for used in [50, 60] {
            limits.used = used;
            assert_eq!(limits.wait(Some("b"), true), Some(Wait::Tokens));
            assert_eq!(limits.wait(Some("b"), false), None);
        }
        limits.running.extend(["a".into(), "b".into()]);
        limits.tasks = Some(1);
        assert_eq!(limits.wait(Some("c"), false), Some(Wait::Tasks(2)));
        assert_eq!(limits.wait(Some("b"), false), None);
        assert_eq!(limits.wait(None, true), Some(Wait::Tokens));
        limits.tokens = Some(0);
        assert_eq!(limits.wait(None, true), None);
        assert_eq!(limits.wait(Some("a"), true), None);
        assert_eq!(limits.wait(Some("c"), true), Some(Wait::Tasks(2)));
    }
}
