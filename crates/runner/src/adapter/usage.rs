//! Only a tool's own final counters. A missing counter never becomes a zero.

use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub tokens: Option<i64>,
    /// In millionths of a US dollar. The Host only keeps a cost for a run paid by key.
    pub cost_micros: Option<i64>,
}

#[derive(Default)]
pub(crate) struct Reports {
    last: Usage,
    contradicted: bool,
}

impl Reports {
    pub(crate) fn baseline(&mut self, reading: Option<i64>, before: Option<i64>) {
        self.contradicted |= reading < before;
    }

    pub(crate) fn report(&mut self, next: Usage) {
        self.baseline(next.tokens, self.last.tokens);
        self.last = next;
        if self.contradicted {
            self.last.tokens = None;
        }
    }

    pub(crate) fn usage(&self) -> Usage {
        self.last
    }
}

pub(super) fn count(value: &Value) -> Option<i64> {
    value.as_i64().filter(|n| *n >= 0)
}

pub(super) fn tokens(usage: &Value, cache: bool) -> Option<i64> {
    if let Some(total) = usage.get("total_tokens") {
        return count(total);
    }
    let mut n = count(&usage["input_tokens"])?.checked_add(count(&usage["output_tokens"])?)?;
    if cache {
        for field in ["cache_read_input_tokens", "cache_creation_input_tokens"] {
            if let Some(part) = usage.get(field) {
                n = n.checked_add(count(part)?)?;
            }
        }
    }
    Some(n)
}

impl Usage {
    pub(super) fn claude(result: &Value) -> Self {
        let cost = result["total_cost_usd"]
            .as_f64()
            .map(|n| (n * 1_000_000.).round());
        #[allow(clippy::cast_possible_truncation)]
        let cost_micros = cost
            .filter(|n| (0.0..=9_007_199_254_740_991.0).contains(n))
            .map(|n| n as i64);
        Self {
            tokens: tokens(&result["usage"], true),
            cost_micros,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Adapter, Antigravity, Claude, Codex, Stream};

    #[test]
    fn a_smaller_total_is_unknown() {
        let mut codex = Codex::installed("").reader();
        let mut claude = Claude::installed("").reader();
        let mut agy = Antigravity::installed("").reader();
        for n in [125, 1, 130] {
            let usage = serde_json::json!({"total_tokens": n});
            let report = serde_json::json!({"type":"turn.completed","usage":usage});
            codex.line(Stream::Out, report.to_string().as_bytes());
            let report = serde_json::json!({"type":"result","usage":usage});
            claude.line(Stream::Out, report.to_string().as_bytes());
            let report = serde_json::json!({"event":"result","result":{"usage":usage}});
            agy.line(Stream::Out, report.to_string().as_bytes());
            for reading in [codex.usage(), claude.usage(), agy.usage()] {
                assert_eq!(reading.tokens, (n == 125).then_some(n));
            }
        }
    }

    #[test]
    fn the_final_report_is_not_a_sum_of_events() {
        let mut claude = Claude::installed("").reader();
        let report = br#"{"type":"result","total_cost_usd":0.0123,"usage":{"input_tokens":5,"output_tokens":6,"cache_read_input_tokens":8,"cache_creation_input_tokens":4}}"#;
        for _ in 0..2 {
            claude.line(Stream::Out, report);
        }
        assert_eq!(
            claude.usage(),
            Usage {
                tokens: Some(23),
                cost_micros: Some(12300)
            }
        );
        let mut codex = Codex::installed("").reader();
        codex.line(Stream::Out,br#"{"type":"turn.completed","usage":{"input_tokens":8,"cached_input_tokens":4,"output_tokens":7}}"#);
        assert_eq!(codex.usage().tokens, Some(15));
        let mut agy = Antigravity::installed("").reader();
        agy.line(
            Stream::Out,
            br#"{"event":"step_update","step_update":{"usage":{"total_tokens":3}}}"#,
        );
        assert_eq!(agy.usage().tokens, None);
        agy.line(
            Stream::Out,
            br#"{"event":"result","result":{"usage":{"total_tokens":20}}}"#,
        );
        assert_eq!(agy.usage().tokens, Some(20));
        for bad in [
            r#"{}"#,
            r#"{"input_tokens":1}"#,
            r#"{"total_tokens":-5}"#,
            r#"{"input_tokens":9223372036854775807,"output_tokens":1}"#,
        ] {
            assert_eq!(tokens(&serde_json::from_str(bad).unwrap(), true), None);
        }
    }
}
