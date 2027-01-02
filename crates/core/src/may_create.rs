//! What the owner says yes to when somebody else may open a pull request without a tap, and what speaks
//! against doing it. Nothing of it is a condition that anybody can choose. See decision 014.

use crate::artifact::Who;

/// Everything that the sentence names. If one of these is different later, the owner decides again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bound {
    pub host: String,
    pub repository: String,
    pub base: String,
    pub public: bool,
    /// Everybody in the company that owns the repository can read it, and nobody else.
    pub internal: bool,
    pub author: String,
    /// The account that opens it, as `github.com/583231`. A name can go to somebody else, and this cannot.
    /// Empty if the place does not say it.
    pub account: String,
    /// What people call it.
    pub signed_in: String,
    pub by_itself: Vec<Then>,
}

/// The name alone can stay the same while the action changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Then {
    pub action: String,
    pub shown: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Right {
    pub who: Who,
    pub draft: bool,
    /// Title and text can be those of an agent, which the owner did not read.
    pub words: bool,
    pub bound: Bound,
}

/// Whose words something begins with that is opened there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Whose {
    #[default]
    Orchard,
    /// The owner chose them at the artifact type.
    Owner,
    /// And nobody can say something else.
    OnlyOwner,
}

/// How one begins there. The right does not need to keep it, because it is part of how the artifact type opens one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Begins {
    pub title: Whose,
    pub text: Whose,
    /// The owner chose whether it is a draft, for everybody.
    pub draft_is_fixed: bool,
}

/// How the owner's yes to the result stands, and what would leave.
#[derive(Clone, Copy, Debug)]
pub struct Work<'a> {
    pub lead_accepted: bool,
    /// A step of it. The owner accepted the last one in any case.
    pub checks_accepted: bool,
    pub any_check: bool,
    pub all_passed: bool,
    /// Files that GitHub can run, also those that are gone now.
    pub programs: &'a [String],
    pub programs_unsure: bool,
    /// Its own branch was taken, so it would get another name.
    pub other_branch: bool,
    pub title_problem: Option<&'a str>,
    pub now: &'a Bound,
}

impl Right {
    /// Nothing happens by itself at a draft, and the owner's yes after it names what does. So this right is
    /// about none of it.
    #[must_use]
    pub fn without_what_waits(mut self) -> Self {
        if self.draft {
            self.bound.by_itself.clear();
        }
        self
    }

    /// Why this waits for the owner although they gave the right, in a sentence.
    pub fn speaks_against(&self, work: Work<'_>) -> Option<String> {
        let (said, now) = (&self.bound, work.now);
        let place = |one: &Bound| (one.host.clone(), one.repository.clone(), one.base.clone());
        let new: Vec<_> = (now.by_itself.iter())
            .filter(|_| !self.draft)
            .filter(|now| {
                !said
                    .by_itself
                    .iter()
                    .any(|was| was.action == now.action && was.shown == now.shown)
            })
            .map(|one| format!("“{}”", one.title))
            .collect();
        Some(if work.lead_accepted {
            "The Lead accepted a result of it, and not you.".into()
        } else if work.checks_accepted {
            "Its checks accepted a step of it, and not you.".into()
        } else if !work.any_check {
            "No check ran on it.".into()
        } else if !work.all_passed {
            "Not every check had passed when you accepted it.".into()
        } else if !work.programs.is_empty() {
            format!(
                "It changes files that GitHub can run: {}.",
                work.programs.join(", ")
            )
        } else if work.programs_unsure {
            "It changes files that GitHub can run.".into()
        } else if place(said) != place(now) {
            format!(
                "You allowed this for {} at {}/{}, and it would go to {} at {}/{}.",
                said.base, said.host, said.repository, now.base, now.host, now.repository
            )
        } else if reads(now) > reads(said) {
            format!(
                "More people can read {} now than when you allowed this.",
                now.repository
            )
        } else if said.author != now.author {
            format!(
                "Its author would be {}, and you allowed {}.",
                now.author, said.author
            )
        } else if now.account.is_empty() {
            format!(
                "{} does not say which account would open it, and you allowed {}.",
                now.host, said.signed_in
            )
        } else if said.account != now.account {
            format!(
                "The account {} would open it, and you allowed {}.",
                now.signed_in, said.signed_in
            )
        } else if !new.is_empty() {
            format!(
                "Since you allowed this, {} can happen by itself there too.",
                new.join(" and ")
            )
        } else if work.other_branch {
            "There is a branch or a pull request already that is not from here.".into()
        } else {
            work.title_problem?.into()
        })
    }

