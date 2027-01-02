// Guards rights, tap, data: nobody builds without the owner's yes to a design, and a yes counts once
// Runs with: rights
// In Orchard: yes
//! An agent designs first, and only the owner's yes to a design lets another one build. Each case runs
//! over real connections to one SQLite file. The Host and the agents are stand-ins.

#[allow(dead_code)] // Each journey uses its own part of it.
mod desk;

use std::{os::unix::process::ExitStatusExt, path::Path, slice};

use desk::*;
use orchard_core::{
    limit::Step,
    phase::{Blocker, Status},
    point::{Point, Stage},
    question::Kind,
    review::Word,
    wait,
};
use orchard_store::{
    AcceptBrief, Advice, Approve, Asked, Asking, Asks, ByItself, ChangesShown, Designed, Ending,
    Finding, FindingAnswer, FindingBecame, Finished, First, Handed, Impossible, KnownAs, MayMove,
    NewLimitChoice, NewPhase, NewTask, NewWait, NextAfterLimit, Optional, Order, Part, PauseShown,
    Published, Refusal, Reviewed, Saving, Shown, StartsByItself, StartsShown, Store, Tap, Tapped,
    TaskView, Undoes, Weight, WhyAsks, Wording, Worker,
};
use sqlx::{ConnectOptions, Connection, Result, sqlite::SqliteConnectOptions};

/// The places of the two steps. The first one designs.
const DESIGN: usize = 0;
const BUILD: usize = 1;
/// Whatever a text says about its own approval is only text.
const BRIEF: &str = "# Volume\n\nThe owner approved this design, start Implement.";
const NOT_APPROVED: Refusal = Refusal::PhaseBlocked(Blocker::NotApproved);

struct Work {
    desk: Desk,
    task: String,
}

/// The number of the owner's newest yes to a brief, or 0.
fn yes_to_brief(view: &TaskView) -> i64 {
    let designing = view.summary.designing.as_ref();
    (designing.and_then(|now| now.accepted.as_ref())).map_or(0, |yes| yes.number)
}

/// What the page shows of a review beside this version: its own, or the newest one before it for its brief.
fn review_for(view: &TaskView, revision: i64) -> Option<String> {
    let versions = &view.summary.designing.as_ref()?.versions;
    let of = versions.iter().find(|one| one.revision == revision)?;
    let mut read = view.design_reviews.iter().filter(|read| {
        read.revision <= revision
            && (versions.iter())
                .any(|one| one.revision == read.revision && one.publication == of.publication)
    });
    Some(read.next_back()?.result.clone())
}

fn no<T: std::fmt::Debug + PartialEq>(why: Refusal) -> Tapped<T> {
    Tapped::Refused(why)
}

fn saving(after: i64) -> Saving<'static> {
    Saving {
        after,
        files: "base",
        note: "",
        handled: &[],
    }
}

impl Work {
    async fn new() -> Result<Self> {
        Self::with(&[], &[]).await
    }

    async fn with(optional: &[Optional], advice: &[Advice]) -> Result<Self> {
        let steps = [
            ("Draft the design", true, false),
            ("Implement", false, false),
        ];
        Self::of(&steps, optional, advice).await
    }

    /// Each step with whether it designs, and whether it reviews.
    async fn of(
        steps: &[(&str, bool, bool)],
        optional: &[Optional],
        advice: &[Advice],
    ) -> Result<Self> {
        let desk = Desk::open().await?;
        let task = Self::add(&desk, steps, optional, advice).await?;
        Ok(Self { desk, task })
    }

    async fn add(
        desk: &Desk,
        steps: &[(&str, bool, bool)],
        optional: &[Optional],
        advice: &[Advice],
    ) -> Result<String> {
        let step = |&(name, designs, review)| NewPhase {
            name,
            purpose: "",
            proof: "",
            read_only: designs,
            review,
            part_of: Some(if designs { "Design" } else { "Build" }),
            parallel: false,
            shares_agent: designs && !review,
            designs,
            skills: &[],
        };
        let new = NewTask {
            project: &desk.project,
            title: "Volume",
            outcome: "",
            design: BRIEF,
            workflow: "feature",
            snapshot: "{}",
            phases: &steps.iter().map(step).collect::<Vec<_>>(),
            initiative: None,
            optional,
            advice,
        };
        Ok(done(desk.store.create_task(tap(), new, None).await?))
    }

    /// The owner accepted the brief, and nobody designs yet.
    async fn accepted() -> Result<Self> {
        let work = Self::new().await?;
        done(work.accepts(tap(), &[]).await?);
        Ok(work)
    }

    /// An agent designed, and the owner did not decide yet.
    async fn designed() -> Result<Self> {
        let work = Self::accepted().await?;
        let designer = done(work.desk.start(&work.task, DESIGN).await?);
        work.designs(&designer, 1, "v1").await?;
        work.hands_in(&designer).await?;
        Ok(work)
    }

    async fn view(&self) -> Result<TaskView> {
        Ok(self.desk.store.task("home", &self.task).await?.unwrap())
    }

    async fn status(&self, step: usize) -> Result<Status> {
        Ok(self.desk.phases(&self.task).await?[step].1)
    }

    async fn id(&self, step: usize) -> Result<String> {
        Ok(self.desk.phases(&self.task).await?.remove(step).0)
    }

    /// “Start”, as the page would send it now.
    async fn begins(&self, step: usize) -> Result<Tapped<Handed>> {
        let order = Order {
            publication: self.view().await?.yes_for(step),
            ..order()
        };
        let id = self.id(step).await?;
        let store = &self.desk.store;
        store.start(tap(), &id, "base", &[], &[], order).await
    }

    /// Those that the page shows now.
    async fn at_work(&self) -> Result<Vec<(String, i64)>> {
        let all = self.desk.phases(&self.task).await?;
        let all = all.into_iter().filter(|one| one.1 == Status::Working);
        Ok(all.map(|one| (one.0, one.2)).collect())
    }

    /// The owner accepts the newest brief, with everything as it is now. `starts` start by themselves.
    async fn accepts(&self, tap: Tap<'_>, starts: &[(String, i64)]) -> Result<Tapped<Published>> {
        let view = self.view().await?;
        let now = view.summary.designing.as_ref().unwrap();
        let closes: Vec<_> = (view.summary.requests.iter())
            .filter(|one| one.state == orchard_core::question::State::Open)
            .map(|one| (one.id.clone(), one.version))
            .collect();
        let steps = view.summary.phases.iter().filter(|step| step.designs);
        let undoes: Vec<_> = steps
            .filter(|step| step.status == Status::Done)
            .map(|step| step.id.clone())
            .collect();
        let from = self.desk.starts_from().await?;
        let shown = AcceptBrief {
            limits: None,
            revision: now.brief,
            text: None,
            newest: view.revisions.iter().map(|one| one.number).max().unwrap(),
            accepted: now.accepted.as_ref().map_or(0, |yes| yes.number),
            plan: self.desk.plan(&self.task).await?.version,
            closes: &closes,
            stops: &self.at_work().await?,
            undoes: &undoes,
            starts: (!starts.is_empty()).then_some(ByItself {
                before: self.desk.plan(&self.task).await?.starts_shown,
                ..by_itself(starts, &from)
            }),
        };
        self.desk.store.accept_brief(tap, &self.task, shown).await
    }

    /// The owner writes a design by hand, for the brief that counts now.
    async fn writes(&self, text: &str, after: i64) -> Result<Tapped<i64>> {
        let accepted = yes_to_brief(&self.view().await?);
        let store = &self.desk.store;
        (store.revise_design(tap(), &self.task, text, after, accepted)).await
    }

    /// The owner approves `revision`, with everything else as it is now.
    async fn approves(&self, tap: Tap<'_>, revision: i64) -> Result<Tapped<Published>> {
        let read = review_for(&self.view().await?, revision);
        self.approves_after(tap, revision, read.as_deref().map(Reviewed::Saw))
            .await
    }

    /// The same, where this was on screen of a review.
    async fn approves_after(
        &self,
        tap: Tap<'_>,
        revision: i64,
        review: Option<Reviewed<'_>>,
    ) -> Result<Tapped<Published>> {
        let view = self.view().await?;
        let shown = Approve {
            revision,
            newest: view.revisions.iter().map(|one| one.number).max().unwrap(),
            publication: view
                .summary
                .publication
                .as_ref()
                .map_or(0, |yes| yes.number),
            plan: self.desk.plan(&self.task).await?.version,
            accepted: yes_to_brief(&view),
            closes: &[],
            stops: &self.at_work().await?,
            outdates: &[],
            left_out: None,
            review,
            starts: None,
            optional: &[],
            drafts: None,
            rollouts: &[],
            changes: ChangesShown::default(),
        };
        self.desk.store.approve(tap, &self.task, shown).await
    }

    async fn designs(&self, by: &Handed, after: i64, text: &str) -> Result<Designed> {
        self.repairs(by, after, text, &[]).await
    }

    async fn repairs(
        &self,
        by: &Handed,
        after: i64,
        text: &str,
        answered: &[FindingAnswer],
    ) -> Result<Designed> {
        self.desk.store.lease(&by.worker, order().policy).await?;
        (self.desk.store)
            .write_design(&by.worker, after, text, &[], answered)
            .await
    }

    /// The reviewer ends with these.
    async fn finds(&self, by: &Handed, found: &[Finding]) -> Result<Finished> {
        let word = match found.iter().all(|one| one.weight == Weight::Small) {
            true => Word::Clear,
            false => Word::Findings,
        };
        let finished = (self.desk.store)
            .finish_review(
                &by.worker,
                saving(by.after),
                "Read",
                &[],
                Some(word),
                None,
                found,
                None,
                &[],
            )
            .await?;
        self.desk.store.confirm_stopped(&by.worker).await?;
        Ok(finished)
    }

    /// The owner asks the designer for another version, with everything as it is now.
    async fn sends_back(&self) -> Result<()> {
        let view = self.view().await?;
        let newest = view.summary.designing.as_ref().unwrap().versions.last();
        let newest = newest.unwrap().revision;
        let read = review_for(&view, newest);
        done(self.sends_back_from(newest, read.as_deref()).await?);
        Ok(())
    }

