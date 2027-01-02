//! A review is a read of the source. It never begins or saves an ordinary look.

use super::*;
use serde_json::Value as Json;

#[derive(PartialEq)]
struct Comparison {
    version: String,
    basis: Option<String>,
    account: Option<String>,
    address: Option<String>,
    place: Option<String>,
    files: String,
    agreed: i64,
    over: Option<i64>,
    link: String,
    number: i64,
}

type Opening = tokio::sync::OnceCell<Option<String>>;
pub(super) type OpenDiffs = BTreeMap<(String, String, i64), std::sync::Weak<Opening>>;

fn stale() -> Refusal {
    outdated("Could not read this comparison. Check the artifact and try again.")
}

fn basis(kind: &OfPacks, fields: &Values) -> Reply<Option<String>> {
    let Some(name) = kind.supports.as_ref().and_then(|s| s.basis.as_ref()) else {
        return Ok(None);
    };
    match fields.get(name) {
        Some(Value::Text(value)) if !value.trim().is_empty() => Ok(Some(value.clone())),
        _ => Err(stale()),
    }
}

impl Comparison {
    fn shown(known: &Known, view: &ArtifactView, link: &str, reading: i64) -> Reply<Self> {
        if !known.kind.supports_part("diff")
            || view.digest != known.digest
            || (known.kind.token.is_some()
                && view.acts_as.as_ref().is_none_or(|id| id.trim().is_empty()))
            || view.access_denied
            || view.gone
            || view.why.is_some()
            || view.version.is_empty()
            || view.reading != reading
            || view.not_before.is_some_and(|at| at > now())
            || view.place.before.is_some()
        {
            return Err(stale());
        }
        let linked = view
            .links
            .iter()
            .find(|one| one.id == link)
            .ok_or_else(stale)?;
        Ok(Self {
            version: view.version.clone(),
            basis: basis(&known.kind, &view.fields)?,
            account: view.acts_as.clone(),
            address: view.link.clone(),
            place: view.place.place.clone(),
            files: known.digest.clone(),
            agreed: known.yes.as_ref().ok_or_else(stale)?.at,
            over: known.different.as_ref().map(|over| over.view.number),
            link: linked.id.clone(),
            number: linked.number,
        })
    }

    fn matches(&self, kind: &OfPacks, look: &artifact::Look) -> bool {
        self.version == look.reading.version
            && self.account == look.acts_as
            && self.address == look.link
            && self.place == look.place
            && basis(kind, &look.reading.fields).is_ok_and(|b| b == self.basis)
    }
}

impl Orchard {
    pub(in crate::orchard) async fn review_diff(
        &self,
        id: &str,
        link: &str,
        reading: i64,
    ) -> Reply<ArtifactDiff> {
        // Share only a request still in flight. Reading the title again proves no patch access.
        let opening = {
            let mut all = lock(&self.artifacts.diffs);
            all.retain(|_, weak| weak.strong_count() > 0);
            let slot = all.entry((id.into(), link.into(), reading)).or_default();
            slot.upgrade()
                .filter(|one| !one.initialized())
                .unwrap_or_else(|| {
                    let one = Arc::new(Opening::new());
                    *slot = Arc::downgrade(&one);
                    one
                })
        };
        let part = opening
            .get_or_init(|| async { self.fetch_diff(id, link, reading).await.ok() })
            .await;
        Ok(ArtifactDiff {
            part: part.clone().ok_or_else(stale)?,
        })
    }

