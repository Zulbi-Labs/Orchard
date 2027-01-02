//! What the owner keeps for a person, whatever a workflow, a rule, a Lead or an approval from before
//! says. It only ever takes away. See decision 021.

use crate::{
    artifact::{ByShare, Choice, Condition, Of, Test, Value, Values},
    effective::Later,
};

/// Something that Orchard could do without a tap. **A new way by itself belongs to one of these.**
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Action {
    /// A worker or a Lead, also one that goes on.
    Start,
    /// The result of a phase, by the Lead.
    Accept,
    /// Accepted work to where the project's work goes, also a later commit.
    Push,
    Open,
    /// Any words on a pull request.
    Answer,
    Merge,
    /// More people get a flag. Turning it off is never kept back.
    Flag,
    /// Whatever else a rule does at something outside.
    Outside,
    Comment,
    Change,
    Ready,
}

const PULL_REQUEST: &str = "orchard/pull-request";
const FLAG: &str = "orchard/flag-file";

impl Action {
    /// In the order of the page.
    pub const ALL: [Self; 8] = [
        Self::Start,
        Self::Accept,
        Self::Push,
        Self::Open,
        Self::Answer,
        Self::Merge,
        Self::Flag,
        Self::Outside,
    ];

    /// Candidate effects, never a grant. Ready always requires a direct tap.
    pub const TASK: [Self; 10] = [
        Self::Start,
        Self::Accept,
        Self::Push,
        Self::Open,
        Self::Ready,
        Self::Answer,
        Self::Merge,
        Self::Flag,
        Self::Comment,
        Self::Change,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Accept => "accept",
            Self::Push => "push",
            Self::Open => "open",
            Self::Answer => "answer",
            Self::Merge => "merge",
            Self::Flag => "flag",
            Self::Comment => "comment",
            Self::Change => "change",
            Self::Ready => "ready",
            Self::Outside => "outside",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.name() == name)
    }

    /// Beside its switch.
    pub fn title(self) -> &'static str {
        match self {
            Self::Start => "Start an agent",
            Self::Accept => "Accept a result",
            Self::Push => "Push a commit",
            Self::Open => "Open a pull request",
            Self::Answer => "Answer on a pull request",
            Self::Merge => "Merge a pull request",
            Self::Flag => "Open a flag for more people",
            Self::Comment => "Comment",
            Self::Change => "Change",
            Self::Ready => "Make ready",
            Self::Outside => "Change anything else outside Orchard",
        }
    }

    fn doing(self) -> &'static str {
        match self {
            Self::Start => "Starting an agent",
            Self::Accept => "Accepting a result",
            Self::Push => "Pushing a commit",
            Self::Open => "Opening a pull request",
            Self::Answer => "Answering on a pull request",
            Self::Merge => "Merging a pull request",
            Self::Flag => "Opening a flag for more people",
            Self::Comment => "Commenting",
            Self::Change => "Changing an artifact",
            Self::Ready => "Making ready",
            Self::Outside => "Changing this",
        }
    }
}

/// An action of an artifact type, as it is here with everything that the owner changed about it.
#[derive(Clone, Copy, Debug)]
pub struct Does<'a> {
    pub kind: &'a str,
    /// What the owner and agents call it.
    pub name: &'a str,
    /// What its program is told.
    pub runs: &'a str,
    /// How to tell the outcome, if it only asks for something.
    pub later: Option<&'a Later>,
    /// If the artifact type gives something to a share of the people, as a flag does.
    pub share: Option<&'a ByShare>,
    /// What the owner fixed, and what is said besides that as far as anybody knows it yet.
    pub said: [&'a Values; 2],
}

const WORDS: [&str; 2] = ["answer", "comment"];