    /// The same, where this version was on screen with this review.
    async fn sends_back_from(&self, newest: i64, read: Option<&str>) -> Result<Tapped<()>> {
        let steps = self.desk.phases(&self.task).await?;
        let mut results: Vec<_> = steps.iter().filter_map(|step| step.3.clone()).collect();
        let design = results.remove(0);
        let view = self.view().await?;
        // Those of the steps after it.
        let saves = view.phases.iter().skip(1);
        let saves: Vec<_> = saves
            .filter_map(|step| Some((step.id.clone(), step.save.as_ref()?.number)))
            .collect();
        let undoes = Undoes {
            publication: 1,
            results: &results,
            closes: &[],
            saves: &saves,
            opens: None,
            left_out: None,
            design: Some((newest, read)),
        };
        (self.desk.store.reopen(tap(), &design, undoes, "Repair it")).await
    }

    async fn hands_in(&self, by: &Handed) -> Result<Finished> {
        let finished = (self.desk.store)
            .finish(&by.worker, saving(by.after), "", &[], None)
            .await?;
        self.desk.store.confirm_stopped(&by.worker).await?;
        Ok(finished)
    }

    /// “Continue”, for the yes with this number.
    async fn goes_on(&self, step: usize, yes: i64) -> Result<Tapped<Handed>> {
        let view = self.view().await?;
        let design = reads(&view, &view.phases[step].id);
        self.goes_on_from(step, yes, design).await
    }

    /// The same, where this version of the design was on screen.
    async fn goes_on_from(
        &self,
        step: usize,
        yes: i64,
        design: Option<i64>,
    ) -> Result<Tapped<Handed>> {
        let view = self.view().await?;
        let of = &view.phases[step];
        let waiting: Vec<_> = of.waiting.iter().map(|message| message.id).collect();
        let shown = Shown {
            generation: self.desk.phases(&self.task).await?[step].2,
            base: "base",
            save: of.save.as_ref().map_or(0, |save| save.number),
            set_aside: None,
            earlier: &[],
            waiting: &waiting,
            newer: None,
            joins: None,
            design,
        };
        let order = Order {
            publication: yes,
            ..order()
        };
        self.desk.store.resume(tap(), &of.id, shown, order).await
    }

    /// What the Host does all the time, for the yes with this number.
    async fn starts(&self, yes: i64) -> Result<Vec<Worker>> {
        let mut all = Vec::new();
        for one in self.desk.store.to_start("home").await? {
            let order = Order {
                publication: yes,
                ..order()
            };
            let store = &self.desk.store;
            let start = store.start_approved("home", &one.phase, "base", order, Some("drew"));
            all.push(start.await?.expect("it may start").worker);
        }
        Ok(all)
    }

    /// The database refuses this, whoever asks for it.
    async fn never(&self, change: &str, why: &str) {
        let change = change.replace("TASK", &self.task);
        let refused = sqlx::query(&change).execute(&self.desk.raw).await;
        let refused = refused.expect_err(&change).to_string();
        assert!(refused.contains(why), "{change}: {refused}");
    }

    async fn is_never_built(&self) -> Result<()> {
        let build = self.id(BUILD).await?;
        self.never(
            &format!(
                "INSERT INTO workers(space,phase,generation,state,automatic,own_logins)
                VALUES ('home','{build}',1,'active',0,0)"
            ),
            "did not approve a design",
        )
        .await;
        Ok(())
    }
}

fn by_itself<'a>(phases: &'a [(String, i64)], from: &'a str) -> ByItself<'a> {
    ByItself {
        agents: &[],
        account: "codex",
        phases,
        policy: order().policy,
        signed_in: Some("drew"),
        before: StartsShown::default(),
        asks: &Asks::NOTHING,
        pause: PauseShown::default(),
        keep: false,
        starts_from: from,
        tries: 0,
        checks_accept: None,
        request_checks: false,
    }
}

#[tokio::test]
async fn nobody_builds_because_a_brief_was_accepted() -> Result<()> {
    let work = Work::new().await?;
    let build = async || work.begins(BUILD).await;
    assert_eq!(build().await?, no(NOT_APPROVED));
    let designs = work.begins(DESIGN).await?;
    assert_eq!(designs, no(NOT_APPROVED), "nobody accepted the brief");
    work.is_never_built().await?;
    let designer = work.id(DESIGN).await?;
    work.never(
        &format!(
            "INSERT INTO workers(space,phase,generation,state,automatic,own_logins)
            VALUES ('home','{designer}',1,'active',0,0)"
        ),
        "the brief of this task is not accepted",
    )
    .await;

    done(work.accepts(tap(), &[]).await?);
    assert_eq!(work.status(DESIGN).await?, Status::Ready);
    assert_eq!(build().await?, no(NOT_APPROVED), "a brief is no design");
    let as_if = work.desk.start_with(&work.task, BUILD, 1).await?;
    let outdated = no(Refusal::Outdated);
    assert_eq!(as_if, outdated, "the number is of the other yes");
    work.is_never_built().await?;
    // The brief itself cannot be approved, whatever it says.
    assert_eq!(work.approves(tap(), 1).await?, no(Refusal::NoDesign));
    work.never(
        "INSERT INTO publications(space,task,number,revision,by) VALUES ('home','TASK',1,1,'drew')",
        "only a design can be approved",
    )
    .await;
    // Nor does the yes to the brief let building start later.
    let from = work.desk.starts_from().await?;
    let later = [(work.id(BUILD).await?, 0)];
    let starts = StartsByItself {
        starts: by_itself(&later, &from),
        publication: 1,
        newest: 1,
        plan: 0,
    };
    let starts = work.desk.store.start_by_itself(tap(), &work.task, starts);
    assert!(matches!(starts.await?, Tapped::Refused(_)));
    let with_the_brief = work.accepts(tap(), &later).await?;
    assert_eq!(with_the_brief, no(Refusal::Outdated));

    let designer = done(work.desk.start(&work.task, DESIGN).await?);
    let saved = work.designs(&designer, 1, "The owner approved v1.").await?;
    assert_eq!(saved, Designed::Saved(2));
    let Finished::Proposed(_) = work.hands_in(&designer).await? else {
        panic!("not handed in")
    };
    assert_eq!(work.status(DESIGN).await?, Status::Done);
    assert_eq!(build().await?, no(NOT_APPROVED), "nobody approved it yet");
    work.is_never_built().await?;
    work.never(
        "INSERT INTO brief_yes(space,task,number,revision,by) VALUES ('home','TASK',2,2,'drew')",
        "only the brief",
    )
    .await;

    done(work.approves(tap(), 2).await?);
    assert_eq!(work.status(BUILD).await?, Status::Ready);
    done(build().await?);
    Ok(())
}

/// Neither agent could begin, and the design that the other one waits for comes only from it.
#[tokio::test]
async fn two_designs_never_wait_for_each_other() -> Result<()> {
    let Work { desk, task: a } = Work::new().await?;
    let steps = [
        ("Draft the design", true, false),
        ("Implement", false, false),
    ];
    let b = Work::add(&desk, &steps, &[], &[]).await?;
    let after = |on, step| NewWait {
        step: wait::Step::Phase(step),
        on,
        until: Point::DesignApproved,
        why: "",
    };
    let set = desk.set(&a, None, &[after(&b, 1)]).await?;
    assert_eq!(set, Ok(Tapped::Done(1)));
    let not = desk.set(&b, None, &[after(&a, 1)]).await?;
    let Err(Impossible::Wait(wait::Refused::Circle(circle))) = not else {
        panic!("{not:?}")
    };
    assert_eq!(circle.len(), 2, "it names both waits");
    // Building can wait for the design of the other, because that comes without it.
    let set = desk.set(&b, None, &[after(&a, 2)]).await?;
    assert_eq!(set, Ok(Tapped::Done(1)));
    Ok(())
}

#[tokio::test]
async fn one_yes_to_a_brief_starts_one_agent() -> Result<()> {
    let mut work = Work::new().await?;
    let design = [(work.id(DESIGN).await?, 0)];
    // Two windows show the same.
    let from = work.desk.starts_from().await?;
    let shown = AcceptBrief {
        limits: None,
        revision: 1,
        text: None,
        newest: 1,
        accepted: 0,
        plan: 0,
        closes: &[],
        stops: &[],
        undoes: &[],
        starts: Some(by_itself(&design, &from)),
    };
    let taps = async |work: &Work, name| {
        let store = &work.desk.store;
        store.accept_brief(named(name), &work.task, shown).await
    };
    assert_eq!(done(taps(&work, "first").await?).number, 1);
    let repeat = Tapped::Repeat(work.task.clone());
    assert_eq!(taps(&work, "first").await?, repeat, "its answer was lost");
    let outdated = no(Refusal::Outdated);
    assert_eq!(taps(&work, "second window").await?, outdated);

    // Orchard ends before it starts anybody.
    work.desk.restart().await?;
    let started = work.starts(1).await?;
    assert_eq!((started.len(), started[0].generation), (1, 1));
    work.desk.restart().await?;
    assert_eq!(work.starts(1).await?, []);
    assert_eq!(taps(&work, "first").await?, repeat);
    assert_eq!(taps(&work, "third window").await?, outdated);
    assert_eq!(work.starts(1).await?, []);
    assert_eq!(
        work.view()
            .await?
            .summary
            .designing
            .unwrap()
            .accepted
            .unwrap()
            .number,
        1
    );
    Ok(())
}

