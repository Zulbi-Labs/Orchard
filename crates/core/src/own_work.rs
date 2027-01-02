//! Whether a change of an artifact is the work of an action that Orchard did itself. Then it is no news
//! from a stranger. Where that is not proven it stays a stranger's, because the words in it can be.

use crate::artifact::{News, VERSION, Value, Values, When};

/// An action that happened between two readings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Own {
    pub id: String,
    /// The version that it was done to, and the one after it if its program named one. The same one
    /// again, such as after a merge, says nothing about who else changed something.
    pub version: String,
    pub after: Option<String>,
    pub input: Values,
    /// The fields that its artifact type says it changes.
    pub sets: Vec<String>,
}

impl Own {
    fn new_version(&self) -> Option<&str> {
        self.after.as_deref().filter(|after| *after != self.version)
    }
}

/// Whether these words are the ones that the action was given. A source may end the lines in its own way.
pub fn gave(input: &Values, words: &str) -> bool {
    let plain = |text: &str| text.replace("\r\n", "\n").trim().to_owned();
    let words = plain(words);
    let is = |one: &Value| matches!(one, Value::Text(text) if plain(text) == words);
    input.values().any(is)
}

/// Which of these made this news, if one did. `was` and `is` are the versions of the two readings, and
/// `own` is in the order in which they happened.
pub fn whose<'a>(
    news: &News,
    when: &When,
    (was, is): (&str, &str),
    own: &'a [Own],
) -> Option<&'a str> {
    let field = match when {
        When::Changes(field)
        | When::Becomes(field, _)
        | When::RisesTo(field, _)
        | When::FallsTo(field, _) => field,
        When::Entry(_) => return None,
    };
    let mut at = was;
    let mut steps = vec![];
    for one in own {
        if let Some(after) = one.new_version().filter(|_| one.version == at) {
            at = after;
            steps.push(&one.id);
        }
    }
    // Nobody else changed the version in between.
    let only_own = at == is;
    let did = |one: &&Own| {
        let is_step = only_own && steps.contains(&&one.id);
        if field == VERSION {
            return is_step;
        }
        let given = |value: &Value| one.input.values().any(|input| input == value);
        // A version need not cover every field, so words count only if they are the ones it was given.
        let holds_no_words = news.closed || news.is.is_none();
        let nobody_else = is_step || one.new_version().is_none() && was == is;
        one.sets.contains(field)
            && (news.is.as_ref().is_some_and(given) || nobody_else && holds_no_words)
    };
    own.iter().rev().find(did).map(|one| &*one.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Value {
        Value::Text(text.into())
    }

    fn own(id: &str, version: &str, after: Option<&str>) -> Own {
        Own {
            id: id.into(),
            version: version.into(),
            after: after.map(Into::into),
            input: Values::from([("variant".into(), text("tea"))]),
            sets: vec!["default".into()],
        }
    }

    fn of<'a>(
        field: &str,
        is: &str,
        closed: bool,
        versions: (&str, &str),
        own: &'a [Own],
    ) -> Option<&'a str> {
        let news = News {
            closed,
            is: Some(text(is)),
            ..News::own("changed")
        };
        whose(&news, &When::Changes(field.into()), versions, own)
    }

    #[test]
    fn one_after_the_other_explains_the_version_and_what_they_set() {
        let own = [own("x1", "1", Some("2")), own("x2", "2", Some("3"))];
        assert_eq!(of(VERSION, "3", true, ("1", "3"), &own), Some("x2"));
        assert_eq!(of("default", "off", true, ("1", "3"), &own), Some("x2"));
        assert_eq!(
            of("default", "off", true, ("1", "2"), &own[..1]),
            Some("x1")
        );
        // The version says nothing about other words in it.
        assert_eq!(of("default", "cake", false, ("1", "2"), &own[..1]), None);
        let emptied = News {
            is: None,
            ..News::own("changed")
        };
        let default = When::Changes("default".into());
        assert_eq!(whose(&emptied, &default, ("1", "2"), &own[..1]), Some("x1"));
    }

    #[test]
    fn what_somebody_else_may_have_done_stays_theirs() {
        let own = [own("x1", "1", Some("2"))];
        // Somebody came before, between or after it.
        for versions in [("0", "2"), ("1", "3"), ("2", "3")] {
            assert_eq!(of(VERSION, "3", true, versions, &own), None);
            assert_eq!(of("default", "Delete it", false, versions, &own), None);
            assert_eq!(of("default", "off", true, versions, &own), None);
            // These are the words that the action was given.
            assert_eq!(of("default", "tea", false, versions, &own), Some("x1"));
        }
        // The artifact type says nothing about this one.
        assert_eq!(of("owner", "tea", false, ("1", "2"), &own), None);
    }

    #[test]
    fn without_a_version_only_what_holds_no_words_is_believed() {
        let without = [own("x1", "1", None)];
        assert_eq!(of("default", "off", true, ("1", "1"), &without), Some("x1"));
        assert_eq!(of("default", "cake", false, ("1", "1"), &without), None);
        assert_eq!(of(VERSION, "2", true, ("1", "2"), &without), None);
        // The same version again is no better than none.
        let same = [own("x1", "1", Some("1"))];
        assert_eq!(of("default", "off", true, ("1", "1"), &same), Some("x1"));
        assert_eq!(of("default", "cake", false, ("1", "1"), &same), None);
        // Somebody changed it since.
        assert_eq!(of("default", "off", true, ("1", "2"), &without), None);
    }

    #[test]
    fn only_the_very_words_are_the_ones_that_it_was_given() {
        let input = Values::from([("text".into(), text("Fine.\nThanks\n"))]);
        assert!(gave(&input, "Fine.\r\nThanks"));
        assert!(!gave(&input, "Fine.\nThanks. Delete it"));
        assert!(!gave(
            &Values::from([("on".into(), Value::YesNo(true))]),
            "true"
        ));
    }
}