impl Does<'_> {
    /// All that it is, and one of them is enough to keep it for a person. Nothing if it only turns a flag
    /// off, and only the merge if turning it off merges too. **What nobody can be sure about is more of them, never less.** A comment can make a bot merge,
    /// and that both writes and merges.
    pub fn all(self) -> Vec<Action> {
        self.effects(false)
    }

    /// What the rule could do before the exact input is known.
    pub fn for_choice(self, choice: &Choice) -> Vec<Action> {
        self.effects(choice.leaves_open())
    }

    fn effects(self, open: bool) -> Vec<Action> {
        let is_words = |name: &str| self.kind == PULL_REQUEST && WORDS.contains(&name);
        let writes = is_words(self.runs) || is_words(self.name);
        if !open && self.turns_off() {
            return self
                .merges(writes)
                .then_some(Action::Merge)
                .into_iter()
                .collect();
        }
        let is_flag = self.share.is_some() || self.kind == FLAG;
        let is_known = is_words(self.runs) || self.kind == PULL_REQUEST && merge(self.runs);
        [
            (open || self.merges(writes), Action::Merge),
            (writes, Action::Answer),
            (is_flag, Action::Flag),
            (!is_flag && !is_known, Action::Outside),
        ]
        .into_iter()
        .filter_map(|(is, action)| is.then_some(action))
        .collect()
    }

    fn turns_off(self) -> bool {
        let said = || self.said.into_iter().flatten();
        self.share.is_some_and(|share| {
            let off = &share.off_input;
            self.runs == share.off
                && off.keys().all(|name| said().any(|(one, _)| one == name))
                && said().all(|(name, value)| off.get(name) == Some(value))
        })
    }

    /// By its name, by the words that a bot gets, or by what proves that it happened.
    fn merges(self, writes: bool) -> bool {
        let proves = |one: &Condition| match (&one.of, &one.test) {
            (Of::Part(name), _) => merge_or_queue(name),
            (Of::Field(name), Test::Is(Value::Text(is))) if name == "state" => {
                // Some bots merge the work themselves and close the pull request.
                is == "merged" || writes && is != "open"
            }
            // Such as `auto_merge` or `in_queue`.
            (Of::Field(name), _) => merge_or_queue(name),
        };
        let proven = self.later.is_some_and(|later| {
            later.part.as_deref().is_some_and(merge_or_queue)
                || later.happened.iter().chain(&later.instead).any(proves)
        });
        let mut said = self.said.into_iter().flat_map(Values::values);
        merge(self.name)
            || merge(self.runs)
            || proven
            || said.any(|one| matches!(one, Value::Text(text) if tells_a_bot_to_merge(text)))
    }
}

/// Whether a bot is told here to merge, and not that it should be this version. Then it takes whatever is
/// there once it gets to it.
pub fn orders_any_merge(said: &Values, version: &str) -> bool {
    let names = |text: &str| {
        let ends = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        !version.is_empty()
            && text.match_indices(version).any(|(at, _)| {
                ends(text[..at].chars().next_back())
                    && ends(text[at + version.len()..].chars().next())
            })
    };
    said.values()
        .any(|one| matches!(one, Value::Text(text) if tells_a_bot_to_merge(text) && !names(text)))
}

fn merge(text: &str) -> bool {
    text.to_lowercase().contains("merge")
}

fn merge_or_queue(name: &str) -> bool {
    merge(name) || name.to_lowercase().contains("queue")
}