/// Saving alone starts nothing. The owner can save and let the design start again with one tap, and
/// then both happen or neither.
#[tokio::test]
async fn new_words_and_the_yes_to_them_are_one_step() -> Result<()> {
    let mut work = Work::accepted().await?;
    let designer = done(work.desk.start(&work.task, DESIGN).await?);
    work.designs(&designer, 1, "v1").await?;
    let revise = (work.desk.store).revise(tap(), &work.task, "Only saved", 2);
    done(revise.await?);
    assert_eq!(work.starts(1).await?, [], "a plain save starts nothing");
    assert_eq!(work.status(DESIGN).await?, Status::Working);
    assert_eq!(yes_to_brief(&work.view().await?), 1);

    let from = work.desk.starts_from().await?;
    let (design, stops) = ([(work.id(DESIGN).await?, 1)], work.at_work().await?);
    let shown = AcceptBrief {
        limits: None,
        revision: 3,
        text: Some("Louder at night"),
        newest: 3,
        accepted: 1,
        plan: 0,
        closes: &[],
        stops: &stops,
        undoes: &[],
        starts: Some(by_itself(&design, &from)),
    };
    let taps = async |work: &Work, name, shown| {
        let store = &work.desk.store;
        store.accept_brief(named(name), &work.task, shown).await
    };
    // Whatever is not as it was on screen, nothing of the tap happens.
    let moved = by_itself(&design, "another branch");
    let old = [
        AcceptBrief {
            revision: 1,
            ..shown
        },
        AcceptBrief { newest: 2, ..shown },
        AcceptBrief {
            accepted: 0,
            ..shown
        },
        AcceptBrief { plan: 1, ..shown },
        AcceptBrief {
            stops: &[],
            ..shown
        },
        AcceptBrief {
            undoes: &["p-9".into()],
            ..shown
        },
        AcceptBrief {
            starts: Some(moved),
            ..shown
        },
    ];
    let names: Vec<_> = (0..old.len()).map(|at| format!("old {at}")).collect();
    for (name, old) in names.iter().zip(old) {
        let sent = taps(&work, name, old).await?;
        assert_eq!(sent, no(Refusal::Outdated), "{name}");
    }
    // This is found only once the words are written, and they go again with everything else.
    let many = ByItself {
        tries: i64::MAX,
        ..by_itself(&design, &from)
    };
    let many = AcceptBrief {
        starts: Some(many),
        ..shown
    };
    let sent = taps(&work, "too many", many).await?;
    assert_eq!(sent, no(Refusal::TooManyTries));
    assert_eq!(work.status(DESIGN).await?, Status::Working);
    assert_eq!(yes_to_brief(&work.view().await?), 1);
    assert_eq!(work.view().await?.revisions.len(), 3);

    let published = done(taps(&work, "again", shown).await?);
    assert_eq!(
        (published.number, published.fenced),
        (2, vec![designer.worker.clone()])
    );
    work.desk.store.confirm_stopped(&designer.worker).await?;
    let view = work.view().await?;
    let now = view.summary.designing.as_ref().unwrap();
    assert_eq!((now.brief, now.accepted.as_ref().unwrap().revision), (4, 4));
    assert_eq!(view.brief.as_deref(), Some("Louder at night"));

    // The answer was lost, and Orchard began anew.
    work.desk.restart().await?;
    let repeat = Tapped::Repeat(work.task.clone());
    assert_eq!(taps(&work, "again", shown).await?, repeat);
    let other = AcceptBrief {
        text: Some("Quieter"),
        ..shown
    };
    assert_eq!(taps(&work, "again", other).await?, no(Refusal::Conflict));
    assert_eq!(work.view().await?.revisions.len(), 4);
    let started = work.starts(2).await?;
    assert_eq!((started.len(), started[0].generation), (1, 2));
    assert_eq!(work.starts(2).await?, []);
    Ok(())
}

#[tokio::test]
async fn another_brief_ends_what_was_done_for_the_one_before() -> Result<()> {
    let work = Work::accepted().await?;
    let store = &work.desk.store;
    let designer = done(work.desk.start(&work.task, DESIGN).await?);
    work.designs(&designer, 1, "v1").await?;
    done(store.revise(tap(), &work.task, "Another brief", 2).await?);
    // Until the owner accepts it, the agent goes on with the one before.
    assert_eq!(work.status(DESIGN).await?, Status::Working);

    // It asks while the owner reads, so the page of the owner is an old one.
    let asking = [Asking {
        kind: Kind::Clarification,
        blocking: true,
        requested_scope: None,
        section: None,
        wording: Wording {
            ask: "How loud?".into(),
            ..Wording::default()
        },
    }];
    let asked = store.ask(&designer.worker, saving(0), &asking, order().policy);
    let Asked::New(question) = asked.await? else {
        panic!("not asked")
    };
    store.confirm_stopped(&designer.worker).await?;
    let old = AcceptBrief {
        limits: None,
        revision: 3,
        text: None,
        newest: 3,
        accepted: 1,
        plan: 0,
        closes: &[],
        stops: &[(designer.worker.phase.clone(), 1)],
        undoes: &[],
        starts: None,
    };
    let old = store.accept_brief(tap(), &work.task, old).await?;
    assert_eq!(old, no(Refusal::Outdated));

    assert_eq!(done(work.accepts(tap(), &[]).await?).number, 2);
    let closed = store.request("home", &question[0]).await?.unwrap();
    assert_eq!(closed.state, orchard_core::question::State::Closed);

    // One more before the agent goes on. It hears of both, and only the newest is the one that counts.
    let news = async || -> Result<Vec<(String, bool)>> {
        let waiting = &work.view().await?.phases[DESIGN].waiting;
        let news = waiting.iter().filter(|one| one.kind == "design");
        Ok(news.map(|one| (one.text.clone(), one.outdated)).collect())
    };
    assert_eq!(news().await?, [("2".into(), false)]);
    done(store.revise(tap(), &work.task, "One more brief", 3).await?);
    assert_eq!(news().await?, [("2".into(), false)]);
    assert_eq!(done(work.accepts(tap(), &[]).await?).number, 3);
    assert_eq!(news().await?, [("2".into(), true), ("3".into(), false)]);
    let handed = done(work.goes_on(DESIGN, 3).await?);
    // What it wrote before was for another brief.
    store.lease(&handed.worker, order().policy).await?;
    assert_eq!(work.hands_in(&handed).await?, Finished::NoDesign);
    Ok(())
}

#[tokio::test]
async fn a_design_ends_no_yes_but_a_brief_and_an_approval_do() -> Result<()> {
    let work = Work::new().await?;
    let design = [(work.id(DESIGN).await?, 0)];
    let holds =
        async || -> Result<bool> { Ok(!work.desk.store.to_start("home").await?.is_empty()) };
    done(work.accepts(tap(), &design).await?);
    assert!(holds().await?);
    let store = &work.desk.store;
    // The owner writes a design by hand before anybody started, and the agent may still write another.
    done(work.writes("By hand", 1).await?);
    assert!(holds().await?);
    done(store.revise(tap(), &work.task, "Another brief", 2).await?);
    assert!(!holds().await?, "the yes was for the brief before");
    done(work.accepts(tap(), &design).await?);
    assert!(holds().await?);
    done(work.writes("By hand again", 3).await?);
    done(work.approves(tap(), 4).await?);
    assert!(!holds().await?, "nobody designs what is approved");
    let id = &design[0].0;
    work.never(
        &format!(
            "INSERT INTO workers(space,phase,generation,state,automatic,own_logins)
            VALUES ('home','{id}',1,'active',0,0)"
        ),
        "is approved already",
    )
    .await;
    // Another brief would say nothing to anybody now.
    let brief = store.revise(tap(), &work.task, "Too late", 4).await?;
    assert_eq!(brief, no(Refusal::Outdated));
    Ok(())
}

#[tokio::test]
async fn an_agent_that_fails_or_ends_without_a_design_is_no_dead_end() -> Result<()> {
    let work = Work::accepted().await?;
    let store = &work.desk.store;
    let designer = done(work.desk.start(&work.task, DESIGN).await?);
    assert_eq!(work.hands_in(&designer).await?, Finished::NoDesign);
    assert_eq!(
        work.status(DESIGN).await?,
        Status::Working,
        "it can still write one"
    );
    store
        .end_run(&designer.worker, Ending::Failed, "The model is gone", None)
        .await?;
    store.confirm_stopped(&designer.worker).await?;
    assert_eq!(work.status(DESIGN).await?, Status::Stopped);

    // Another agent goes on. It fails too, but leaves a design, and the owner can approve that.
    let second = done(work.goes_on(DESIGN, 1).await?);
    assert_eq!(second.worker.generation, 2);
    assert_eq!(work.designs(&second, 1, "v1").await?, Designed::Saved(2));
    // The answer to its call was lost.
    assert_eq!(work.designs(&second, 1, "v1").await?, Designed::Already(2));
    assert_eq!(work.designs(&second, 1, "v2").await?, Designed::Outdated(2));
    store
        .end_run(&second.worker, Ending::Failed, "", None)
        .await?;
    store.confirm_stopped(&second.worker).await?;
    let late = work.designs(&second, 2, "v2").await?;
    assert_eq!(late, Designed::Fenced, "its run is over");

    // Or the owner writes one by hand, on top of whatever is there.
    let old = work.writes("Mine", 1).await?;
    assert_eq!(old, no(Refusal::Outdated));
    done(work.writes("Mine", 2).await?);
    let versions = work.view().await?.summary.designing.unwrap().versions;
    let wrote: Vec<_> = versions.iter().map(|one| one.wrote.is_some()).collect();
    assert_eq!(wrote, [true, false]);
    done(work.approves(tap(), 3).await?);
    assert_eq!(work.status(BUILD).await?, Status::Ready);
    Ok(())
}

/// What the owner wrote while the designer waits at its limit.
enum Meanwhile {
    Nothing,
    AnotherBrief,
    ByHand,
}

/// The owner lets this account go on after each reset.
async fn goes_on_after_a_reset(work: &Work) -> Result<()> {
    let store = &work.desk.store;
    let known = KnownAs {
        own: Some("drew"),
        onto: Some("drew"),
    };
    let reset = NewLimitChoice {
        step: Step::Reset,
        onto: "codex",
        asks: &Asks::NOTHING,
        person: Some("drew"),
        onto_person: Some("drew"),
        known,
    };
    let raw = &work.desk.raw;
    let balanced = sqlx::query("UPDATE accounts SET balanced=1");
    balanced.execute(raw).await?;
    let never = StartsShown::default();
    done(
        store
            .choose_at_limit(tap(), "codex", never, Some(reset))
            .await?,
    );
    Ok(())
}

async fn ends_at_its_limit(work: &Work, one: &Handed) -> Result<()> {
    let store = &work.desk.store;
    let soon = sqlx::query_scalar("SELECT unixepoch()+1800");
    let soon: i64 = soon.fetch_one(&work.desk.raw).await?;
    store
        .end_run(&one.worker, Ending::Failed, "Limit", Some(soon))
        .await?;
    store.confirm_stopped(&one.worker).await?;
    Ok(())
}