    /// For the page, for the record of each one that it opens, and for the owner to say yes to.
    pub fn says(&self, begins: &Begins) -> String {
        let one = &self.bound;
        let who = match self.who {
            Who::Owner => return "Each pull request waits for your tap.".into(),
            Who::Lead => "If the Lead asks for it, Orchard opens a pull request",
            Who::Worker => "If the worker of a task asks for it, Orchard opens its pull request",
            Who::ByItself => "Orchard opens a pull request by itself",
        };
        let readers = readers(one);
        let draft = match self.draft {
            true => "It is a draft",
            false if self.words && !begins.draft_is_fixed => {
                "It is no draft, unless the agent wants one"
            }
            false => "It is no draft",
        };
        let words = self.whose_words(begins);
        let then = match &*one.by_itself {
            [] => String::new(),
            all => format!(
                " Once it is open, {} can happen by {}, as you chose it.",
                all.iter()
                    .map(|one| format!("“{}”", one.title))
                    .collect::<Vec<_>>()
                    .join(" and "),
                if all.len() > 1 {
                    "themselves"
                } else {
                    "itself"
                },
            ),
        };
        format!(
            "{who} without asking you, once you accepted the work of the task yourself and all checks \
             passed. A phase that you left out does not stop it. It goes to {}/{} for {}. {readers}. The \
             author is {}, and the account {} at {} opens it. {draft}. {words}.{then} Everything else \
             waits for you.",
            one.host, one.repository, one.base, one.author, one.signed_in, one.host
        )
    }

    /// The same for a draft of work that nobody accepted yet, which the owner allows with the approval of a
    /// design. `each` if that is about more than one task.
    pub fn says_drafts(&self, begins: &Begins, each: bool) -> String {
        let one = &self.bound;
        let of = match each {
            true => "each task that you approve here",
            false => "this task",
        };
        format!(
            "As soon as the work of {of} is handed in, Orchard opens it as a draft pull request, before \
             anybody accepted it. It goes to {}/{} for {}. {}. The author is {}, and the account {} at {} \
             opens it. {}. GitHub runs its checks there and can start programs with the repository’s \
             secrets. Later work of the same task goes onto it. Everything else waits for you.",
            one.host,
            one.repository,
            one.base,
            readers(one),
            one.author,
            one.signed_in,
            one.host,
            self.whose_words(begins),
        )
    }

    fn whose_words(&self, begins: &Begins) -> String {
        // In the order of who comes first: an agent, the owner, and Orchard.
        let mut all = [vec![], vec![], vec![]];
        for (name, whose) in [("title", begins.title), ("text", begins.text)] {
            let at = match whose {
                Whose::Owner | Whose::Orchard if self.words => 0,
                Whose::Owner | Whose::OnlyOwner => 1,
                Whose::Orchard => 2,
            };
            all[at].push(name);
        }
        let ends = [
            "words of the agent that you did not read",
            "your own words, as you chose them for it",
            "Orchard’s own: the task, its phases and the checks",
        ];
        let said = all.iter().zip(ends).enumerate();
        let said = said.filter(|(_, (names, _))| !names.is_empty());
        let said = said.map(|(at, (names, end))| {
            let is = match (at, names.len()) {
                (0, _) => "can be",
                (_, 1) => "is",
                _ => "are",
            };
            format!("Its {} {is} {end}", names.join(" and "))
        });
        said.collect::<Vec<_>>().join(". ")
    }
}

fn readers(one: &Bound) -> &'static str {
    match reads(one) {
        0 => "It is private",
        1 => "Everybody in the company that owns it can read it",
        _ => "Everybody can read it",
    }
}