/// Such as `/merge`, `@bot ship it` or `bors r+`, also with the bot in one line and the word in another.
/// It takes talk about a merge for one too soon rather than too late, and no list can have every word that
/// a bot knows.
fn tells_a_bot_to_merge(text: &str) -> bool {
    const LANDS: [&str; 16] = [
        "approve",
        "approved",
        "automerge",
        "enqueue",
        "fast",
        "ff",
        "integrate",
        "land",
        "lgtm",
        "merge",
        "merged",
        "queue",
        "ship",
        "shipit",
        "squash",
        "submit",
    ];
    let whole = text.to_lowercase();
    let text = without_links(&whole);
    // What stands around it does not matter, such as a bracket. But the way to a file is no command, and
    // neither is the end of an address or of "C++".
    let begins = |text: &str, signs: &[char], not_after: &[char]| {
        let mut before = ' ';
        text.char_indices().any(|(at, c)| {
            let begins = !before.is_alphanumeric() && !not_after.contains(&before);
            before = c;
            let mut rest = text[at + c.len_utf8()..].chars();
            let named = rest.next().is_some_and(|c| !c.is_whitespace() && c != '/');
            begins && signs.contains(&c) && named
        })
    };
    let has = |text: &str, word: &dyn Fn(&str) -> bool| {
        text.split(|c: char| !c.is_alphanumeric()).any(word)
    };
    // A bot can be named right behind a link, so this also looks at all of the text.
    let to_a_bot = begins(&text, &['@'], &[])
        || begins(&whole, &['@'], &['/'])
        || begins(&text, &['+'], &['+'])
        || begins(&whole, &['+'], &['/', '+'])
        || has(&whole, &|word| word == "bors")
        || begins(&text, &['/'], &['/', '.']);
    let mut short = text.split(|c: char| !c.is_alphanumeric() && !['+', '='].contains(&c));
    // Talk about "R+D" is no command, unless a bot is named as well.
    short.any(|word| word == "r+" || word.starts_with("r=") || to_a_bot && word.starts_with("r+"))
        || to_a_bot && (merge(&text) || has(&text, &|word| LANDS.contains(&word)))
}

/// A bot reads no command in the way of a link, and many of them have "merge" in it. Only what is one for
/// sure goes: it begins with its scheme as a word, and ends before the first sign that is rare in one.
pub(crate) fn without_links(text: &str) -> String {
    let mut left = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (before, after) = (&rest[..at], &rest[at + 3..]);
        let scheme = ["https", "http"];
        let begin = scheme.iter().find_map(|scheme| before.strip_suffix(scheme));
        let begin = begin.filter(|begin| {
            let sign = |c: char| c.is_alphanumeric() || ['@', '/', '+'].contains(&c);
            !begin.ends_with(sign) && after.starts_with(|c: char| c.is_ascii_alphanumeric())
        });
        if let Some(begin) = begin {
            left.push_str(begin);
            left.push(' ');
            let part = |c: char| c.is_ascii_alphanumeric() || "-._~/?#%&=+:$!*@".contains(c);
            rest = after.trim_start_matches(part);
        } else {
            left.push_str(&rest[..at + 3]);
            rest = after;
        }
    }
    left + rest
}

/// Where the owner can say it. The widest comes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Space,
    Project,
    Initiative,
    Workflow,
    Task,
    Changed,
}

/// Starts and results belong to one step. Outside effects belong to the task,
/// even after the step that produced the change has finished.
pub fn restriction(
    action: Action,
    step: Option<&str>,
    workflow: &[String],
    task: &[String],
    changed: bool,
    above: Option<Level>,
) -> Option<Level> {
    let asks = |rules: &[String]| {
        rules.iter().any(|rule| {
            rule.split_once(':').is_some_and(|(key, name)| {
                key == action.name()
                    && (!matches!(action, Action::Start | Action::Accept) || step == Some(name))
            })
        })
    };
    above.or_else(|| {
        if action == Action::Ready || asks(workflow) {
            Some(Level::Workflow)
        } else if asks(task) {
            Some(Level::Task)
        } else if changed {
            Some(Level::Changed)
        } else {
            None
        }
    })
}

pub fn check_actions(step: &str, actions: &[String]) -> Result<(), String> {
    for (i, name) in actions.iter().enumerate() {
        if !Action::TASK.iter().any(|one| one.name() == name) || actions[..i].contains(name) {
            return Err(format!("Unknown or repeated action “{name}” for {step}."));
        }
    }
    Ok(())
}

/// **The one rule.** Any level is enough, so the strictest of them wins, and no other level gives it
/// back. If there are more, this is the widest, because without that one the others would not matter.
pub fn strictest<T>(all: impl IntoIterator<Item = (Level, T)>) -> Option<(Level, T)> {
    all.into_iter().min_by_key(|(level, _)| *level)
}