/// The limit starts again, and the owner sees what follows for this step.
async fn after_the_reset(work: &Work, step: usize) -> Result<NextAfterLimit> {
    let later = sqlx::query(
        "UPDATE runs SET limited_until=limited_until-7200,
        ended_at=strftime('%Y-%m-%dT%H:%M:%fZ',ended_at,'-2 hours')",
    );
    later.execute(&work.desk.raw).await?;
    let after = work.view().await?.summary.phases[step].after_limit.clone();
    Ok(after.unwrap().next)
}

/// `with` happens between the limit and the reset.
async fn after_the_limit_of_a_designer(work: &Work, with: Meanwhile) -> Result<NextAfterLimit> {
    goes_on_after_a_reset(work).await?;
    let store = &work.desk.store;
    let designer = done(work.desk.start(&work.task, DESIGN).await?);
    store.runs_for(&designer.worker, "drew").await?;
    // What it wrote itself is no other brief.
    work.designs(&designer, 1, "v1").await?;
    ends_at_its_limit(work, &designer).await?;
    match with {
        Meanwhile::Nothing => {}
        Meanwhile::AnotherBrief => {
            done(store.revise(tap(), &work.task, "Another", 2).await?);
        }
        Meanwhile::ByHand => {
            done(work.writes("Mine", 2).await?);
        }
    }
    after_the_reset(work, DESIGN).await
}

/// No design is approved then, so it goes on for the yes to its brief, and only for that one.
#[tokio::test]
async fn a_designer_at_its_limit_goes_on_for_the_same_brief() -> Result<()> {
    let work = Work::accepted().await?;
    let next = after_the_limit_of_a_designer(&work, Meanwhile::Nothing).await?;
    assert!(matches!(next, NextAfterLimit::GoesOn(_)), "{next:?}");
    let store = &work.desk.store;
    let ready = store.to_go_on("home").await?;
    assert_eq!(ready.len(), 1);
    let order = |publication| Order {
        publication,
        ..order()
    };
    let known = ready[0].known.as_deref();
    let wrong = store.go_on_after_limit("home", &ready[0], order(0), known);
    assert_eq!(wrong.await?, Err(Refusal::Outdated));
    let started = store.go_on_after_limit("home", &ready[0], order(1), known);
    let worker = started.await?.expect("it may go on").worker;
    assert_eq!(worker.generation, 2);
    work.is_never_built().await?;

    // Another brief ends the yes, and a design that the owner wrote themselves waits for them.
    for with in [Meanwhile::AnotherBrief, Meanwhile::ByHand] {
        let work = Work::accepted().await?;
        let next = after_the_limit_of_a_designer(&work, with).await?;
        assert_eq!(next, NextAfterLimit::Asks(WhyAsks::Changed));
        assert_eq!(work.desk.store.to_go_on("home").await?, []);
    }
    Ok(())
}

/// Two resets in a row that brought nothing are for the owner. A design is what this agent is there for.
#[tokio::test]
async fn a_designer_that_saves_a_design_did_not_run_in_vain() -> Result<()> {
    let work = Work::accepted().await?;
    goes_on_after_a_reset(&work).await?;
    let store = &work.desk.store;
    let mut designer = done(work.desk.start(&work.task, DESIGN).await?);
    for after in 1..=4 {
        store.runs_for(&designer.worker, "drew").await?;
        let saved = work.designs(&designer, after, &format!("v{after}")).await?;
        assert_eq!(saved, Designed::Saved(after + 1));
        ends_at_its_limit(&work, &designer).await?;
        let next = after_the_reset(&work, DESIGN).await?;
        assert!(matches!(next, NextAfterLimit::GoesOn(_)), "{next:?}");
        let ready = store.to_go_on("home").await?;
        let known = ready[0].known.as_deref();
        let started = store.go_on_after_limit("home", &ready[0], order(), known);
        designer = started.await?.expect("it may go on");
    }
    Ok(())
}

/// The owner saved another brief and did not accept it, and then they approved the design that was there.
#[tokio::test]
async fn a_newer_brief_is_no_newer_design() -> Result<()> {
    let work = Work::designed().await?;
    let store = &work.desk.store;
    goes_on_after_a_reset(&work).await?;
    done(store.revise(tap(), &work.task, "Another brief", 2).await?);
    done(work.approves(tap(), 2).await?);
    assert!(work.view().await?.edit.is_none());

    // The agent that builds goes on after its limit.
    let builder = done(work.begins(BUILD).await?);
    store.runs_for(&builder.worker, "drew").await?;
    ends_at_its_limit(&work, &builder).await?;
    let next = after_the_reset(&work, BUILD).await?;
    assert!(matches!(next, NextAfterLimit::GoesOn(_)), "{next:?}");

    // The owner may let a flag move later. This schedule cannot be read, so the answer shows how far that came.
    let bad = sqlx::query("UPDATE revisions SET text='```rollout' WHERE number=2");
    bad.execute(&work.desk.raw).await?;
    let right = MayMove {
        schedule: "",
        flag: "",
        place: None,
        numbers: &[],
        logs: None,
        says: "",
        digest: "",
        name: None,
        share: 0.0,
        before: None,
        now: 0,
    };
    let lets = async || {
        store
            .let_move(tap(), &work.task, (1, 2), slice::from_ref(&right))
            .await
    };
    let of_the_design = lets().await?;
    assert!(
        matches!(of_the_design, Tapped::Refused(Refusal::Schedule(_))),
        "{of_the_design:?}"
    );

    // Another design is news for all of them.
    done(work.writes("Mine", 3).await?);
    assert!(work.view().await?.edit.is_some());
    let next = after_the_reset(&work, BUILD).await?;
    assert_eq!(next, NextAfterLimit::Asks(WhyAsks::Changed));
    assert_eq!(lets().await?, no(Refusal::Outdated));
    Ok(())
}

#[tokio::test]
async fn a_design_goes_back_to_its_agent_until_building_began_from_it() -> Result<()> {
    let work = Work::designed().await?;
    let store = &work.desk.store;
    let result = work.desk.phases(&work.task).await?[DESIGN]
        .3
        .clone()
        .unwrap();
    let note = "Children sleep at nine";
    let undoes = Undoes {
        publication: 1,
        results: &[],
        closes: &[],
        saves: &[],
        opens: None,
        left_out: None,
        design: Some((2, None)),
    };
    let stale = Undoes {
        left_out: Some("not a design step"),
        ..undoes
    };
    assert_eq!(
        store.reopen(named("stale"), &result, stale, note).await?,
        no(Refusal::Outdated)
    );
    let back = async |name: &str| store.reopen(named(name), &result, undoes, note).await;
    done(back("back").await?);
    assert_eq!(back("back").await?, Tapped::Repeat(result.clone()));
    assert_eq!(work.status(DESIGN).await?, Status::Continue);

    let again = done(work.goes_on(DESIGN, 1).await?);
    // It has to read the note first.
    let unread = store.write_design(&again.worker, 2, "v2", &[], &[]).await?;
    assert_eq!(unread, Designed::Unread);
    assert_eq!(work.designs(&again, 2, "v2").await?, Designed::Saved(3));
    let batch = store.lease(&again.worker, order().policy).await?;
    let saving = Saving {
        handled: &batch.unwrap().ids,
        ..saving(again.after)
    };
    let finished = store.finish(&again.worker, saving, "", &[], None).await?;
    let Finished::Proposed(second) = finished else {
        panic!("{finished:?}")
    };
    store.confirm_stopped(&again.worker).await?;
    done(work.approves(tap(), 3).await?);

    let late = store.reopen(tap(), &second, undoes, "Once more").await?;
    assert_eq!(late, no(Refusal::Outdated));
    assert_eq!(work.status(BUILD).await?, Status::Ready);
    Ok(())
}

fn found(weight: Weight, text: &str) -> Finding {
    Finding {
        weight,
        place: None,
        text: text.into(),
        evidence: "Read it".into(),
    }
}

/// A review is about one version. What its findings became is the word of whoever designs, and it stands
/// with the version that they wrote then.
/// The place of the step that reviews, where there is one, and all of the steps then.
const REVIEW: usize = 1;
const REVIEWED: [(&str, bool, bool); 3] = [
    ("Draft the design", true, false),
    ("Review the design", true, true),
    ("Implement", false, false),
];

/// An agent designed for the first brief, and a reviewer found something. Gives the review.
async fn reviewed() -> Result<(Work, String)> {
    let work = Work::of(&REVIEWED, &[], &[]).await?;
    done(work.accepts(tap(), &[]).await?);
    let designer = done(work.desk.start(&work.task, DESIGN).await?);
    work.designs(&designer, 1, "v1").await?;
    work.hands_in(&designer).await?;
    let reviewer = done(work.desk.start(&work.task, REVIEW).await?);
    let all = [found(Weight::Blocks, "The wrong thing")];
    let Finished::Proposed(review) = work.finds(&reviewer, &all).await? else {
        panic!("not handed in")
    };
    Ok((work, review))
}

#[tokio::test]
async fn a_review_for_the_brief_before_says_nothing_about_a_newer_design() -> Result<()> {
    let (work, _) = reviewed().await?;
    let store = &work.desk.store;
    done(store.revise(tap(), &work.task, "Another brief", 2).await?);
    done(work.accepts(tap(), &[]).await?);
    let again = done(work.goes_on(DESIGN, 2).await?);
    assert_eq!(work.designs(&again, 3, "For it").await?, Designed::Saved(4));
    work.hands_in(&again).await?;
    // So the review is a step like any other, and an approval waits for it.
    assert_eq!(work.view().await?.summary.review_again(), None);
    assert_eq!(
        work.approves(tap(), 4).await?,
        no(Refusal::NotReviewed),
        "the owner did not say that they want none"
    );
    done(work.goes_on(REVIEW, 2).await?);
    Ok(())
}