    async fn fetch_diff(&self, id: &str, link: &str, reading: i64) -> Reply<String> {
        let _turn = self.artifacts.turn(id).await;
        let there = self
            .store
            .artifact(SPACE, id)
            .await?
            .ok_or_else(stale)?
            .artifact;
        let all = self.read_kinds().await?;
        let known = all.usable(&there.kind)?;
        let comparison = Comparison::shown(known, &there, link, reading)?;
        let one = packs::ToLook {
            id: there.theirs.clone(),
            settings: known.settings_in(known.place(&there)),
            diff: Some(comparison.version.clone()),
            ..Default::default()
        };
        let answer = self
            .ask_kind(known, move |kind, ask| {
                kind.look(ask, std::slice::from_ref(&one))
                    .ok()?
                    .remove(&one.id)
            })
            .await
            .map_err(|_| stale())?;
        let after = self.read_kinds().await?;
        let current = after.usable(&there.kind)?;
        let saved = self
            .store
            .artifact(SPACE, id)
            .await?
            .ok_or_else(stale)?
            .artifact;
        if comparison != Comparison::shown(current, &saved, link, reading)? {
            return Err(stale());
        }
        let withhold = async |denial| {
            if !self
                .store
                .withhold_comparison(
                    SPACE,
                    &there,
                    (link, comparison.number),
                    comparison.agreed,
                    comparison.over,
                    denial,
                )
                .await?
            {
                return Err(stale());
            }
            self.changed();
            Ok(())
        };
        if matches!(answer, Some(Seen::Denied(..))) {
            withhold(store::ComparisonDenial::Source).await?;
            return Ok(serde_json::json!({"status":"denied", "source":true}).to_string());
        }
        let Some(Seen::Reading(look)) = answer else {
            return Err(stale());
        };
        if look.reading.source_at < there.source_at || !comparison.matches(&known.kind, &look) {
            return Err(stale());
        }
        let details: Json = serde_json::from_str(look.details.as_deref().ok_or_else(stale)?)
            .map_err(|_| stale())?;
        let parts = details["parts"].as_object().ok_or_else(stale)?;
        let denied: Vec<_> = parts
            .iter()
            .filter(|(name, item)| *name != "diff" && item["status"] == "denied")
            .map(|(name, _)| name.as_str())
            .collect();
        let mut part = parts
            .get("diff")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({"status":"unknown"}));
        if !denied.is_empty() {
            let requests: Vec<_> = known
                .kind
                .events
                .iter()
                .filter_map(|event| match &event.event.when {
                    artifact::When::Entry(sort) if event.role.is_some() => Some(sort.as_str()),
                    _ => None,
                })
                .collect();
            withhold(store::ComparisonDenial::Sections {
                names: &denied,
                request_types: &requests,
            })
            .await?;
            part["withheld"] = serde_json::json!(denied);
        } else if !parts.contains_key("diff") {
            return Err(stale());
        }
        if let Some((added, removed)) = part["items"].as_array().and_then(|items| edits(items)) {
            part["added"] = added.into();
            part["removed"] = removed.into();
        }
        Ok(part.to_string())
    }
}

fn edits(items: &[Json]) -> Option<(usize, usize)> {
    fn length(range: &str, sign: char) -> Option<usize> {
        let range = range.strip_prefix(sign)?;
        let (start, count) = range.split_once(',').unwrap_or((range, "1"));
        start.parse::<usize>().ok()?;
        count.parse().ok()
    }
    let (mut added, mut removed) = (0, 0);
    for item in items {
        let mut lines = item["patch"].as_str()?.lines().peekable();
        if lines.peek()?.starts_with("--- ") {
            lines.next();
            lines.next()?.strip_prefix("+++ ")?;
        }
        lines.peek()?;
        while let Some(header) = lines.next() {
            let (ranges, _) = header.strip_prefix("@@ ")?.split_once(" @@")?;
            let (before, after) = ranges.split_once(' ')?;
            let (mut old, mut new) = (length(before, '-')?, length(after, '+')?);
            while let Some(line) = lines.next_if(|line| !line.starts_with("@@ ")) {
                match line.as_bytes().first()? {
                    b'+' => {
                        new = new.checked_sub(1)?;
                        added += 1;
                    }
                    b'-' => {
                        old = old.checked_sub(1)?;
                        removed += 1;
                    }
                    b' ' => {
                        old = old.checked_sub(1)?;
                        new = new.checked_sub(1)?;
                    }
                    _ if line == r"\ No newline at end of file" => {}
                    _ => return None,
                }
            }
            if old != 0 || new != 0 {
                return None;
            }
        }
    }
    (added + removed > 0).then_some((added, removed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn counts_only_edits_in_proven_hunks() {
        let count = |patch| edits(&[json!({"patch":patch})]);
        assert_eq!(
            count("--- a/menu\n+++ b/menu\n@@ -1 +1 @@\n-one\n+two"),
            Some((1, 1))
        );
        assert_eq!(
            count("@@ -0,0 +1,2 @@\n+one\n+two\n@@ -8 +10 @@\n-a\n+b"),
            Some((3, 1))
        );
        for text in [
            "+end",
            "-a\n+b",
            "@@ -1 +1 @@",
            "@@ -1 +1 @@\n-one\n+two\n rest",
            "any words",
        ] {
            assert_eq!(count(text), None);
        }
    }
}