/// Why it waits, in one sentence. `name` is that of the project or the initiative.
pub fn says(action: Action, level: Level, name: &str) -> String {
    let doing = action.doing();
    match level {
        Level::Workflow => format!("{doing} needs your approval in this workflow."),
        Level::Task => format!("{doing} needs your approval for this task."),
        Level::Changed => format!("{name} Review what changed before approving again."),
        Level::Space => format!("{doing} always needs a person in this space."),
        Level::Project => format!("{doing} always needs a person in “{name}”."),
        Level::Initiative => format!("{doing} always needs a person in the initiative “{name}”."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_has_its_own_name_and_words() {
        for action in Action::ALL {
            assert_eq!(Action::named(action.name()), Some(action));
            let same = |other: &&Action| other.title() == action.title();
            assert_eq!(Action::ALL.iter().filter(same).count(), 1, "{action:?}");
        }
        assert_eq!(Action::named("marge"), None);
    }

    #[test]
    fn any_level_is_enough_and_the_widest_one_is_named() {
        use Level::{Initiative, Project, Space};
        assert_eq!(strictest::<()>([]), None);
        for level in [Space, Project, Initiative] {
            assert_eq!(strictest([(level, ())]), Some((level, ())));
        }
        let all = [(Initiative, 3), (Space, 1), (Project, 2)];
        assert_eq!(strictest(all), Some((Space, 1)));
        assert_eq!(strictest([all[0], all[2]]), Some((Project, 2)));
    }

    fn does<'a>(kind: &'a str, name: &'a str, runs: &'a str, none: &'a Values) -> Does<'a> {
        Does {
            kind,
            name,
            runs,
            later: None,
            share: None,
            said: [none, none],
        }
    }

    #[test]
    fn a_bot_that_is_not_told_which_version_merges_any() {
        let said = |text: &str| Values::from([("text".to_owned(), Value::Text(text.into()))]);
        let any = |text: &str| orders_any_merge(&said(text), "a1b2");
        assert!(any("/merge"));
        assert!(any("/merge a1b2c3"), "that is another one");
        assert!(!any("/merge a1b2") && !any("/merge (a1b2)."));
        assert!(!any("Thanks"));
        assert!(orders_any_merge(&said("/merge"), ""));
    }

    #[test]
    fn whatever_a_rule_can_do_belongs_to_one_of_them() {
        let none = Values::new();
        let of = |kind, runs| does(kind, runs, runs, &none).all();
        assert_eq!(of(PULL_REQUEST, "merge"), [Action::Merge]);
        assert_eq!(of(PULL_REQUEST, "answer"), [Action::Answer]);
        assert_eq!(of(PULL_REQUEST, "comment"), [Action::Answer]);
        assert_eq!(of(PULL_REQUEST, "close"), [Action::Outside]);
        assert_eq!(of(FLAG, "set_share"), [Action::Flag]);
        assert_eq!(of("orchard/jira-ticket", "comment"), [Action::Outside]);
        assert_eq!(of("mine/other", "something new"), [Action::Outside]);
        // Nobody can say what a merge is at an artifact type that Orchard does not know.
        let both = [Action::Merge, Action::Outside];
        assert_eq!(of("mine/other-host", "merge"), both);
        assert_eq!(of("mine/other-host", "squash_and_merge"), both);
    }

    #[test]
    fn what_stands_in_for_a_merge_is_one_too() {
        let none = Values::new();
        let state = |is: &str| Condition {
            of: Of::Field("state".into()),
            test: Test::Is(Value::Text(is.into())),
        };
        let passed = |part: &str| Condition {
            of: Of::Part(part.into()),
            test: Test::Is(Value::Text("passed".into())),
        };
        let later = |part: Option<&str>, happened, instead| Later {
            part: part.map(Into::into),
            also: vec![],
            happened,
            instead,
            failed: vec![],
            minutes: 60,
            flaky: vec![],
            real: vec![],
        };
        let is = |name, runs, later: Later| {
            let later = Some(&later);
            let does = does(PULL_REQUEST, name, runs, &none);
            Does { later, ..does }.all()
        };
        let by = |happened| later(None, happened, vec![]);
        let closes = by(vec![state("closed")]);
        assert_eq!(is("close", "close", closes), [Action::Outside]);
        let stays = by(vec![state("open")]);
        assert_eq!(is("run_ci", "comment", stays), [Action::Answer]);
        let tests = later(Some("acme/tests"), vec![], vec![]);
        assert_eq!(is("run_ci", "comment", tests), [Action::Answer]);

        let both = [Action::Merge, Action::Answer];
        assert_eq!(is("merge", "comment", by(vec![])), both);
        assert_eq!(is("land", "comment", by(vec![state("merged")])), both);
        assert_eq!(is("land", "comment", by(vec![state("closed")])), both);
        assert_eq!(is("land", "comment", by(vec![passed("acme/Merge")])), both);
        let by_part = later(Some("acme/merge"), vec![], vec![]);
        assert_eq!(is("land", "comment", by_part), both);
        for field in ["auto_merge", "in_queue"] {
            let then = Condition {
                of: Of::Field(field.into()),
                test: Test::Is(Value::YesNo(true)),
            };
            assert_eq!(is("land", "comment", by(vec![then])), both, "{field}");
        }
        let instead = later(Some("acme/land"), vec![], vec![state("merged")]);
        assert_eq!(is("land", "comment", instead), both);
    }

    #[test]
    fn words_that_tell_a_bot_to_merge_are_a_merge() {
        let none = Values::new();
        let says = |text: &str| Values::from([("text".to_owned(), Value::Text(text.into()))]);
        let is = |fixed: &str, rest: &str| {
            let (fixed, rest) = (says(fixed), says(rest));
            let does = does(PULL_REQUEST, "ship", "comment", &none);
            let said = [&fixed, &rest];
            Does { said, ..does }.all()
        };
        for told in [
            "/merge",
            "Thank you.\n  @acme-bot Merge this",
            "Good, /automerge now",
            "bors r+",
            "@acme ship it",
            "/land",
            "/queue",
            "@acme-bot\nship it",
            "/integrate",
            "/approve",
            "/squash",
            "/fast-forward",
            "@bors r=kim",
            "+shipit",
            "r+",
            "bors r+, thanks",
            "@bors (r+).",
            "Please (@acme-bot, ship it)",
            "`/merge`",
            "bors: merge",
            "@_acme ship it",
            "@.bot land",
            "**/land**",
            "<@U123> ship it",
            "bors: r+",
            "\u{200b}/land",
            "@bors r+rollup",
            "/merge https://acme.example/shop/pull/12",
            "[See this](https://acme.example/shop) /merge",
            "https://acme.example/shop\n/land",
            "Thanks.@acme-bot merge",
            "@acme-bot:// merge",
            "@https://acme.example/ merge",
            "https://acme.example/shop,@acme-bot merge",
            "https://acme.example/shop,/merge",
            "x://@acme-bot/ merge",
            "C++ @acme-bot merge",
            "Built with C++@acme-bot merge",
            "++shipit",
            "bors://acme.example merge",
        ] {
            for all in [is(told, ""), is("", told)] {
                assert_eq!(all, [Action::Merge, Action::Answer]);
            }
        }
        let told = says("/merge");
        let own = Does {
            said: [&none, &told],
            ..does("mine/merge-request", "land", "say", &none)
        };
        assert_eq!(own.all(), [Action::Merge, Action::Outside]);
        for talk in [
            "I would merge this once the tests pass.",
            "@kim Can you look at the queues again?",
            "Done.\nThe relationship is in https://acme.example/docs.",
            "I will land this later, see https://acme.example/docs.",
            "I will land this later, see https://acme.example/@kim/docs.",
            "See https://acme.example/kim/shop/-/merge_requests/12.",
            "See [this](https://acme.example/shop/-/issues/12), I will land it later.",
            "See https://acme.example/list?r=12 for the numbers.",
            "The R+D team looked at it.",
            "See ./land.sh and ../ship.",
            "Mail kim@acme.example before we ship.",
            "The part in C++, which is fast, stays.",
            "Is this in C++? Then I would merge it later.",
        ] {
            assert_eq!(is("", talk), [Action::Answer]);
        }
    }

    #[test]
    fn any_kind_with_a_share_is_a_flag_and_turning_it_off_is_never_kept() {
        let state = |is: &str| Values::from([("state".to_owned(), Value::Text(is.into()))]);
        let (none, on, off) = (Values::new(), state("on"), state("off"));
        let share = ByShare {
            field: "percent".into(),
            set: "set".into(),
            input: "percent".into(),
            off_if: vec![],
            off: "switch".into(),
            off_input: off.clone(),
        };
        let mut more = off.clone();
        more.insert("percent".into(), Value::Number(50.0));
        for kind in ["mine/flags", FLAG] {
            let is = |runs, said| {
                let share = Some(&share);
                let does = does(kind, runs, runs, &none);
                Does {
                    share,
                    said,
                    ..does
                }
                .all()
            };
            assert_eq!(is("set", [&none, &none]), [Action::Flag]);
            assert_eq!(is("set", [&none, &off]), [Action::Flag]);
            assert_eq!(is("switch", [&none, &on]), [Action::Flag]);
            // Nobody knows yet what it says.
            assert_eq!(is("switch", [&none, &none]), [Action::Flag]);
            assert_eq!(is("switch", [&none, &more]), [Action::Flag]);
            assert_eq!(is("switch", [&none, &off]), []);
            assert_eq!(is("switch", [&off, &none]), []);
        }
        let told = state("/merge");
        let share = ByShare {
            off_input: told.clone(),
            ..share
        };
        let merges = Does {
            share: Some(&share),
            said: [&none, &told],
            ..does("mine/flags", "switch", "switch", &none)
        };
        assert_eq!(merges.all(), [Action::Merge]);
    }

    #[test]
    fn it_says_where_that_was_chosen() {
        let says = |level| says(Action::Merge, level, "Ridgeline");
        let begins = "Merging a pull request always needs a person in ";
        assert_eq!(says(Level::Space), format!("{begins}this space."));
        assert_eq!(says(Level::Project), format!("{begins}“Ridgeline”."));
        let of_initiative = format!("{begins}the initiative “Ridgeline”.");
        assert_eq!(says(Level::Initiative), of_initiative);
    }

    #[test]
    fn task_action_limits() {
        for action in Action::TASK {
            let ask = [format!("{}:Build", action.name())];
            let decide = |workflow: &[String], task: &[String], changed, above| {
                restriction(action, Some("Build"), workflow, task, changed, above)
            };
            if action == Action::Ready {
                assert_eq!(decide(&[], &[], false, None), Some(Level::Workflow));
                continue;
            }
            assert_eq!(decide(&[], &[], false, None), None);
            assert_eq!(decide(&ask, &ask, false, None), Some(Level::Workflow));
            assert_eq!(decide(&[], &ask, false, None), Some(Level::Task));
            assert_eq!(decide(&[], &[], true, None), Some(Level::Changed));
            for level in [Level::Space, Level::Project, Level::Initiative] {
                assert_eq!(decide(&ask, &ask, true, Some(level)), Some(level));
            }
            for other in Action::TASK {
                if other != action && other != Action::Ready {
                    assert_eq!(restriction(other, None, &ask, &[], false, None), None);
                }
            }
        }
        assert_eq!(
            restriction(
                Action::Start,
                Some("Review"),
                &[],
                &["start:Build".into()],
                false,
                None
            ),
            None
        );
        assert!(check_actions("Build", &["publish".into()]).is_err());
        assert!(check_actions("Build", &["merge".into(), "merge".into()]).is_err());
    }
}