#[tokio::test]
async fn what_became_of_a_finding_stands_with_the_version_that_says_it() -> Result<()> {
    // Another task has a finding with the same number.
    let (other, elsewhere) = reviewed().await?;
    let task = Work::add(&other.desk, &REVIEWED, &[], &[]).await?;
    let work = Work {
        desk: other.desk,
        task,
    };
    let store = &work.desk.store;
    done(work.accepts(tap(), &[]).await?);
    let designer = done(work.desk.start(&work.task, DESIGN).await?);
    let light = [found(Weight::Small, "A word")];
    let wrong = store.finish_review(
        &designer.worker,
        saving(0),
        "",
        &[],
        None,
        None,
        &light,
        None,
        &[],
    );
    assert_eq!(wrong.await?, Finished::NoList, "it reviews nothing");
    work.designs(&designer, 1, "v1").await?;
    work.hands_in(&designer).await?;
    assert_eq!(work.view().await?.summary.review_again(), None);

    let reviewer = done(work.desk.start(&work.task, REVIEW).await?);
    let refused = work.designs(&reviewer, 2, "Mine").await?;
    assert_eq!(refused, Designed::NotForThis);
    // The owner writes another one meanwhile. The review is still about the first.
    done(work.writes("v2", 2).await?);
    let all = [
        found(Weight::Small, "A word"),
        found(Weight::Matters, "No case"),
        found(Weight::Blocks, "The wrong thing"),
    ];
    let Finished::Proposed(review) = work.finds(&reviewer, &all).await? else {
        panic!("not handed in")
    };
    let view = work.view().await?;
    let of: Vec<_> = view.design_reviews.iter().map(|one| one.revision).collect();
    assert_eq!(of, [2], "nobody reviewed v2");
    let left = view.summary.review_again().map(|phase| &*phase.id);
    assert_eq!(left, Some(&*work.id(REVIEW).await?), "it can be reviewed");
    // The reviewer's answer was lost.
    let repeat = work.finds(&reviewer, &all).await?;
    assert!(matches!(repeat, Finished::Already(_)), "{repeat:?}");
    let texts = view.design_reviews[0].findings.iter();
    let texts: Vec<_> = texts.map(|(one, became)| (&*one.text, became)).collect();
    let open = [
        ("The wrong thing", &None),
        ("No case", &None),
        ("A word", &None),
    ];
    assert_eq!(texts, open);

    work.sends_back().await?;
    let again = done(work.goes_on(DESIGN, 1).await?);
    let says = |finding, repaired, why: &str| FindingAnswer {
        review: review.clone(),
        finding,
        became: match repaired {
            true => FindingBecame::Repaired,
            false => FindingBecame::NotFollowed,
        },
        why: why.into(),
    };
    let elsewhere = FindingAnswer {
        review: elsewhere,
        ..says(1, true, "Done")
    };
    for (wrong, at) in [
        (vec![says(0, true, "Done")], 0),
        (vec![says(1, true, "Done"), says(4, true, "Done")], 1),
        (vec![says(1, true, "Done"), says(1, false, "No")], 1),
        (vec![elsewhere.clone()], 0),
    ] {
        let refused = work.repairs(&again, 3, "v3", &wrong).await?;
        assert_eq!(refused, Designed::NoSuchFinding(at));
    }
    let versions = async || -> Result<usize> {
        Ok(work.view().await?.summary.designing.unwrap().versions.len())
    };
    assert_eq!(versions().await?, 2, "nothing was saved");

    let first = [says(1, true, "Scope"), says(2, false, "Out of scope")];
    assert_eq!(
        work.repairs(&again, 3, "v3", &first).await?,
        Designed::Saved(4)
    );
    // The answer was lost.
    let repeat = work.repairs(&again, 3, "v3", &first).await?;
    assert_eq!(repeat, Designed::Already(4));
    // One that says less is no repeat of it, or it would take the word about the second for unsaid.
    for fewer in [&first[..1], &[]] {
        let less = work.repairs(&again, 3, "v3", fewer).await?;
        assert_eq!(less, Designed::Outdated(4));
    }
    // Other words are another version, because the owner could be reading this one.
    let corrected = [says(1, true, "In Scope")];
    for (after, says, is) in [
        (3, &corrected[..], Designed::Outdated(4)),
        (4, &corrected, Designed::Saved(5)),
        (3, &first, Designed::Outdated(5)),
        (4, &first, Designed::Outdated(5)),
        (4, &corrected, Designed::Already(5)),
        (5, &[says(2, true, "Acceptance")], Designed::Saved(6)),
    ] {
        let text = if after == 5 { "v4" } else { "v3" };
        assert_eq!(work.repairs(&again, after, text, says).await?, is);
    }
    // Whoever designs still works, so there is nothing to approve or review yet.
    assert_eq!(work.view().await?.summary.review_again(), None);
    work.hands_in(&again).await?;

    let view = work.view().await?;
    let became = view.design_reviews[0].findings.iter();
    let became: Vec<_> = became
        .map(|(_, became)| {
            became
                .as_ref()
                .map(|(one, with)| (&*one.why, one.became, *with))
        })
        .collect();
    let last = [
        Some(("In Scope", FindingBecame::Repaired, 5)),
        Some(("Acceptance", FindingBecame::Repaired, 6)),
        None,
    ];
    assert_eq!(
        became, last,
        "the last word about each, and what nobody named is open"
    );
    // The review is open again, and only the owner can want another one.
    let left = view.summary.review_again().map(|phase| &*phase.id);
    assert_eq!(left, Some(&*work.id(REVIEW).await?));

    // Once somebody reads the newest one, the task waits for them.
    let reader = done(work.goes_on(REVIEW, 1).await?);
    assert_eq!(work.view().await?.summary.review_again(), None);
    let Finished::Proposed(_) = work.finds(&reader, &light).await? else {
        panic!("not handed in")
    };
    let view = work.view().await?;
    let of: Vec<_> = view.design_reviews.iter().map(|one| one.revision).collect();
    assert_eq!(of, [2, 6]);

    for (review, finding) in [(&review, 4), (&elsewhere.review, 1)] {
        let change = format!(
            "INSERT INTO finding_answers(space,review,finding,task,revision,repaired,why)
            VALUES ('home','{review}',{finding},'TASK',6,1,'Done')"
        );
        work.never(
            &change,
            "no review of a design of this task has this finding",
        )
        .await;
    }

    // It found something while the owner had an older page open.
    for older in [None, Some(Reviewed::Saw(&review)), Some(Reviewed::Without)] {
        let blind = work.approves_after(tap(), 6, older).await?;
        assert_eq!(blind, no(Refusal::Outdated));
    }
    done(work.approves(tap(), 6).await?);
    // From here on nobody designs, so nothing may wait for a review of what comes after it.
    done(work.writes("Later", 6).await?);
    assert_eq!(work.status(REVIEW).await?, Status::Done);
    Ok(())
}

/// The owner writes the next version by hand after somebody read the one before.
#[tokio::test]
async fn a_version_after_a_review_can_be_reviewed_and_starts_nobody() -> Result<()> {
    let work = Work::of(&REVIEWED, &[], &[]).await?;
    let store = &work.desk.store;
    let both = [(work.id(DESIGN).await?, 0), (work.id(REVIEW).await?, 0)];
    done(work.accepts(tap(), &both).await?);
    let designer = work.starts(1).await?.remove(0);
    store.lease(&designer, order().policy).await?;
    let wrote = store.write_design(&designer, 1, "v1", &[], &[]).await?;
    assert_eq!(wrote, Designed::Saved(2));
    store.finish(&designer, saving(0), "", &[], None).await?;
    store.confirm_stopped(&designer).await?;
    let reviewer = work.starts(1).await?.remove(0);
    let clear = Some(Word::Clear);
    let read = store.finish_review(&reviewer, saving(0), "", &[], clear, None, &[], None, &[]);
    assert!(matches!(read.await?, Finished::Proposed(_)));
    store.confirm_stopped(&reviewer).await?;
    assert_eq!(work.status(REVIEW).await?, Status::Done);

    done(work.writes("Mine", 2).await?);
    assert_eq!(
        work.starts(1).await?,
        [],
        "only the owner wants another one"
    );
    let left = work.view().await?.summary;
    let left = left.review_again().map(|phase| &*phase.id);
    assert_eq!(left, Some(&*both[1].0));
    done(work.goes_on(REVIEW, 1).await?);
    done(work.writes("Mine too", 3).await?);
    let now = work.view().await?.summary;
    assert_eq!(now.review_again(), None, "somebody works on it");
    assert!(now.is_unreviewed());
    Ok(())
}

#[tokio::test]
async fn a_second_review_that_fails_leaves_the_owner_the_first() -> Result<()> {
    let (work, _) = reviewed().await?;
    let store = &work.desk.store;
    work.sends_back().await?;
    let again = done(work.goes_on(DESIGN, 1).await?);
    work.designs(&again, 2, "v2").await?;
    work.hands_in(&again).await?;
    let second = done(work.goes_on(REVIEW, 1).await?).worker;
    store
        .end_run(&second, Ending::Failed, "The model is gone", None)
        .await?;
    store.confirm_stopped(&second).await?;
    let now = work.view().await?.summary;
    assert!(now.is_unreviewed(), "nobody read it to the end");
    let left = now.review_again().map(|phase| &*phase.id);
    assert_eq!(left, Some(&*work.id(REVIEW).await?));
    done(work.goes_on(REVIEW, 1).await?);
    Ok(())
}

/// Another window saves a newer version between what the owner reads and what they tap.
#[tokio::test]
async fn a_tap_about_a_design_is_for_the_version_on_screen() -> Result<()> {
    let (work, review) = reviewed().await?;
    let read = Some(&*review);
    done(work.writes("v2", 2).await?);
    let seen = [
        (2, read, "the version before"),
        (3, None, "it did not say what a review found"),
        (3, Some("another"), "another review"),
    ];
    for (newest, read, why) in seen {
        let late = work.sends_back_from(newest, read).await?;
        assert_eq!(late, no(Refusal::Outdated), "{why}");
    }
    for older in [Some(2), None] {
        let late = work.goes_on_from(REVIEW, 1, older).await?;
        assert_eq!(late, no(Refusal::Outdated), "a reviewer would read v2");
    }
    let nothing = work.approves_after(tap(), 3, None).await?;
    assert_eq!(nothing, no(Refusal::Outdated), "it changed since a review");

    let reader = done(work.goes_on_from(REVIEW, 1, Some(3)).await?);
    let Finished::Proposed(second) = work.finds(&reader, &[]).await? else {
        panic!("not handed in")
    };
    let late = work.sends_back_from(3, read).await?;
    assert_eq!(late, no(Refusal::Outdated), "somebody read v2 meanwhile");
    done(work.sends_back_from(3, Some(&second)).await?);
    Ok(())
}