fn reads(one: &Bound) -> u8 {
    match (one.public, one.internal) {
        (true, _) => 2,
        (false, true) => 1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(title: &str) -> Then {
        Then {
            action: title.to_lowercase(),
            shown: "before".into(),
            title: title.into(),
        }
    }

    fn bound() -> Bound {
        Bound {
            host: "github.com".into(),
            repository: "tide/timer".into(),
            base: "main".into(),
            public: false,
            internal: false,
            author: "Kim <kim@example.com>".into(),
            account: "github.com/12".into(),
            signed_in: "kim".into(),
            by_itself: vec![action("Merge")],
        }
    }

    fn right(who: Who) -> Right {
        Right {
            who,
            draft: true,
            words: false,
            bound: bound(),
        }
    }

    #[test]
    fn everything_that_the_owner_did_not_say_yes_to_waits_for_them() {
        let now = bound();
        let fine = Work {
            lead_accepted: false,
            checks_accepted: false,
            any_check: true,
            all_passed: true,
            programs: &[],
            programs_unsure: false,
            other_branch: false,
            title_problem: None,
            now: &now,
        };
        let mut right = right(Who::ByItself);
        // What acts there comes with the owner's yes after the draft.
        let mut more = bound();
        more.by_itself.push(action("Close"));
        assert_eq!(right.speaks_against(Work { now: &more, ..fine }), None);
        right.draft = false;
        assert_eq!(right.speaks_against(fine), None);
        let none = Bound {
            by_itself: vec![],
            ..bound()
        };
        assert_eq!(right.speaks_against(Work { now: &none, ..fine }), None);

        let with = |change: fn(&mut Bound)| {
            let mut now = bound();
            change(&mut now);
            now
        };
        let places = [
            (
                with(|one| one.host = "git.acme.test".into()),
                "you allowed this for main",
            ),
            (
                with(|one| one.repository = "tide/clock".into()),
                "tide/clock",
            ),
            (with(|one| one.base = "next".into()), "go to next"),
            (with(|one| one.public = true), "more people"),
            (with(|one| one.internal = true), "more people"),
            (
                with(|one| one.author = "Lee <lee@example.com>".into()),
                "author would be lee",
            ),
            (
                with(|one| one.account = "github.com/34".into()),
                "you allowed kim",
            ),
            (
                with(|one| one.account = String::new()),
                "does not say which account",
            ),
            (
                with(|one| one.by_itself[0].shown = "changed".into()),
                "“merge” can happen",
            ),
            (
                with(|one| one.by_itself.push(action("Close"))),
                "“close” can happen",
            ),
        ];
        let programs = [".github/workflows/ci.yml".to_owned()];
        let work = [
            (
                Work {
                    lead_accepted: true,
                    ..fine
                },
                "the lead accepted",
            ),
            (
                Work {
                    checks_accepted: true,
                    ..fine
                },
                "its checks accepted",
            ),
            (
                Work {
                    any_check: false,
                    ..fine
                },
                "no check ran",
            ),
            (
                Work {
                    all_passed: false,
                    ..fine
                },
                "not every check",
            ),
            (
                Work {
                    programs: &programs,
                    ..fine
                },
                "ci.yml",
            ),
            (
                Work {
                    programs_unsure: true,
                    ..fine
                },
                "github can run",
            ),
            (
                Work {
                    other_branch: true,
                    ..fine
                },
                "not from here",
            ),
            (
                Work {
                    title_problem: Some("It says “fixes #1”."),
                    ..fine
                },
                "fixes #1",
            ),
        ];
        let places = places.iter().map(|(now, why)| (Work { now, ..fine }, *why));
        for (work, why) in work.into_iter().chain(places) {
            let said = right.speaks_against(work).expect(why).to_lowercase();
            assert!(said.contains(why), "{why}: {said}");
        }
    }

    /// Whoever could read it before may still, so nobody has to agree again.
    #[test]
    fn fewer_readers_are_no_reason_to_ask() {
        let mut said = right(Who::Lead);
        said.bound.public = true;
        let now = bound();
        let work = Work {
            lead_accepted: false,
            checks_accepted: false,
            any_check: true,
            all_passed: true,
            programs: &[],
            programs_unsure: false,
            other_branch: false,
            title_problem: None,
            now: &now,
        };
        assert_eq!(said.speaks_against(work), None);
    }

    /// Whoever gets a new name is the same account.
    #[test]
    fn a_new_name_of_the_account_is_no_reason_to_ask() {
        let mut now = bound();
        now.signed_in = "kim-at-tide".into();
        let work = Work {
            lead_accepted: false,
            checks_accepted: false,
            any_check: true,
            all_passed: true,
            programs: &[],
            programs_unsure: false,
            other_branch: false,
            title_problem: None,
            now: &now,
        };
        assert_eq!(right(Who::Lead).speaks_against(work), None);
    }

    #[test]
    fn the_sentence_names_everything_that_it_is_bound_to() {
        let mut one = right(Who::Worker);
        one.draft = false;
        let orchard = Begins::default();
        for part in [
            "If the worker of a task asks",
            "github.com/tide/timer for main",
            "It is private",
            "Kim <kim@example.com>",
            "the account kim at github.com opens it",
            "A phase that you left out does not stop it",
            "It is no draft",
            "Orchard’s own",
            "“Merge” can happen by itself",
        ] {
            let says = one.says(&orchard);
            assert!(says.contains(part), "{part}: {says}");
        }
        let draft = Right {
            draft: true,
            ..one.clone()
        }
        .without_what_waits();
        let says = draft.says(&orchard);
        assert!(
            says.contains("It is a draft") && !says.contains("“Merge”"),
            "{says}"
        );
        one.bound.public = true;
        assert!(one.says(&orchard).contains("Everybody can read it"));
        one.who = Who::Owner;
        assert_eq!(one.says(&orchard), "Each pull request waits for your tap.");
    }

    #[test]
    fn the_sentence_says_whose_words_they_are() {
        use Whose::{OnlyOwner, Orchard, Owner};
        let begins = |title, text| Begins {
            title,
            text,
            draft_is_fixed: false,
        };
        let yours = "your own words, as you chose them for it";
        let ours = "Orchard’s own: the task, its phases and the checks";
        let agent = "words of the agent that you did not read";
        let mut one = right(Who::Worker);
        for (words, begins, says) in [
            (
                false,
                begins(Orchard, Orchard),
                format!("Its title and text are {ours}."),
            ),
            (
                false,
                begins(Owner, OnlyOwner),
                format!("Its title and text are {yours}."),
            ),
            (
                false,
                begins(Orchard, Owner),
                format!("Its text is {yours}. Its title is {ours}."),
            ),
            (
                true,
                begins(Owner, Orchard),
                format!("Its title and text can be {agent}."),
            ),
            (
                true,
                begins(OnlyOwner, Owner),
                format!("Its text can be {agent}. Its title is {yours}."),
            ),
        ] {
            one.words = words;
            assert!(
                one.says(&begins).contains(&says),
                "{says}: {}",
                one.says(&begins)
            );
        }
        one.draft = false;
        let mut begins = Begins::default();
        assert!(one.says(&begins).contains("no draft, unless the agent"));
        begins.draft_is_fixed = true;
        assert!(one.says(&begins).contains("It is no draft. "));
    }

    /// Nobody accepted the work yet, so the sentence says that and names no choice that acts by itself.
    #[test]
    fn the_sentence_beside_a_design_says_where_the_draft_goes_and_who_reads_it() {
        let begins = Begins::default();
        let mut right = right(Who::ByItself);
        right.bound.by_itself.clear();
        let one = right.says_drafts(&begins, false);
        for part in [
            "the work of this task is handed in",
            "as a draft pull request, before anybody accepted it",
            "github.com/tide/timer for main",
            "It is private.",
            "Kim <kim@example.com>",
            "the account kim at github.com opens it",
            "can start programs with the repository’s secrets",
            "Later work of the same task goes onto it",
            "Everything else waits for you.",
        ] {
            assert!(one.contains(part), "{part}: {one}");
        }
        assert!(!one.contains("by itself"), "{one}");
        right.bound.public = true;
        let list = right.says_drafts(&begins, true);
        assert!(list.contains("each task that you approve here"), "{list}");
        assert!(list.contains("Everybody can read it."), "{list}");
    }
}