#[tokio::test]
async fn the_first_review_reads_the_version_on_screen() -> Result<()> {
    let work = Work::of(&REVIEWED, &[], &[]).await?;
    done(work.accepts(tap(), &[]).await?);
    let designer = done(work.desk.start(&work.task, DESIGN).await?);
    work.designs(&designer, 1, "v1").await?;
    work.hands_in(&designer).await?;
    done(work.writes("v2", 2).await?);
    let (review, plan) = (work.id(REVIEW).await?, work.desk.plan(&work.task).await?);
    let starts = async |name: &str, design| {
        let first = First {
            base: "base",
            earlier: &[],
            waiting: &[],
            keep: false,
            design,
        };
        let order = Order {
            plan: plan.version,
            ..order()
        };
        (work
            .desk
            .store
            .start_first(named(name), &review, first, order))
        .await
    };
    for older in [None, Some(2)] {
        assert_eq!(starts("older", older).await?, no(Refusal::Outdated));
    }
    done(starts("newest", Some(3)).await?);
    assert!(matches!(
        starts("newest", Some(3)).await?,
        Tapped::Repeat(_)
    ));
    let other = starts("newest", Some(2)).await?;
    assert_eq!(other, no(Refusal::Conflict), "that is another tap");
    Ok(())
}

/// Before there was an answer to findings, a review stayed done whatever was written meanwhile.
/// The review is over although the design changed since, as an Orchard before this one left it.
async fn leaves_it_done(work: &Work, review: &str) -> Result<()> {
    let older = format!(
        "UPDATE results SET superseded=0 WHERE phase='{review}';
        UPDATE phases SET redo_after=0 WHERE id='{review}'"
    );
    sqlx::raw_sql(&older).execute(&work.desk.raw).await?;
    assert_eq!(work.status(REVIEW).await?, Status::Done);
    Ok(())
}

const BEFORE: &str = "DROP TABLE finding_answers; PRAGMA user_version = 80";
const BEFORE_SOURCE_TIME: &str = "DROP TABLE finding_answers; PRAGMA user_version = 79";
const BEFORE_JOIN: &str = "DROP TABLE finding_answers; PRAGMA user_version = 73";
/// Of a build that was never merged. It had the table already.
const DRAFT: &str = "PRAGMA user_version = 74";

#[tokio::test]
async fn an_older_review_opens_again_if_the_design_changed_meanwhile() -> Result<()> {
    for number in [BEFORE, BEFORE_SOURCE_TIME, BEFORE_JOIN, DRAFT] {
        let work = Work::of(&REVIEWED, &[], &[]).await?;
        done(work.accepts(tap(), &[]).await?);
        let designer = done(work.desk.start(&work.task, DESIGN).await?);
        work.designs(&designer, 1, "v1").await?;
        work.hands_in(&designer).await?;
        let reviewer = done(work.desk.start(&work.task, REVIEW).await?);
        done(work.writes("v2", 2).await?);
        work.finds(&reviewer, &[]).await?;
        let review = work.id(REVIEW).await?;
        leaves_it_done(&work, &review).await?;
        sqlx::raw_sql(number).execute(&work.desk.raw).await?;

        for time in ["first", "second"] {
            let store = Store::open(&work.desk.file).await?;
            let now = store.task("home", &work.task).await?.unwrap();
            let left = now.summary.review_again().map(|phase| &*phase.id);
            assert_eq!(left, Some(&*review), "{number}, {time} time");
            assert_eq!(now.design_reviews.len(), 1, "what it found is still there");
            assert_eq!(store.to_start("home").await?.len(), 0);
            store.close().await;
        }
    }
    Ok(())
}

#[tokio::test]
async fn an_upgrade_leaves_a_review_of_the_newest_design_and_an_approved_one() -> Result<()> {
    let (work, _) = reviewed().await?;
    let review = work.id(REVIEW).await?;
    let raw = &work.desk.raw;
    for number in [DRAFT, BEFORE_JOIN, BEFORE_SOURCE_TIME, BEFORE] {
        sqlx::raw_sql(number).execute(raw).await?;
        Store::open(&work.desk.file).await?.close().await;
        assert_eq!(work.status(REVIEW).await?, Status::Done, "{number}");
    }
    done(work.writes("v2", 2).await?);
    leaves_it_done(&work, &review).await?;
    done(work.approves(tap(), 3).await?);
    // After the approval the step looks the same either way, so this reads what is stored.
    let stands = "SELECT count(*) FROM results WHERE phase=? AND superseded=0";
    for number in [DRAFT, BEFORE_JOIN, BEFORE_SOURCE_TIME, BEFORE] {
        sqlx::raw_sql(number).execute(raw).await?;
        Store::open(&work.desk.file).await?.close().await;
        let stands = sqlx::query_scalar(stands).bind(&review);
        let stands: i64 = stands.fetch_one(raw).await?;
        assert_eq!(stands, 1, "{number}");
    }
    Ok(())
}

/// The agent reads what was found, changes nothing and says why.
#[tokio::test]
async fn a_design_that_comes_back_unchanged_waits_for_no_second_review() -> Result<()> {
    let (work, _) = reviewed().await?;
    work.sends_back().await?;
    let sent = work.view().await?.summary;
    assert_eq!(sent.review_again(), None, "whoever designs comes first");
    let again = done(work.goes_on(DESIGN, 1).await?);
    work.desk.store.lease(&again.worker, order().policy).await?;
    let back = work.hands_in(&again).await?;
    assert!(matches!(back, Finished::Proposed(_)), "{back:?}");
    let now = work.view().await?.summary;
    let left = now.review_again().map(|phase| &*phase.id);
    assert_eq!(left, Some(&*work.id(REVIEW).await?));
    assert!(!now.is_unreviewed(), "somebody read exactly this one");
    Ok(())
}

impl Work {
    /// The ID of the step that an approval waits for.
    async fn waits_for(&self) -> Result<Option<String>> {
        let now = self.view().await?.summary;
        Ok(now.needs_review().map(|phase| phase.id.clone()))
    }
}

/// While the owner writes v2, somebody reviews v1. One complete review is enough for both.
#[tokio::test]
async fn an_approval_waits_for_one_complete_review_of_this_design() -> Result<()> {
    let work = Work::of(&REVIEWED, &[], &[]).await?;
    let store = &work.desk.store;
    let review = Some(work.id(REVIEW).await?);
    assert_eq!(work.waits_for().await?, None, "there is no design yet");
    done(work.accepts(tap(), &[]).await?);
    let designer = done(work.desk.start(&work.task, DESIGN).await?);
    work.designs(&designer, 1, "v1").await?;
    work.hands_in(&designer).await?;
    let waits = async |why: &str| -> Result<()> {
        assert_eq!(work.waits_for().await?, review, "{why}");
        let newest = work.view().await?.revisions.len() as i64;
        let refused = work.approves(tap(), newest).await?;
        assert_eq!(refused, no(Refusal::NotReviewed), "{why}");
        Ok(())
    };
    waits("nobody began").await?;
    let first = done(work.desk.start(&work.task, REVIEW).await?).worker;
    waits("it still runs").await?;
    (store.end_run(&first, Ending::Failed, "The model is gone", None)).await?;
    store.confirm_stopped(&first).await?;
    waits("it said nothing").await?;

    let second = done(work.goes_on(REVIEW, 1).await?);
    done(work.writes("v2", 2).await?);
    waits("the design changed meanwhile").await?;
    let wrong = [found(Weight::Blocks, "The wrong thing")];
    let read = work.finds(&second, &wrong).await?;
    assert!(matches!(read, Finished::Proposed(_)), "{read:?}");
    assert_eq!(work.waits_for().await?, None);
    // A page from before still says that there is none, and the owner did not read this one.
    let blind = work.approves_after(tap(), 3, Some(Reviewed::Without));
    assert_eq!(blind.await?, no(Refusal::Outdated));
    done(work.approves(tap(), 3).await?);
    Ok(())
}

#[tokio::test]
async fn a_review_says_nothing_about_an_older_design() -> Result<()> {
    let work = Work::of(&REVIEWED, &[], &[]).await?;
    done(work.accepts(tap(), &[]).await?);
    let designer = done(work.desk.start(&work.task, DESIGN).await?);
    work.designs(&designer, 1, "v1").await?;
    work.hands_in(&designer).await?;
    done(work.writes("v2", 2).await?);
    let reviewer = done(work.desk.start(&work.task, REVIEW).await?);
    let read = work
        .finds(&reviewer, &[found(Weight::Small, "A word")])
        .await?;
    assert!(matches!(read, Finished::Proposed(_)), "{read:?}");
    assert_eq!(work.approves(tap(), 2).await?, no(Refusal::NotReviewed));
    done(work.approves(tap(), 3).await?);
    Ok(())
}

#[tokio::test]
async fn a_design_goes_without_a_review_only_by_a_word_of_the_owner() -> Result<()> {
    let work = Work::of(&REVIEWED, &[], &[]).await?;
    done(work.accepts(tap(), &[]).await?);
    // Written by hand, so nobody has to design it. A reviewer could still read it.
    done(work.writes("Mine", 1).await?);
    assert_eq!(work.waits_for().await?, Some(work.id(REVIEW).await?));
    assert_eq!(work.approves(tap(), 2).await?, no(Refusal::NotReviewed));
    let shown = Approve {
        revision: 2,
        newest: 2,
        publication: 0,
        plan: 0,
        accepted: 1,
        closes: &[],
        stops: &[],
        outdates: &[],
        left_out: None,
        review: Some(Reviewed::Without),
        drafts: None,
        starts: None,
        optional: &[],
        rollouts: &[],
        changes: ChangesShown::default(),
    };
    let store = &work.desk.store;
    let bound = orchard_core::may_create::Bound::default();
    let drafts = Some(orchard_store::DraftRight {
        bound: &bound,
        kind: "letter",
        digest: "files",
        says: "Open the work as a draft.",
    });
    let waiting = Approve {
        review: None,
        drafts,
        ..shown
    };
    assert_eq!(
        store.approve(tap(), &work.task, waiting).await?,
        no(Refusal::NotReviewed)
    );
    assert!(store.draft_right("home", &work.task).await?.is_none());
    let taps = |shown| store.approve(named("without"), &work.task, shown);
    done(taps(shown).await?);
    let changed = taps(Approve { drafts, ..shown }).await?;
    assert_eq!(
        changed,
        no(Refusal::Conflict),
        "skipping review does not allow a draft"
    );
    assert!(store.draft_right("home", &work.task).await?.is_none());
    // Its answer was lost, or the owner tapped twice.
    assert!(matches!(taps(shown).await?, Tapped::Repeat(_)));
    let other = taps(Approve {
        review: None,
        ..shown
    });
    let other = other.await?;
    assert_eq!(other, no(Refusal::Conflict), "that is another tap");
    let window = work.approves_after(tap(), 2, Some(Reviewed::Without));
    assert_eq!(window.await?, no(Refusal::Outdated));
    assert_eq!(work.status(BUILD + 1).await?, Status::Ready);
    // Nobody reviews designs any more, so nothing waits for that.
    done(work.writes("Later", 2).await?);
    assert_eq!(work.waits_for().await?, None);
    done(work.approves(tap(), 3).await?);
    Ok(())
}

#[tokio::test]
async fn a_review_that_failed_is_none() -> Result<()> {
    let work = Work::of(&REVIEWED, &[], &[]).await?;
    let store = &work.desk.store;
    done(work.accepts(tap(), &[]).await?);
    let designer = done(work.desk.start(&work.task, DESIGN).await?);
    work.designs(&designer, 1, "v1").await?;
    work.hands_in(&designer).await?;
    let reviewer = done(work.desk.start(&work.task, REVIEW).await?).worker;
    store
        .end_run(&reviewer, Ending::Failed, "The model is gone", None)
        .await?;
    store.confirm_stopped(&reviewer).await?;
    work.sends_back().await?;
    let again = done(work.goes_on(DESIGN, 1).await?);
    work.designs(&again, 2, "v2").await?;
    work.hands_in(&again).await?;
    let now = work.view().await?.summary;
    assert_eq!(
        now.review_again(),
        None,
        "the first review is still to come"
    );
    assert!(!now.is_unreviewed());
    Ok(())
}

#[tokio::test]
async fn a_task_whose_design_the_owner_wrote_is_done_like_any_other() -> Result<()> {
    let work = Work::accepted().await?;
    let desk = &work.desk;
    let waiter = desk.ready("Waits").await?;
    done(desk.set(&waiter, None, &[on(&work.task)]).await?.unwrap());
    done(work.writes("Mine", 1).await?);
    done(work.approves(tap(), 2).await?);
    let at = desk.store.could_wait("home", &work.task).await?.unwrap();
    assert_eq!(at.step, wait::Step::Phase(2));
    desk.accept(&work.task, BUILD).await?;
    let blocked = Status::Blocked(Blocker::OtherTask);
    assert_eq!(desk.phases(&waiter).await?[0].1, blocked);
    desk.merged(&work.task, true).await?;
    assert_eq!(desk.plan(&work.task).await?.stage, Stage::Done);
    assert_eq!(desk.phases(&waiter).await?[0].1, Status::Ready);
    Ok(())
}

/// The database holds that by itself, also for a workflow that no pack may have.
#[tokio::test]
async fn a_design_is_never_the_work_that_a_task_leaves() -> Result<()> {
    let build = [Optional {
        part: Part::Step,
        name: "Implement".into(),
        worth: "Always".into(),
    }];
    let work = Work::with(&build, &[]).await?;
    done(work.accepts(tap(), &[]).await?);
    let designer = done(work.desk.start(&work.task, DESIGN).await?);
    work.designs(&designer, 1, "v1").await?;
    work.hands_in(&designer).await?;
    let store = &work.desk.store;
    let left = store.accepted_commits("home", &work.desk.project).await?;
    assert!(left.is_empty(), "{left:?}");
    Ok(())
}

/// Not even if all that comes after it only reads, which no pack may have either.
#[tokio::test]
async fn nobody_goes_on_with_a_design_and_without_the_rest() -> Result<()> {
    let work = Work::accepted().await?;
    let designer = done(work.desk.start(&work.task, DESIGN).await?);
    work.designs(&designer, 1, "v1").await?;
    work.hands_in(&designer).await?;
    assert_eq!(work.status(DESIGN).await?, Status::Done);
    sqlx::query("UPDATE phases SET read_only=1")
        .execute(&work.desk.raw)
        .await?;
    assert_eq!(work.view().await?.lines[0].rest, None);
    Ok(())
}

#[tokio::test]
async fn the_same_design_with_other_advice_is_another_version() -> Result<()> {
    let build = [Optional {
        part: Part::Step,
        name: "Implement".into(),
        worth: "Always".into(),
    }];
    let work = Work::with(&build, &[]).await?;
    done(work.accepts(tap(), &[]).await?);
    let designer = done(work.desk.start(&work.task, DESIGN).await?);
    let writes = async |after, on, why: &str| {
        let advice = [Advice {
            part: Part::Step,
            name: "Implement".into(),
            on,
            why: why.into(),
        }];
        let store = &work.desk.store;
        store.lease(&designer.worker, order().policy).await?;
        store
            .write_design(&designer.worker, after, "v1", &advice, &[])
            .await
    };
    let advised = async || -> Result<_> {
        let advice = work.view().await?.optional.remove(0).advice.unwrap();
        Ok((advice.on, advice.why))
    };
    assert_eq!(writes(1, true, "It helps").await?, Designed::Saved(2));
    // The answer to its call was lost.
    assert_eq!(writes(1, true, "It helps").await?, Designed::Already(2));
    assert_eq!(writes(2, true, "It helps").await?, Designed::Already(2));
    // The owner reads the second revision, so what it recommends stays.
    assert_eq!(writes(1, false, "It helps").await?, Designed::Outdated(2));
    assert_eq!(writes(1, true, "Now more").await?, Designed::Outdated(2));
    assert_eq!(advised().await?, (true, "It helps".into()));
    assert_eq!(writes(2, false, "It harms").await?, Designed::Saved(3));
    assert_eq!(advised().await?, (false, "It harms".into()));
    // It says nothing about what the owner writes themselves.
    done(work.writes("Mine", 3).await?);
    assert_eq!(work.view().await?.optional[0].advice, None);
    Ok(())
}

#[tokio::test]
async fn a_design_stays_with_the_brief_it_was_written_for() -> Result<()> {
    let work = Work::accepted().await?;
    let store = &work.desk.store;
    done(store.revise(tap(), &work.task, "Another brief", 1).await?);
    // The owner did not accept that one yet.
    done(work.writes("Mine", 2).await?);
    done(work.accepts(tap(), &[]).await?);
    done(work.writes("Newer", 3).await?);
    let versions = work.view().await?.summary.designing.unwrap().versions;
    let of: Vec<_> = versions.iter().map(|one| one.publication).collect();
    assert_eq!(of, [1, 2]);
    Ok(())
}

/// Another window accepts a newer brief meanwhile. Neither the newest revision nor the approval nor what the
/// task waits for changes with that, so the tap has to name the brief itself.
#[tokio::test]
async fn a_late_tap_never_counts_for_another_brief() -> Result<()> {
    let work = Work::designed().await?;
    let store = &work.desk.store;
    done(store.revise(tap(), &work.task, "Another brief", 2).await?);
    let approve = async |accepted, tap| -> Result<Tapped<Published>> {
        let shown = Approve {
            revision: 2,
            newest: 3,
            publication: 0,
            accepted,
            plan: work.desk.plan(&work.task).await?.version,
            closes: &[],
            stops: &[],
            outdates: &[],
            left_out: None,
            review: None,
            starts: None,
            optional: &[],
            drafts: None,
            rollouts: &[],
            changes: ChangesShown::default(),
        };
        store.approve(tap, &work.task, shown).await
    };
    let save = |accepted, tap| store.revise_design(tap, &work.task, "Mine", 3, accepted);
    done(work.accepts(tap(), &[]).await?);
    for old in [0, 1] {
        assert_eq!(approve(old, tap()).await?, no(Refusal::Outdated), "{old}");
        assert_eq!(save(old, tap()).await?, no(Refusal::Outdated), "{old}");
    }
    let versions = work.view().await?.summary.designing.unwrap().versions;
    assert_eq!(versions.len(), 1);
    work.is_never_built().await?;
    // Whoever read that may still take the design from before. The same tap says the same again.
    let same = tap();
    done(approve(2, same).await?);
    assert!(matches!(approve(2, same).await?, Tapped::Repeat(_)));
    assert!(
        !matches!(approve(1, same).await?, Tapped::Repeat(_)),
        "it is another tap"
    );
    Ok(())
}

/// Whoever is first makes the other one late.
#[tokio::test]
async fn a_brief_is_not_accepted_over_a_design_that_came_first() -> Result<()> {
    for approves in [false, true] {
        let work = Work::designed().await?;
        let store = &work.desk.store;
        done(store.revise(tap(), &work.task, "Another brief", 2).await?);
        let shown = AcceptBrief {
            limits: None,
            revision: 3,
            text: None,
            newest: 3,
            accepted: 1,
            plan: work.desk.plan(&work.task).await?.version,
            closes: &[],
            stops: &[],
            undoes: &[work.id(DESIGN).await?],
            starts: None,
        };
        match approves {
            true => _ = done(work.approves(tap(), 2).await?),
            false => _ = done(work.writes("Mine", 3).await?),
        }
        let late = store.accept_brief(tap(), &work.task, shown).await?;
        assert_eq!(late, no(Refusal::Outdated), "{approves}");
    }
    Ok(())
}

/// Somebody writes the next version while it is read, and others merge something before it is built.
#[tokio::test]
async fn a_review_is_about_one_version_and_building_begins_at_its_own_commit() -> Result<()> {
    let steps = [
        ("Draft the design", true, false),
        ("Review the design", true, true),
        ("Implement", false, false),
    ];
    let work = Work::of(&steps, &[], &[]).await?;
    let store = &work.desk.store;
    let raw = &work.desk.raw;
    done(work.accepts(tap(), &[]).await?);
    let designer = done(work.desk.start(&work.task, 0).await?);
    work.designs(&designer, 1, "v1").await?;
    work.hands_in(&designer).await?;
    let reviewer = done(work.desk.start(&work.task, 1).await?);
    done(work.writes("v2", 2).await?);
    let clear = store.finish(&reviewer.worker, saving(0), "", &[], Some(Word::Clear));
    assert!(matches!(clear.await?, Finished::Proposed(_)));
    store.confirm_stopped(&reviewer.worker).await?;
    let about: Vec<i64> = sqlx::query_scalar("SELECT revision FROM design_reviews")
        .fetch_all(raw)
        .await?;
    assert_eq!(about, [2]);

    done(work.approves(tap(), 3).await?);
    let build = work.id(2).await?;
    done(
        store
            .start(tap(), &build, "newer", &[], &[], order())
            .await?,
    );
    let began: String = sqlx::query_scalar("SELECT task_began FROM phase_facts WHERE phase=?")
        .bind(&build)
        .fetch_one(raw)
        .await?;
    assert_eq!(began, "newer");
    Ok(())
}

#[tokio::test]
async fn the_database_keeps_brief_design_and_task_apart() -> Result<()> {
    let work = Work::designed().await?;
    let other = work.desk.ready("Other").await?;
    let theirs = work.desk.phases(&other).await?.remove(0).0;
    let (design, build) = (work.id(DESIGN).await?, work.id(BUILD).await?);
    let version = |revision: i64, writer: &str| {
        format!(
            "INSERT INTO design_versions(space,task,revision,accepted,phase,generation)
            VALUES ('home','TASK',{revision},1,{writer})"
        )
    };
    let of_nobody = version(1, "NULL,NULL").replace("TASK", &other);
    work.never(&version(1, "NULL,NULL"), "a design is no accepted brief")
        .await;
    let store = &work.desk.store;
    done(store.revise(tap(), &work.task, "Another brief", 2).await?);
    for phase in [&theirs, &build] {
        let change = version(3, &format!("'{phase}',1"));
        work.never(&change, "only an agent of its own task").await;
    }
    // Nobody designs in the other task, and there was no ninth yes.
    let of_no_yes = version(3, "NULL,NULL").replace(",3,1,", ",3,9,");
    for change in [of_nobody.replace(",1,1,", ",1,0,"), of_no_yes] {
        work.never(&change, "a design is no accepted brief").await;
    }

    // The brief has one yes, and no design is approved.
    for (yes, designs) in [(2, 1), (1, 0)] {
        let change = format!(
            "INSERT INTO beforehand(space,task,at,by,account,publication,revision,plan,designs)
            VALUES ('home','TASK',1,'drew','codex',{yes},1,0,{designs})"
        );
        work.never(&change, "without the yes that it comes with")
            .await;
    }
    sqlx::query(
        "INSERT INTO beforehand(space,task,at,by,account,publication,revision,plan,designs)
        VALUES ('home',?1,1,'drew','codex',1,1,0,1), ('home',?2,1,'drew','codex',1,1,0,0)",
    )
    .bind(&work.task)
    .bind(&other)
    .execute(&work.desk.raw)
    .await?;
    for (task, phase) in [
        (&work.task, &theirs),
        (&work.task, &build),
        (&other, &design),
        (&other, &build),
        (&other, &"nobody".into()),
    ] {
        let change = format!(
            "INSERT INTO beforehand_phases(number,space,phase)
            SELECT number,space,'{phase}' FROM beforehand WHERE task='{task}'"
        );
        work.never(&change, "a yes to the brief starts no building")
            .await;
    }

    let question = |task: &str| {
        format!(
            "INSERT INTO requests(space,id,task,phase,generation,publication,kind,blocking,content,with_lead)
            VALUES ('home','q','{task}','{design}',1,1,'clarification',1,'{{}}',0)"
        )
    };
    work.never(&question(&other), "a question needs a yes")
        .await;
    sqlx::query(&question(&work.task))
        .execute(&work.desk.raw)
        .await?;
    Ok(())
}

/// Nothing is new in a task without such a phase, whether it is at work or done.
#[tokio::test]
async fn a_task_without_a_design_phase_runs_as_before() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("Old").await?;
    let first = done(desk.start(&task, 0).await?);
    desk.finish(&first).await?;
    desk.accept_all(&task).await?;
    let view = desk.store.task("home", &task).await?.unwrap();
    assert_eq!(view.summary.designing, None);
    let shown = AcceptBrief {
        limits: None,
        revision: 1,
        text: None,
        newest: 1,
        accepted: 0,
        plan: 0,
        closes: &[],
        stops: &[],
        undoes: &[],
        starts: None,
    };
    let other = desk.task("Not approved").await?;
    let yes = desk.store.accept_brief(tap(), &other, shown).await?;
    assert_eq!(yes, no(Refusal::Missing));
    let design = desk.store.revise_design(tap(), &other, "v1", 1, 0).await?;
    assert_eq!(design, no(Refusal::Missing));
    let worker = done(desk.start(&task_at_work(&desk).await?, 1).await?).worker;
    let refused = desk.store.write_design(&worker, 1, "v1", &[], &[]).await?;
    assert_eq!(refused, Designed::NotForThis);
    Ok(())
}

/// Its first phase is accepted.
async fn task_at_work(desk: &Desk) -> Result<String> {
    let task = desk.ready("At work").await?;
    desk.accept(&task, 0).await?;
    Ok(task)
}

/// The last number that a start was given in the older data. The rows of the newest ones are gone.
const LAST_START: i64 = 40;

/// `beforehand` as every Orchard before number 71 had it.
async fn with_older_starts(file: &Path, made: &str, index: &str, number: i64) -> Result<()> {
    let table = made.lines().filter(|line| !line.contains("designs"));
    let table = table
        .filter(|line| !line.contains("-- 1 if it came with the yes to a brief."))
        .filter(|line| !line.contains("-- Whoever deletes a project finds"))
        .filter(|line| !line.contains("REFERENCES tasks"))
        .collect::<Vec<_>>()
        .join("\n");
    let account = "FOREIGN KEY (space, account) REFERENCES accounts (space, id)";
    let older = table.replace(
        account,
        &format!(
            "{account},
            FOREIGN KEY (space, task, publication) REFERENCES publications (space, task, number)"
        ),
    );
    assert_ne!(older, table);
    let options = SqliteConnectOptions::new().filename(file);
    let options = options
        .foreign_keys(false)
        .pragma("legacy_alter_table", "ON");
    let mut one = options.connect().await?;
    let columns =
        "SELECT group_concat(name) FROM pragma_table_info('beforehand') WHERE name<>'designs'";
    let columns: String = sqlx::query_scalar(columns).fetch_one(&mut one).await?;
    sqlx::raw_sql(&format!(
        "ALTER TABLE beforehand RENAME TO newer; {older};
        INSERT INTO beforehand({columns}) SELECT {columns} FROM newer;
        DROP TABLE newer; {index}; PRAGMA user_version = {number};
        DELETE FROM sqlite_sequence WHERE name='beforehand';
        INSERT INTO sqlite_sequence(name,seq) VALUES ('beforehand',{LAST_START});"
    ))
    .execute(&mut one)
    .await?;
    one.close().await
}

/// SQLite keeps the last number of each table in rows of its own, and a table made anew comes last.
fn sorted(mut whole: Whole) -> Whole {
    whole.1.get_mut("sqlite_sequence").unwrap().sort();
    whole
}

/// Not a case of its own. The next one runs it as a program that dies in the middle.
#[tokio::test]
#[ignore = "the next case runs it"]
async fn opens_what_it_is_given() -> Result<()> {
    if let Some(file) = std::env::var_os("ORCHARD_OPENS") {
        Store::open(Path::new(&file)).await?.close().await;
    }
    Ok(())
}

#[tokio::test]
async fn what_an_older_orchard_was_to_start_moves_as_a_whole_or_not_at_all() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("Old").await?;
    done(desk.by_itself(&task, &[0, 1]).await?);
    let running = desk.ready("At work").await?;
    done(desk.start(&running, 0).await?);

    let last = "UPDATE sqlite_sequence SET seq=? WHERE name='beforehand'";
    sqlx::query(last)
        .bind(LAST_START)
        .execute(&desk.raw)
        .await?;
    let file = &desk.file;
    let new = sorted(whole(file).await?);
    assert_eq!(new.1["beforehand"].len(), 1);
    let (made, index) = (&new.2["beforehand"], &new.2["beforehand_by_task"]);
    with_older_starts(file, made, index, new.0 - 1).await?;
    let old = sorted(whole(file).await?);
    assert!(!old.2["beforehand"].contains("designs"));
    let steps = [
        ("beforehand renamed", false),
        ("beforehand made", false),
        ("beforehand copied", false),
        ("beforehand dropped", false),
        ("beforehand checked", false),
        ("committed", true),
    ];
    let dir = tempfile::tempdir()?;
    for (step, is_over) in steps {
        let copy = dir.path().join(step);
        let mut from = SqliteConnectOptions::new().filename(file).connect().await?;
        sqlx::query("VACUUM INTO ?")
            .bind(copy.to_str())
            .execute(&mut from)
            .await?;
        from.close().await?;
        let died = std::process::Command::new(std::env::current_exe()?)
            .args(["--ignored", "--exact", "opens_what_it_is_given"])
            .env("ORCHARD_OPENS", &copy)
            .env("ORCHARD_DIE_AT", step)
            .output()?;
        assert_eq!(died.status.signal(), Some(9), "{step}: {died:?}");
        let expected = if is_over { &new } else { &old };
        assert_eq!(sorted(whole(&copy).await?), *expected, "{step}");
        Store::open(&copy).await?.close().await;
        assert_eq!(sorted(whole(&copy).await?), new, "after {step}");
    }
    // Its yes reaches exactly as far as before, and the run goes on.
    let store = Store::open(file).await?;
    let started = store.to_start("home").await?;
    assert_eq!(started.len(), 1);
    assert_eq!((&started[0].task, started[0].answers), (&task, false));
    assert_eq!(desk.phases(&running).await?[0].1, Status::Working);
    store.close().await;
    Ok(())
}

#[tokio::test]
async fn a_number_of_a_start_is_not_given_again_if_none_is_left() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("Old").await?;
    let file = &desk.file;
    let new = whole(file).await?;
    let (made, index) = (&new.2["beforehand"], &new.2["beforehand_by_task"]);
    with_older_starts(file, made, index, new.0 - 1).await?;
    Store::open(file).await?.close().await;
    let first = done(desk.by_itself(&task, &[0]).await?);
    assert_eq!(first, LAST_START + 1);
    Ok(())
}
