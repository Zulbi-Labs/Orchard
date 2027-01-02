// Guards rights, data: nothing starts in an archived project, and nothing of it is lost
// Runs with: rights
// In Orchard: yes
//! The owner archives a project and brings it back. Nothing of it is deleted, and until
//! it is back nothing in it starts or changes. Each case runs over real connections to one SQLite
//! file. The Host, its Lead and workers are stand-ins.

#[allow(dead_code)] // Each journey uses its own part of it.
mod cuts;
#[allow(dead_code)] // Each journey uses its own part of it.
mod desk;
#[allow(dead_code)] // Each journey uses its own part of it.
mod outside;

use std::collections::BTreeSet;

use cuts::cut_short;
use desk::*;
use orchard_core::{Budget, artifact::Values, handoff::Blocked, lead::Skip, phase::Status};
use orchard_store::{
    ActionEnd, ActionState, ActionWords, Agent, Aim, Allows, Archiving, Asks, Begin, Ending,
    Finished, Given, In, Interrupting, KindProposes, Left, MadeArtifact, NewDraft, NewProject,
    NewSending, NewWords, OfKind, OwnWords, PauseShown, Process, Progress, Receiver, Refusal,
    Running, Saving, SeenArchiving, SendingState, SetAside, Stood, Store, TakingUp, Tap, Tapped,
    There, UpstreamView, WaitingWords, Word, Worker,
};
use sqlx::Result;

const ARCHIVED: Refusal = Refusal::ProjectArchived;
const PAUSED: Refusal = Refusal::Handoff(Blocked::Paused);

/// What the page sends back when the owner taps "Archive".
#[derive(Clone)]
struct Card {
    newest: i64,
    stops: Vec<(String, i64)>,
    open_tasks: i64,
    pull_requests: Vec<(String, i64)>,
    waited_for_by: Vec<String>,
}

impl Card {
    fn of(shown: &Archiving) -> Self {
        let runs = shown.running.iter();
        let requests = shown.pull_requests.iter();
        let waiters = shown.waited_for_by.iter();
        Self {
            newest: shown.newest,
            stops: runs
                .map(|one| (one.phase.clone(), one.generation))
                .collect(),
            open_tasks: shown.open_tasks,
            pull_requests: requests.map(|one| (one.task.clone(), one.number)).collect(),
            waited_for_by: waiters.map(|(id, _)| id.clone()).collect(),
        }
    }

    fn seen(&self) -> SeenArchiving<'_> {
        SeenArchiving {
            newest: self.newest,
            stops: &self.stops,
            open_tasks: self.open_tasks,
            pull_requests: &self.pull_requests,
            waited_for_by: &self.waited_for_by,
        }
    }
}

trait Archives {
    async fn card(&self) -> Result<Card>;
    async fn archive_as(&self, tap: Tap<'_>, card: &Card) -> Result<Tapped<Vec<Worker>>>;
    async fn archive(&self) -> Result<Vec<Worker>>;
    async fn bring_back(&self) -> Result<()>;
    /// The names of the listed projects, and of the ones that were archived.
    async fn lists(&self) -> Result<(usize, usize)>;
    /// Another project in the same Orchard. The cases go on with the first one.
    async fn elsewhere(&mut self) -> Result<String>;
    async fn in_project<T>(&mut self, project: &str, work: impl AsyncFn(&Desk) -> T) -> T;
    async fn all_stopped(&self) -> Result<()>;
    async fn sends(&self, task: &str) -> Result<(String, i64)>;
}

impl Archives for Desk {
    async fn card(&self) -> Result<Card> {
        Ok(Card::of(
            &self.store.archiving("home", &self.project).await?,
        ))
    }

    async fn archive_as(&self, tap: Tap<'_>, card: &Card) -> Result<Tapped<Vec<Worker>>> {
        self.store
            .archive_project(tap, &self.project, card.seen())
            .await
    }

    async fn archive(&self) -> Result<Vec<Worker>> {
        Ok(done(self.archive_as(tap(), &self.card().await?).await?))
    }

    async fn bring_back(&self) -> Result<()> {
        let archived = self.store.archived_projects("home").await?;
        let own = archived.iter().find(|one| one.id == self.project).unwrap();
        done(
            (self.store)
                .bring_project_back(tap(), &own.id, own.pause)
                .await?,
        );
        Ok(())
    }

    async fn lists(&self) -> Result<(usize, usize)> {
        let listed = self.store.projects("home").await?;
        Ok((
            listed.len(),
            self.store.archived_projects("home").await?.len(),
        ))
    }

    async fn elsewhere(&mut self) -> Result<String> {
        new_project(&self.store).await
    }

    async fn in_project<T>(&mut self, project: &str, work: impl AsyncFn(&Desk) -> T) -> T {
        let own = std::mem::replace(&mut self.project, project.to_owned());
        let made = work(self).await;
        self.project = own;
        made
    }

    /// The Host saw that no worker that was cut off is still there.
    async fn all_stopped(&self) -> Result<()> {
        let stopped = "UPDATE workers SET stopped=1 WHERE state<>'active'";
        sqlx::query(stopped).execute(&self.raw).await?;
        Ok(())
    }

    /// All of the task is accepted, and the owner sends it. It has not arrived yet.
    async fn sends(&self, task: &str) -> Result<(String, i64)> {
        let place = UpstreamView {
            host: "github.com".into(),
            repository: "tide/timer".into(),
            branch: "main".into(),
            opens: None,
        };
        let set = (self.store).set_upstream(tap(), &self.project, Some(&place), None);
        done(set.await?);
        let new = NewSending {
            result: self.accept_all(task).await?,
            host: "github.com".into(),
            repository: "tide/timer".into(),
            public: false,
            internal: false,
            base: "main".into(),
            branch: "orchard/x".into(),
            parent: "base".into(),
            files: "base".into(),
            author: "Kim <kim@example.com>".into(),
            title: "Alarms".into(),
            request_title: None,
            text: String::new(),
            credit: "Made with Orchard".into(),
            at: 1,
            commit: "sent".into(),
            onto: None,
            joined: None,
            stands_on: None,
            draft: false,
            chose: None,
            shown: None,
            opens: None,
            confirms: None,
            operation: String::new(),
        };
        let sending = done(self.store.send(tap(), task, &new, (None, None)).await?);
        Ok((sending.id, sending.tries))
    }
}

/// The one in the issue: two workers are at it, and it is brought back a day later.
#[tokio::test]
async fn an_archived_project_is_gone_until_it_is_brought_back_paused() -> Result<()> {
    let mut desk = Desk::open().await?;
    let other = desk.elsewhere().await?;
    let there = desk.in_project(&other, async |desk| desk.ready("Elsewhere").await);
    let there = there.await?;
    let (a, b) = (desk.ready("A").await?, desk.ready("B").await?);
    let first = done(desk.start(&a, 0).await?);
    let second = done(desk.start(&b, 0).await?);
    let waits = desk.ready("Approved").await?;
    done(desk.by_itself(&waits, &[0, 1]).await?);
    assert_eq!(desk.store.to_start("home").await?.len(), 1);
    // One of them saved something, and the other one has a question for the owner.
    let saving = Saving {
        after: 0,
        files: "half",
        note: "Half of it",
        handled: &[],
    };
    desk.store.lease(&first.worker, order().policy).await?;
    let saved = desk.store.save(&first.worker, saving).await?;
    assert_eq!(saved, Progress::Saved(1));

    let shown = desk.store.archiving("home", &desk.project).await?;
    assert_eq!((shown.running.len(), shown.open_tasks), (2, 3));
    assert!(shown.pull_requests.is_empty() && shown.waited_for_by.is_empty());
    let mut stopped = desk.archive().await?;
    stopped.sort_by(|a, b| a.phase.cmp(&b.phase));
    let mut both = vec![first.worker.clone(), second.worker.clone()];
    both.sort_by(|a, b| a.phase.cmp(&b.phase));
    assert_eq!(stopped, both);
    for worker in &both {
        (desk.store).end_run(worker, Ending::Lost, "", None).await?;
        desk.store.confirm_stopped(worker).await?;
    }

    for _ in 0..2 {
        assert_eq!(desk.lists().await?, (1, 1));
        let archived = desk.store.archived_projects("home").await?.remove(0);
        assert_eq!((&*archived.id, archived.open_tasks), (&*desk.project, 3));
        assert_eq!((&*archived.repo, &*archived.by), ("/repo", "drew"));
        let inbox = desk.store.inbox("home").await?;
        assert!(inbox.tasks.iter().all(|task| task.project == other));
        assert_eq!(inbox.paused, [""; 0]);
        assert!(desk.store.to_start("home").await?.is_empty());
        assert!(desk.store.leads_to_start("home").await?.is_empty());
        let phase = desk.phases(&waits).await?.remove(0).0;
        let start = (desk.store).start_approved("home", &phase, "base", order(), Some("drew"));
        assert_eq!(start.await?.err(), Some(PAUSED));
        // A link to one of its tasks still finds it, and says why nothing can be done there.
        assert!(desk.plan(&a).await?.archived);
        assert!(!desk.plan(&there).await?.archived);
        desk.restart().await?;
    }

    desk.bring_back().await?;
    assert_eq!(desk.lists().await?, (2, 0));
    let view = desk.store.projects("home").await?;
    let view = view.into_iter().find(|one| one.id == desk.project).unwrap();
    assert!(view.pause.now.is_some(), "it came back paused");
    assert!(desk.store.to_start("home").await?.is_empty());
    let held = (desk.store)
        .starts_when_it_goes_on("home", &desk.project)
        .await?;
    assert_eq!((held.len(), &held[0].task), (1, &waits));
    for task in [&a, &b] {
        assert_eq!(desk.phases(task).await?[0].1, Status::Stopped);
    }
    // The next worker goes on from what was saved.
    let again = done(desk.start(&a, 0).await?);
    assert_eq!((again.after, &*again.files), (1, "half"));

    let list = [(held[0].phase.clone(), held[0].approval)];
    let go_on = (desk.store).go_on(tap(), &desk.project, view.pause.number, &list);
    done(go_on.await?);
    assert_eq!(desk.store.to_start("home").await?.len(), 1);
    Ok(())
}

/// Every kind of thing that a tap can be about. That each tap names what it is about is for the
/// next case, and the whole program makes every tap in `what-is-told.rs`.
#[tokio::test]
async fn a_page_from_before_the_archive_changes_nothing() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let task = desk.ready("Alarms").await?;
    let phase = desk.phases(&task).await?.remove(0).0;
    let delivered = done(desk.start(&task, 0).await?);
    let result = desk.propose(&delivered).await?;
    let asks = desk.ready("Asks").await?;
    let question = desk.ask(&asks).await?;
    let dropped = desk.ready("Dropped").await?;
    desk.drop(&dropped).await?;
    let seen = desk.sees(&task).await?;
    done(
        (store)
            .pause(tap(), &desk.project, 0, Running::MayFinish)
            .await?,
    );
    let pause = PauseShown {
        number: desk.sees(&task).await?.number,
        ..seen
    };
    desk.archive().await?;

    let no = Tapped::Refused(ARCHIVED);
    assert_eq!(desk.decide(store, tap(), &result).await?, no);
    assert_eq!(
        store.revise(tap(), &task, "Another", 1).await?.err(),
        ARCHIVED
    );
    assert_eq!(store.take(tap(), &question, 1).await?, no);
    assert_eq!(store.choose_task(tap(), &asks, pause).await?, no);
    let held = store.hold_task(tap(), &asks, pause, &[], &[]).await?;
    assert_eq!(held, Tapped::Refused(ARCHIVED));
    let up = TakingUp {
        publication: 1,
        ..TakingUp::default()
    };
    assert_eq!(store.take_up(tap(), &dropped, up).await?, no);
    assert_eq!(desk.new_task("New", None).await?.err(), ARCHIVED);
    let go_on = store.go_on(tap(), &desk.project, pause.number, &[]);
    assert_eq!(go_on.await?, no);
    let lead = store.set_lead(tap(), &desk.project, Some("codex"), true, None, None);
    assert_eq!(lead.await?.err(), ARCHIVED);
    let agent = Agent {
        account: "codex".into(),
        asks: Asks::default(),
    };
    let limit = store.set_project_limit(
        tap(),
        &desk.project,
        orchard_store::ProjectLimit::Tasks,
        1,
        None,
    );
    assert_eq!(limit.await?.err(), ARCHIVED);
    let agent = store.choose_agent(tap(), &desk.project, Some(&agent), None);
    assert_eq!(agent.await?.err(), ARCHIVED);
    let start = (store)
        .start(tap(), &phase, "base", &[], &[], order())
        .await?;
    assert_eq!(start.err(), ARCHIVED);
    let to_the_worker = OwnWords::Note {
        phase: &phase,
        publication: 1,
    };
    for of in [OwnWords::Lead(&desk.project), to_the_worker] {
        let (message, was) = (1, "Loud");
        for says in [None, Some("Softer")] {
            let change = NewWords {
                of,
                message,
                was,
                says,
            };
            let changed = store.change_words(tap(), change).await?;
            assert_eq!(changed, no, "{change:?}");
        }
        let waiting = WaitingWords {
            of,
            message,
            was,
            generation: 1,
        };
        let now = Interrupting {
            policy: order().policy,
            signed_in: None,
        };
        let ended = store.interrupt_with_waiting(tap(), waiting, now).await?;
        assert_eq!(ended.err(), ARCHIVED, "{waiting:?}");
    }

    // What was delivered in time is there, and waits for the owner again.
    desk.bring_back().await?;
    let inbox = store.inbox("home").await?;
    let found = inbox.tasks.iter().find(|one| one.id == task).unwrap();
    assert_eq!(found.phases[0].status, Status::Result);
    done(desk.decide(store, tap(), &result).await?);
    Ok(())
}

fn opened() -> SendingState {
    SendingState::Opened {
        number: 7,
        as_sent: true,
        stood: Stood::Open,
        merged_as: None,
        draft: false,
        by_us: true,
        created: false,
    }
}

trait Why {
    fn err(self) -> Refusal;
}

impl<T: std::fmt::Debug> Why for Tapped<T> {
    fn err(self) -> Refusal {
        match self {
            Tapped::Refused(why) => why,
            other => panic!("{other:?}"),
        }
    }
}

/// The taps that an archived project does not refuse, and why.
const STILL: &[(&str, &str)] = &[
    (
        "add_project",
        "both ways of creating a project touch no existing project",
    ),
    ("bring_project_back", "ends it"),
    ("delete_project", "only an archived one can be deleted"),
    ("stop", "a worker can be stopped at any time"),
    ("decline_proposal", "asks after its project, see below"),
    ("accept_proposal", "asks after its project, see below"),
    ("let_draft", "about a connected tool"),
    (
        "draft_tap",
        "a text for the owner, which can become a task elsewhere",
    ),
    ("allow_reader", "about a connected tool"),
    ("take_back_reader", "about a connected tool"),
    ("start_thread", "a thread belongs to no project"),
    ("tell_thread", "a thread belongs to no project"),
    (
        "change_words",
        "in a thread. For the others, see the case before",
    ),
    (
        "interrupt_with_waiting",
        "in a thread. For the others, see the case before",
    ),
    ("put_away", "a thread belongs to no project"),
    ("acted_before", "an artifact can belong to several projects"),
    ("begin_action", "an artifact can belong to several projects"),
    (
        "settle_action",
        "an artifact can belong to several projects",
    ),
    (
        "decline_action",
        "an artifact can belong to several projects",
    ),
    ("sort_home", "about Home"),
    ("look_at_answers", "decides nothing"),
    (
        "decide_budget",
        "about an account, for `set_budget` and `allow`. What may start then leaves out an archived \
         project, see below",
    ),
    ("set_favorite", "about an account"),
    ("set_balanced", "about an account"),
    (
        "allow_earlier",
        "one answer can cover several projects and checks each task again, skipping archived ones",
    ),
    ("agree_to_kind", "about an artifact type"),
    ("take_back_kind", "about an artifact type"),
    ("set_override", "about an artifact type"),
    ("choose_person", "about an artifact type"),
    (
        "confirm_place",
        "an artifact can belong to several projects",
    ),
    (
        "say_yes_after_draft",
        "an artifact can belong to several projects, and it asks whether one is there still",
    ),
    (
        "saved_workflow",
        "only reads a receipt, while a new project copy checks its project",
    ),
    ("hold_merge", "only stops a merge"),
    ("end_hold", "starts nothing"),
    ("set_starts", "about an account"),
    ("choose_at_limit", "about an account"),
    ("set_keeps", "about an account"),
    (
        "tap_rollout",
        "off is possible at any time, and nothing goes up, see `open-step-by-step`",
    ),
    (
        "tap_flag_end",
        "asks after its project, see `end-of-a-flag`",
    ),
];

/// Whoever adds a tap says what it touches. If that is no project, it needs a reason here.
#[test]
fn only_what_is_about_no_project_is_not_refused() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
    let mut free = BTreeSet::new();
    for file in std::fs::read_dir(folder).unwrap() {
        let path = file.unwrap().path();
        // Accounts and plugins are not part of a project.
        if path.ends_with("plugins.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        for method in text.split(" async fn ").skip(1) {
            // Where the owner wrote words says what these touch, and in a thread that is no project.
            if method.contains("Touches::NoWork)") || method.contains("of.touches()") {
                let name = method.split(['(', '<']).next().unwrap();
                free.insert(name.to_owned());
            }
        }
    }
    let known: BTreeSet<_> = STILL.iter().map(|(name, _)| (*name).to_owned()).collect();
    assert_eq!(free, known);
}

/// Allowing an account without a limit starts what only its budget held, in every project but an archived
/// one. The page does not name that, and a tap from before changes nothing.
#[tokio::test]
async fn allowing_an_account_names_nothing_of_an_archived_project() -> Result<()> {
    let mut desk = Desk::open().await?;
    done((desk.store.set_balanced(tap(), "codex", true, false)).await?);
    let none = (desk.store).set_budget(tap(), "codex", Budget::NotSet, Budget::NoLimit);
    done(none.await?);
    let approved = async |desk: &Desk| -> Result<String> {
        let task = desk.ready("Alarms").await?;
        done(desk.by_itself(&task, &[0]).await?);
        Ok(desk.phases(&task).await?.remove(0).0)
    };
    approved(&desk).await?;
    let other = desk.elsewhere().await?;
    let stays = desk.in_project(&other, approved).await?;
    let named = async |store: &Store| -> Result<Vec<_>> {
        let all = store.starts_when_allowed("home", "codex").await?;
        Ok(all
            .into_iter()
            .map(|one| (one.phase, one.approval))
            .collect())
    };
    let both = named(&desk.store).await?;
    assert_eq!(both.len(), 2, "{both:?}");
    desk.archive().await?;
    let left = named(&desk.store).await?;
    assert!(
        matches!(&*left, [(phase, _)] if *phase == stays),
        "{left:?}"
    );
    let allows = |starts| Allows {
        starts,
        goes_on: &[],
        later: true,
    };
    let old = (desk.store).allow(tap(), "codex", Budget::NotSet, allows(&both), &|| 1);
    assert_eq!(old.await?, Tapped::Refused(Refusal::Outdated));
    done(
        (desk
            .store
            .allow(tap(), "codex", Budget::NotSet, allows(&left), &|| 1))
        .await?,
    );
    Ok(())
}

#[tokio::test]
async fn a_card_that_is_out_of_date_archives_nothing() -> Result<()> {
    let mut desk = Desk::open().await?;
    let sent = desk.ready("Sent").await?;
    let on = desk.sends(&sent).await?;
    let opened = opened();
    let there = There {
        branch: Some(true),
        request: Some(true),
    };
    (desk.store)
        .sent("home", (&on.0, on.1), &opened, there)
        .await?;
    let own = desk.ready("Alarms").await?;
    let other = desk.elsewhere().await?;
    let waits = [self::on(&own)];
    let waiter = desk.in_project(&other, async |desk| {
        let waiter = desk.ready("Waits").await?;
        done(
            desk.store
                .set_plan(tap(), &waiter, plan(0, &waits))
                .await?
                .unwrap(),
        );
        Ok::<_, sqlx::Error>(waiter)
    });
    let waiter = waiter.await?;
    let before = desk.card().await?;
    let worker = done(desk.start(&own, 0).await?).worker;
    assert_eq!(
        desk.archive_as(tap(), &before).await?,
        Tapped::Refused(Refusal::Outdated)
    );
    assert_eq!(desk.phases(&own).await?[0].1, Status::Working);
    let card = desk.card().await?;
    assert_eq!(card.stops, [(worker.phase.clone(), worker.generation)]);
    assert_eq!(card.pull_requests, [(sent.clone(), 7)]);
    assert_eq!(card.waited_for_by, std::slice::from_ref(&waiter));

    type Change = fn(&mut Card);
    let changes: [(&str, Change); 5] = [
        ("newest", |card| card.newest += 1),
        ("stops", |card| card.stops.clear()),
        ("open tasks", |card| card.open_tasks += 1),
        ("pull requests", |card| card.pull_requests[0].1 = 8),
        ("waiters", |card| card.waited_for_by.clear()),
    ];
    for (what, change) in changes {
        let mut old = card.clone();
        change(&mut old);
        let said = desk.archive_as(tap(), &old).await?;
        assert_eq!(said, Tapped::Refused(Refusal::Outdated), "{what}");
        assert_eq!(desk.lists().await?, (2, 0), "{what}");
        assert_eq!(desk.phases(&own).await?[0].1, Status::Working, "{what}");
    }
    // A worker that ended by itself since is no reason to ask again.
    let mut ended = card.clone();
    ended.stops.push(("p999".into(), 1));
    let stopped = done(desk.archive_as(tap(), &ended).await?);
    assert_eq!(stopped, [worker]);

    // The one that waits goes on waiting, says why, and the owner can take the wait away.
    let plan_now = desk.plan(&waiter).await?;
    let says = format!("{:?}", plan_now.waits);
    assert!(says.contains("“Alarms” is archived."), "{says}");
    let free = plan(plan_now.version, &[]);
    done(desk.store.set_plan(tap(), &waiter, free).await?.unwrap());
    // GitHub is asked about the pull request again once the project is back.
    desk.bring_back().await?;
    assert_eq!(
        (desk.store)
            .open_sendings("home", &desk.project)
            .await?
            .len(),
        1
    );
    Ok(())
}

#[tokio::test]
async fn half_a_pull_request_is_finished_or_left_first() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("Alarms").await?;
    let on = desk.sends(&task).await?;
    let request = |sending| orchard_store::UnfinishedRequest {
        task: task.clone(),
        title: "Alarms".into(),
        id: on.0.clone(),
        tries: on.1,
        sending,
    };
    let refused = |sending| {
        Tapped::Refused(Refusal::ArchiveBlocked {
            half_sent: vec![request(sending)],
            flags: Vec::new(),
        })
    };
    assert_eq!(
        desk.archive_as(tap(), &desk.card().await?).await?,
        refused(true)
    );
    let half = SendingState::Half {
        why: "GitHub did not answer.".into(),
        seen: String::new(),
    };
    let there = There {
        branch: Some(true),
        request: Some(false),
    };
    (desk.store)
        .sent("home", (&on.0, on.1), &half, there)
        .await?;
    let shown = desk.store.archiving("home", &desk.project).await?;
    assert_eq!(shown.half_sent, [request(false)]);
    assert_eq!(
        desk.archive_as(tap(), &desk.card().await?).await?,
        refused(false)
    );
    assert_eq!(desk.lists().await?, (1, 0));

    let was = desk.store.half_sendings("home").await?.remove(0).1;
    let leave = (desk.store).leave_sending(tap(), &task, (&on.0, on.1), Some(&was));
    done(leave.await?);
    desk.archive().await?;
    assert_eq!(desk.lists().await?, (0, 1));
    Ok(())
}

/// The run takes a moment to end. What it calls meanwhile changes nothing, and what it saved stays.
#[tokio::test]
async fn a_worker_and_a_lead_that_are_cut_off_add_nothing_more() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    done(store.set_balanced(tap(), "codex", true, false).await?);
    let lead = store.set_lead(tap(), &desk.project, Some("codex"), true, None, None);
    done(lead.await?);
    let asks = desk.ready("Asks").await?;
    let question = desk.ask(&asks).await?;
    let order = order();
    let lead = store.start_lead("home", &desk.project, "base", order.policy, order.reach);
    let orchard_store::LeadStarted::New(lead) = lead.await? else {
        panic!("no Lead")
    };
    let lead = lead.worker;
    store.lease(&lead, order.policy).await?;
    let task = desk.ready("Alarms").await?;
    let handed = done(desk.start(&task, 0).await?);
    store.lease(&handed.worker, order.policy).await?;
    let saving = |after| Saving {
        after,
        files: "half",
        note: "Half of it",
        handled: &[],
    };
    let saved = store.save(&handed.worker, saving(0)).await?;
    assert_eq!(saved, Progress::Saved(1));

    let mut stopped = desk.archive().await?;
    stopped.sort_by(|a, b| a.phase.cmp(&b.phase));
    assert!(stopped.contains(&lead) && stopped.contains(&handed.worker));
    let late = store
        .finish(&handed.worker, saving(1), "Done", &[], None)
        .await?;
    assert!(matches!(late, Finished::NotSaved(_)), "{late:?}");
    let late = store.save(&handed.worker, saving(1)).await?;
    assert!(!matches!(late, Progress::Saved(_)), "{late:?}");
    assert_eq!(store.lease(&lead, order.policy).await?, None);
    let up = store.pass_up(&lead, &question, 1, "Both fit", None).await?;
    assert!(!matches!(up, orchard_store::Moved::Done(_)), "{up:?}");
    let view = store.task("home", &task).await?.unwrap();
    assert_eq!(view.phases[0].save.as_ref().unwrap().number, 1);
    // No Lead comes for the question, so it is with the owner once the project is back.
    let asked = store.request("home", &question).await?.unwrap();
    let because = Skip::Paused.words();
    assert_eq!(
        (asked.with_lead, asked.owner_because.as_deref()),
        (false, Some(because))
    );
    let none = store.start_lead("home", &desk.project, "base", order.policy, order.reach);
    assert!(!matches!(none.await?, orchard_store::LeadStarted::New(_)));
    Ok(())
}

/// A connected tool does not see the project, so it cannot leave anything for it. What it left
/// before waits for the owner.
#[tokio::test]
async fn a_connected_tool_leaves_nothing_for_an_archived_project() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let token = &*"t".repeat(64);
    let reader = done(store.allow_reader(tap(), "Claude Code", token).await?);
    done(store.let_draft(tap(), &reader, true, 0).await?);
    let new = NewDraft {
        project: &desk.project,
        title: "Bells",
        outcome: "They ring.",
        design: "",
    };
    let left = store.leave_draft("home", token, "a", new).await?;
    assert!(matches!(left, Left::Here { .. }), "{left:?}");
    desk.archive().await?;
    let left = store.leave_draft("home", token, "b", new).await?;
    assert_eq!(left, Left::NoProject);
    assert_eq!(store.drafts("home").await?.len(), 1);
    Ok(())
}

/// An Orchard from before knows no archived projects. It shows this one paused, and once the owner
/// lets it go on there, it is simply back. Otherwise something hidden would run.
#[tokio::test]
async fn a_pause_that_an_older_orchard_ends_brings_the_project_back() -> Result<()> {
    let mut desk = Desk::open().await?;
    let task = desk.ready("Approved").await?;
    done(desk.by_itself(&task, &[0]).await?);
    desk.archive().await?;
    let older = "UPDATE pauses SET ended_at=at+1, ended_by='drew' WHERE ended_at IS NULL";
    sqlx::raw_sql(older).execute(&desk.raw).await?;
    desk.restart().await?;
    assert_eq!(desk.lists().await?, (1, 0));
    assert_eq!(desk.store.to_start("home").await?.len(), 1);
    // The next one is another one.
    desk.archive().await?;
    assert_eq!(desk.lists().await?, (0, 1));
    Ok(())
}

/// A project that was paused before, with a task that the owner let go on in that pause.
#[tokio::test]
async fn a_task_that_went_on_in_an_earlier_pause_is_held_too() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("Chosen").await?;
    done(desk.by_itself(&task, &[0]).await?);
    done(
        (desk.store)
            .pause(tap(), &desk.project, 0, Running::MayFinish)
            .await?,
    );
    let shown = desk.sees(&task).await?;
    done(desk.store.choose_task(tap(), &task, shown).await?);
    assert_eq!(desk.store.to_start("home").await?.len(), 1);
    desk.archive().await?;
    assert!(desk.store.to_start("home").await?.is_empty());
    desk.bring_back().await?;
    assert!(desk.store.to_start("home").await?.is_empty());
    Ok(())
}

/// The page can send a tap twice, and one that is old names one from before.
#[tokio::test]
async fn bringing_back_is_for_the_archive_on_screen() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let card = desk.card().await?;
    let twice = named("archive");
    done(desk.archive_as(twice, &card).await?);
    let again = desk.archive_as(twice, &card).await?;
    assert!(!matches!(again, Tapped::Done(_)), "{again:?}");
    assert_eq!(desk.lists().await?, (0, 1));
    let first = store.archived_projects("home").await?.remove(0).pause;
    let back = named("back");
    done(store.bring_project_back(back, &desk.project, first).await?);
    let again = store.bring_project_back(back, &desk.project, first).await?;
    assert_eq!(again, Tapped::Repeat(desk.project.clone()));
    desk.archive().await?;
    let old = store
        .bring_project_back(tap(), &desk.project, first)
        .await?;
    assert_eq!(old, Tapped::Refused(Refusal::Outdated));
    assert_eq!(desk.lists().await?, (0, 1));
    Ok(())
}

#[tokio::test]
async fn a_crash_while_archiving_leaves_all_or_nothing() -> Result<()> {
    let (mut before, mut cuts) = (0, 0);
    loop {
        let mut desk = Desk::open().await?;
        let task = desk.ready("Works").await?;
        let worker = done(desk.start(&task, 0).await?).worker;
        let card = desk.card().await?;
        let whole = cut_short(cuts, desk.archive_as(named("archive"), &card)).await;
        // Another connection sees what a new Host would.
        let next = Store::open(&desk.file).await?;
        std::mem::replace(&mut desk.store, next).close().await;
        let archived = desk.lists().await? == (0, 1);
        let works = desk.phases(&task).await?[0].1 == Status::Working;
        let paused = "SELECT count(*) FROM pauses";
        let paused: i64 = sqlx::query_scalar(paused).fetch_one(&desk.raw).await?;
        assert_eq!((works, paused == 0), (!archived, !archived), "after {cuts}");
        if let Some(whole) = whole {
            assert_eq!(done(whole?), [worker]);
            break;
        }
        before += usize::from(!archived);
        cuts += 1;
    }
    assert!(before > 0);
    Ok(())
}

/// Number 40 had no archives.
#[tokio::test]
async fn data_of_number_40_can_be_archived() -> Result<()> {
    let mut desk = Desk::open().await?;
    let before = "DROP VIEW archived_projects; DROP TABLE archives; PRAGMA user_version = 40;";
    sqlx::raw_sql(before).execute(&desk.raw).await?;
    desk.restart().await?;
    let version = sqlx::query_scalar("PRAGMA user_version");
    let version: i64 = version.fetch_one(&desk.raw).await?;
    assert!(version > 40, "an Orchard of number 40 would show it");
    desk.archive().await?;
    assert_eq!(desk.lists().await?, (0, 1));
    Ok(())
}

/// Every row of every table, as text. Only a few numbers are left out, which name nothing.
async fn rows(desk: &Desk) -> Result<Vec<String>> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type='table' AND name NOT IN ('changes', 'commands')",
    )
    .fetch_all(&desk.raw)
    .await?;
    let mut all = Vec::new();
    for table in tables {
        let columns: Vec<String> = sqlx::query_scalar(&format!(
            "SELECT 'quote(\"'||name||'\")' FROM pragma_table_info('{table}')"
        ))
        .fetch_all(&desk.raw)
        .await?;
        let columns = columns.join("||' '||");
        let found = format!("SELECT '{table} '||{columns} FROM \"{table}\"");
        all.extend(sqlx::query_scalar(&found).fetch_all(&desk.raw).await?);
    }
    Ok(all)
}

/// The tap that began a project has the owner's words in it, and they go with the project too.
#[tokio::test]
async fn a_deleted_project_takes_along_what_the_owner_said_when_it_began() -> Result<()> {
    let mut desk = Desk::open().await?;
    let secret = Aim {
        name: "Secret nights",
        goal: "Secret goal",
        reached_when: "",
        wanted_by: None,
    };
    for (id, aim) in [("plain", None), ("reached", Some(secret))] {
        let begin = || Begin {
            place: In::New {
                project: NewProject {
                    name: "Secret kitchen",
                    repo: "/code/kitchen",
                    git: "/code/kitchen/.git",
                    base: "main",
                    checks: &[],
                    how_to_try: None,
                },
                folder: "/code/kitchen",
            },
            word: Word {
                aim,
                ..Word::from("Secret words")
            },
            base: "base",
            order: order(),
        };
        let begun = done(desk.store.begin_with_lead(named(id), begin()).await?);
        let Tapped::Repeat(made) = desk.store.begin_with_lead(named(id), begin()).await? else {
            panic!("the same tap made it twice");
        };
        let found = desk.store.begun("home", made).await?;
        assert_eq!(found, (begun.project.clone(), begun.initiative.clone()));
        assert_eq!(begun.initiative.is_some(), aim.is_some());

        desk.in_project(&begun.project, async |desk| desk.archive().await)
            .await?;
        desk.all_stopped().await?;
        let shown = desk.store.archived_projects("home").await?.remove(0);
        let delete = (desk.store).delete_project(
            tap(),
            &shown.id,
            shown.pause,
            &shown.name,
            0,
            Default::default(),
        );
        done(delete.await?);
        let taps: Vec<String> = sqlx::query_scalar("SELECT what FROM commands")
            .fetch_all(&desk.raw)
            .await?;
        assert!(!taps.iter().any(|what| what.contains("Secret")), "{taps:?}");
        // The ID stays, so that a late tap begins nothing anew.
        let late = desk.store.begin_with_lead(named(id), begin()).await?;
        assert_eq!(late, Tapped::Refused(Refusal::Conflict));
    }
    Ok(())
}

/// The owner deletes an archived project by its name. Nothing of another one goes with it.
#[tokio::test]
async fn a_deleted_project_leaves_nothing_and_takes_nothing_else_along() -> Result<()> {
    let mut desk = Desk::open().await?;
    let other = desk.elsewhere().await?;
    let there = desk.in_project(&other, async |desk| {
        let task = desk.ready("Elsewhere").await?;
        desk.accept(&task, 0).await?;
        Ok::<_, sqlx::Error>(task)
    });
    let there = there.await?;
    let before = rows(&desk).await?;
    let private = orchard_store::NewWorkflowVersion {
        workflow: "engineering/build-a-change",
        project: Some(&desk.project),
        base: None,
        source: "pack",
        snapshot: r#"{"purpose":"Secret instruction"}"#,
    };
    done(desk.store.save_workflow(tap(), "copy", private).await?);
    let task = desk.ready("Secret alarms").await?;
    desk.accept(&task, 0).await?;
    done(desk.by_itself(&task, &[1]).await?);
    let asks = desk.ready("Secret question").await?;
    desk.ask(&asks).await?;
    let works = desk.ready("Secret work").await?;
    done(desk.start(&works, 0).await?);
    // What the owner says goes to the worker as a message that knows only the ID of its phase.
    let phase = desk.phases(&asks).await?[0].0.clone();
    let receiver = Receiver {
        generation: 1,
        working: false,
        outdates: None,
    };
    let note = desk.store.note(tap(), &phase, "Secret words", 1, receiver);
    done(note.await?);
    // These taps know only the ID of what they were about, or the number of a list.
    let sends = desk.ready("Secret sending").await?;
    let (sending, tries) = desk.sends(&sends).await?;
    let opened = opened();
    let there_now = There {
        branch: Some(true),
        request: Some(true),
    };
    (desk.store)
        .sent("home", (&sending, tries), &opened, there_now)
        .await?;
    let run = desk.phases(&works).await?[0].0.clone();
    let lists: Vec<i64> = sqlx::query_scalar(
        r#"INSERT INTO proposals(space,project,phase,generation,call,account,list,workflows,checks)
        SELECT 'home',?,phase,generation,n.value,account,
            '{"why":"","tasks":[]}','{}','[]'
        FROM runs, json_each('[1,2,3]') n WHERE phase=? RETURNING number"#,
    )
    .bind(&desk.project)
    .bind(&run)
    .fetch_all(&desk.raw)
    .await?;
    for (list, what) in [
        (lists[0], r#"["accept list",1,{"Secret line":"codex"}]"#),
        (
            lists[1],
            r#"["[\"accept list\",2,{\"Secret line\":1}]",{}]"#,
        ),
        (lists[2], r#"["decline list","Secret line"]"#),
        // The same number is somebody else's ID.
        (lists[0], r#"["sort","Another list"]"#),
    ] {
        sqlx::query(
            "INSERT INTO commands(space,request,owner,what,about)
            VALUES ('home',lower(hex(randomblob(16))),'drew',?,?)",
        )
        .bind(what)
        .bind(list.to_string())
        .execute(&desk.raw)
        .await?;
    }
    let acts = outside::letter("secret", &works);
    let acts = outside::link(&desk.store, "home", acts).await?;
    sqlx::query(
        "INSERT INTO artifact_actions(space,id,artifact,action,input,version,digest,words,state,by,
            task,why,at)
        VALUES ('home','act',?,'send','{}','1','d','{}','declined','owner',NULL,NULL,1)",
    )
    .bind(&acts.artifact)
    .execute(&desk.raw)
    .await?;
    sqlx::query(
        r#"INSERT INTO commands(space,request,owner,what,about)
        VALUES ('home','of-act','drew','["do","Secret mail"]','act')"#,
    )
    .execute(&desk.raw)
    .await?;
    let own = desk.project.clone();
    let delete = async |store: &Store, pause: i64, name: &str| {
        let delete = store.delete_project(tap(), &own, pause, name, 0, Default::default());
        delete.await
    };

    // One that is in the list is not archived, whatever was typed.
    let name = desk.store.projects("home").await?[0].name.clone();
    let no = Tapped::Refused(Refusal::Outdated);
    assert_eq!(delete(&desk.store, 1, &name).await?, no);
    desk.archive().await?;
    let shown = desk.store.archived_projects("home").await?.remove(0);
    assert_eq!((shown.tasks, &*shown.name), (4, &*name));
    assert_eq!(delete(&desk.store, shown.pause + 1, &name).await?, no);
    assert_eq!(delete(&desk.store, shown.pause, "Another").await?, no);

    // A worker that was cut off a moment ago can still write.
    let runs = Tapped::Refused(Refusal::StillRuns);
    assert_eq!(delete(&desk.store, shown.pause, &name).await?, runs);
    desk.all_stopped().await?;

    // Nothing starts because what it waited for is gone, also not after its own project comes back.
    let waits = [self::on(&task)];
    let set = desk.store.set_plan(tap(), &there, plan(0, &waits)).await?;
    done(set.unwrap());
    let waited = Tapped::Refused(Refusal::WaitedFor("Elsewhere".into()));
    assert_eq!(delete(&desk.store, shown.pause, &name).await?, waited);
    desk.in_project(&other, async |desk| desk.archive().await)
        .await?;
    assert_eq!(delete(&desk.store, shown.pause, &name).await?, waited);
    desk.in_project(&other, async |desk| desk.bring_back().await)
        .await?;
    let version = desk.plan(&there).await?.version;
    let set = desk
        .store
        .set_plan(tap(), &there, plan(version, &[]))
        .await?;
    done(set.unwrap());

    done(delete(&desk.store, shown.pause, &name).await?);
    assert_eq!(
        delete(&desk.store, shown.pause, &name).await?,
        Tapped::Refused(Refusal::Missing)
    );
    assert_eq!(desk.lists().await?, (1, 0));
    let left = desk.store.deletions("home").await?;
    assert_eq!(
        (&*left[0].project, left[0].runs.len()),
        (&*own, 3 + PHASES.len())
    );
    desk.store.deleted("home", &own).await?;
    let after = rows(&desk).await?;
    for word in ["Secret", &format!("'{own}'"), &format!("'{task}'")] {
        let named: Vec<_> = after.iter().filter(|row| row.contains(word)).collect();
        assert!(named.is_empty(), "{word} in {named:#?}");
    }
    let taps: Vec<String> = sqlx::query_scalar("SELECT what FROM commands")
        .fetch_all(&desk.raw)
        .await?;
    for word in ["Secret", "Kim <kim@example.com>"] {
        assert!(!taps.iter().any(|what| what.contains(word)), "{word}");
    }
    assert!(taps.iter().any(|what| what.contains("Another list")));
    // The other one has everything that it had, apart from what goes up with each change.
    let moves = [
        "ids",
        "clock",
        "sqlite_sequence",
        "plans",
        "pauses",
        "archives",
        "workers",
        "projects",
    ];
    for row in before {
        if row.contains(&format!("'{own}'"))
            || moves.iter().any(|t| row.starts_with(&format!("{t} ")))
        {
            continue;
        }
        assert!(after.contains(&row), "{row} is gone");
    }
    let broken: Vec<(String, Option<i64>, String, i64)> =
        sqlx::query_as("PRAGMA foreign_key_check")
            .fetch_all(&desk.raw)
            .await?;
    assert_eq!(broken, []);
    Ok(())
}

/// What another project has stays there: an artifact of both with what was done to it, or a rule would
/// do it once more, and a review that follows one from here.
#[tokio::test]
async fn what_two_projects_share_stays_with_the_other_one() -> Result<()> {
    let mut desk = Desk::open().await?;
    let own = desk.ready("Own").await?;
    let shared = outside::letter("shared", &own);
    let ids = outside::link(&desk.store, "home", shared).await?;
    let project = desk.elsewhere().await?;
    let words = r#"{"title":"Send it","changes":"Secret words","protects":"","risk":null,
        "acts_as":null,"seen_by_others":true,"can_be_undone":false}"#;
    let made = desk.in_project(&project, async |desk| {
        let task = desk.ready("There").await?;
        desk.accept(&task, 0).await?;
        for (reviewed, follows) in [(&task, None), (&own, Some(&task))] {
            sqlx::query(
                "INSERT INTO reviews(space,task,host,scope,name,version,base,read_at,whose,follows)
                VALUES ('home',?,'github.com','tide/timer','1','v','b',1,'place',?)",
            )
            .bind(reviewed)
            .bind(follows)
            .execute(&desk.raw)
            .await?;
        }
        outside::link(&desk.store, "home", outside::letter("shared", &task)).await?;
        outside::link(&desk.store, "home", outside::letter("only there", &task)).await?;
        sqlx::query(
            "INSERT INTO artifact_actions(space,id,artifact,action,input,version,digest,words,state,by,
                task,why,at)
            SELECT 'home','act',?1,'send','{}','1','d',?2,'asks','agent',?3,'Secret words',1
            UNION ALL SELECT 'home','tap',id,'send','{}','1','d',?2,'declined','owner',NULL,NULL,1
            FROM artifacts WHERE theirs='only there'",
        )
        .bind(&ids.artifact)
        .bind(words)
        .bind(&task)
        .execute(&desk.raw)
        .await?;
        desk.archive().await?;
        desk.all_stopped().await?;
        Ok::<_, sqlx::Error>(desk.phases(&task).await?.remove(0).0)
    });
    let phase = made.await?;
    let shown = desk.store.archived_projects("home").await?.remove(0);
    let delete = async |ending: &[String]| {
        let delete = (desk.store).delete_project(
            tap(),
            &project,
            shown.pause,
            &shown.name,
            0,
            orchard_store::Deleting {
                ending,
                ..Default::default()
            },
        );
        delete.await
    };
    // Something of it still goes on: an action outside, also one that the owner tapped without a task,
    // or a run whose folders are put in order.
    let act = async |id: &str, state: &str| {
        let set = "UPDATE artifact_actions SET state=?,operation=id,decided_by='drew' WHERE id=?";
        sqlx::query(set)
            .bind(state)
            .bind(id)
            .execute(&desk.raw)
            .await
    };
    let still = Tapped::Refused(Refusal::StillRuns);
    for (id, before) in [("act", "asks"), ("tap", "declined")] {
        act(id, "running").await?;
        assert_eq!(delete(&[]).await?, still, "{id}");
        act(id, before).await?;
    }
    assert_eq!(delete(std::slice::from_ref(&phase)).await?, still);
    done(delete(&[]).await?);
    let left: Vec<String> = sqlx::query_scalar("SELECT theirs FROM artifacts")
        .fetch_all(&desk.raw)
        .await?;
    assert_eq!(left, ["shared"]);
    // Nobody can say yes to its draft any more, and the agents of the other project never read it.
    let kept = desk
        .store
        .artifact("home", &ids.artifact)
        .await?
        .unwrap()
        .actions;
    let [one] = &*kept else { panic!("{kept:?}") };
    assert_eq!((&one.task, &one.why), (&None, &None));
    assert_eq!(one.state, ActionState::Outdated);
    assert_eq!(one.for_task.as_ref(), Some(&own));
    assert!(!one.is_for(&own));
    // Nor do they get what it made, if its answer comes only now.
    act("act", "unsure").await?;
    let made = MadeArtifact {
        direct: true,
        theirs: "late",
        place: None,
        title: "Late",
        link: None,
    };
    let end = ActionEnd {
        state: ActionState::Did,
        says: "",
        version: None,
        entry: None,
        made: Some(made),
    };
    assert!(desk.store.end_action("home", "act", end, 2).await?);
    let links: i64 = sqlx::query_scalar("SELECT count(*) FROM artifact_links WHERE task=?")
        .bind(&own)
        .fetch_one(&desk.raw)
        .await?;
    assert_eq!(links, 1);
    let review: Vec<(String, Option<String>)> = sqlx::query_as("SELECT task, follows FROM reviews")
        .fetch_all(&desk.raw)
        .await?;
    assert_eq!(review, [(own, None)]);
    whole(&desk.file).await?;
    Ok(())
}

/// The owner reads how many tasks have work of which Orchard's copy is the only one, and says yes to that.
#[tokio::test]
async fn work_that_only_orchard_has_is_counted_before_it_is_deleted() -> Result<()> {
    let desk = Desk::open().await?;
    let mut all = Vec::new();
    for title in ["Given", "Aside", "Kept", "Read"] {
        let task = desk.ready(title).await?;
        let handed = done(desk.start(&task, 0).await?);
        let result = desk.finish(&handed).await?;
        all.push((handed.worker, result));
    }
    desk.archive().await?;
    desk.all_stopped().await?;
    let shown = async || {
        let all = desk.store.archived_projects("home").await?;
        Ok::<_, sqlx::Error>(all.into_iter().next().unwrap())
    };
    let on_branches = BTreeSet::from([String::from("own")]);
    let counts = async |n: i64| {
        let now = shown().await?.only_here(&on_branches);
        assert_eq!(now, n);
        Ok::<_, sqlx::Error>(())
    };
    // Nobody changed anything yet.
    counts(0).await?;
    let [(given, result), (aside, _), (kept, _), (read, _)] = &*all else {
        panic!("{all:?}")
    };
    let work = "UPDATE saves SET files='own' WHERE phase=?";
    // A phase that only reads has no work, whatever its save says.
    for change in ["UPDATE phases SET read_only=1 WHERE id=?", work] {
        sqlx::query(change)
            .bind(&read.phase)
            .execute(&desk.raw)
            .await?;
    }
    counts(0).await?;
    sqlx::query(work)
        .bind(&given.phase)
        .execute(&desk.raw)
        .await?;
    sqlx::query("UPDATE results SET files='own' WHERE id=?")
        .bind(result)
        .execute(&desk.raw)
        .await?;
    // Accepted, but it did not get to the repository.
    counts(1).await?;
    let store = &desk.store;
    (store.record_given("home", result, "alarms", Given::Failed("It is locked."))).await?;
    counts(1).await?;
    (store.record_given("home", result, "alarms", Given::There)).await?;
    counts(0).await?;
    let delivered = shown().await?;
    assert_eq!(delivered.delivered(), BTreeSet::from(["own"]));
    assert_eq!(delivered.only_here(&BTreeSet::new()), 1);
    assert_eq!(delivered.only_here(&BTreeSet::from(["other".into()])), 1);
    let edits = SetAside {
        reference: "refs/aside".into(),
        files: 2,
    };
    // Its worker went on after the result that arrived, and nobody else has that.
    assert!(store.set_aside(given, Some(&edits)).await?);
    counts(1).await?;
    assert!(store.set_aside(aside, Some(&edits)).await?);
    counts(2).await?;
    let on_screen = shown().await?;
    assert!(store.record_kept(kept).await?);
    counts(3).await?;
    let delete = async |lost: i64| {
        let (project, pause, name) = (&on_screen.id, on_screen.pause, &on_screen.name);
        let deleting = orchard_store::Deleting {
            on_branches: on_branches.clone(),
            ending: &[],
        };
        let delete = store.delete_project(tap(), project, pause, name, lost, deleting);
        delete.await
    };
    let no = Tapped::Refused(Refusal::Outdated);
    assert_eq!(delete(on_screen.only_here(&on_branches)).await?, no);
    done(delete(3).await?);
    Ok(())
}

/// The Host keeps what a worker left once that stopped. Until it did, such as on a full disk, nobody can
/// tell the owner what they lose.
#[tokio::test]
async fn nothing_is_deleted_before_the_edits_of_a_stopped_worker_are_kept() -> Result<()> {
    let desk = Desk::open().await?;
    let store = &desk.store;
    let task = desk.ready("Alarms").await?;
    let worker = done(desk.start(&task, 0).await?).worker;
    let process = Process {
        group: 7,
        started: "23:01".into(),
    };
    assert!(store.record_process(&worker, &process).await?);
    desk.archive().await?;
    let shown = store.archived_projects("home").await?.remove(0);
    let delete = async || {
        let delete = store.delete_project(
            tap(),
            &shown.id,
            shown.pause,
            &shown.name,
            shown.only_here(&BTreeSet::new()),
            Default::default(),
        );
        delete.await
    };
    let no = Tapped::Refused(Refusal::StillRuns);
    assert_eq!(delete().await?, no);
    assert_eq!(store.ended_runs("home", &shown.id).await?, []);
    desk.all_stopped().await?;
    assert_eq!(delete().await?, Tapped::Refused(Refusal::EditsNotKept));
    let ended = store.ended_runs("home", &shown.id).await?;
    assert_eq!(ended, [(worker.clone(), false)]);
    assert!(store.set_aside(&worker, None).await?);
    let ended = store.ended_runs("home", &shown.id).await?;
    assert_eq!(ended, [(worker, true)]);
    done(delete().await?);
    Ok(())
}

/// What its artifacts do outside waits until it is back, and nobody is asked about them.
#[tokio::test]
async fn nobody_looks_outside_for_an_archived_project() -> Result<()> {
    let mut desk = Desk::open().await?;
    let task = desk.ready("Write to the baker").await?;
    let ids = outside::link(&desk.store, "home", outside::letter("one", &task)).await?;
    let letter = outside::Letter::default();
    outside::see(&desk.store, "home", &ids.artifact, 1, &letter).await?;
    let counts = async |desk: &Desk| {
        let looks = desk.store.to_look("home", 0).await?.len();
        let moments = desk.store.moments("home", i64::MAX).await?;
        Ok::<_, sqlx::Error>((looks, moments.len()))
    };
    assert_eq!(counts(&desk).await?, (1, 1));
    let moment = desk.store.moments("home", i64::MAX).await?.remove(0);
    desk.archive().await?;
    assert_eq!(counts(&desk).await?, (0, 0));
    // Its program was asked right before that, and answers only now.
    let proposes = [KindProposes {
        action: "send".into(),
        input: Values::new(),
        words: ActionWords {
            title: "Send it".into(),
            changes: "It is on its way.".into(),
            protects: String::new(),
            risk: None,
            acts_as: None,
            seen_by_others: true,
            can_be_undone: false,
        },
        why: "It is ready.".into(),
    }];
    let files = OfKind {
        digest: "files".into(),
        ..OfKind::default()
    };
    let keep = (desk.store).keep_proposals("home", &moment, &proposes, &files, 5);
    keep.await?;
    let drafts = desk
        .store
        .artifact("home", &ids.artifact)
        .await?
        .unwrap()
        .actions;
    assert!(drafts.is_empty(), "{drafts:?}");
    // Another project still needs the same one, but what happens here is not told for that.
    let other = desk.elsewhere().await?;
    let there = desk.in_project(&other, async |desk| {
        let task = desk.ready("There").await?;
        outside::link(&desk.store, "home", outside::letter("one", &task)).await
    });
    let there = there.await?;
    assert_eq!(counts(&desk).await?, (1, 1));
    done(desk.store.unlink(tap(), &there.link, 1, 9).await?);
    desk.bring_back().await?;
    let names = desk.store.moments("home", i64::MAX).await?;
    let names: Vec<_> = names.iter().map(|one| &*one.name).collect();
    assert!(names.contains(&"linked"), "it is told now: {names:?}");
    assert_eq!(counts(&desk).await?.0, 1);
    Ok(())
}

/// Orchard looks for each pull request that it opened, to link it to its task.
#[tokio::test]
async fn nobody_looks_for_a_pull_request_of_an_archived_project() -> Result<()> {
    let desk = Desk::open().await?;
    let task = desk.ready("Alarms").await?;
    let on = desk.sends(&task).await?;
    let opened = opened();
    let there = There {
        branch: Some(true),
        request: Some(true),
    };
    (desk.store)
        .sent("home", (&on.0, on.1), &opened, there)
        .await?;
    let looks = async || Ok::<_, sqlx::Error>(desk.store.unlinked_sendings("home").await?.len());
    assert_eq!(looks().await?, 1);
    desk.archive().await?;
    assert_eq!(looks().await?, 0);
    desk.bring_back().await?;
    assert_eq!(looks().await?, 1);
    Ok(())
}

/// It is one change, so a Host that dies in the middle of it left either all or nothing.
#[tokio::test]
async fn a_crash_while_deleting_leaves_all_or_nothing() -> Result<()> {
    let mut desk = Desk::open().await?;
    let task = desk.ready("Alarms").await?;
    desk.accept(&task, 0).await?;
    desk.archive().await?;
    desk.all_stopped().await?;
    let shown = desk.store.archived_projects("home").await?.remove(0);
    let project = desk.project.clone();
    for cuts in 0.. {
        let delete = desk.store.delete_project(
            tap(),
            &project,
            shown.pause,
            &shown.name,
            0,
            Default::default(),
        );
        let _ = cut_short(cuts, delete).await;
        let next = Store::open(&desk.file).await?;
        std::mem::replace(&mut desk.store, next).close().await;
        let there = desk.lists().await? == (0, 1);
        assert_eq!(desk.store.deletions("home").await?.is_empty(), there);
        let tasks: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks")
            .fetch_one(&desk.raw)
            .await?;
        assert_eq!(tasks, i64::from(there), "after {cuts}");
        if !there {
            assert!(cuts > 0);
            break;
        }
    }
    Ok(())
}

async fn delete_and_reopen(desk: &mut Desk) -> Result<()> {
    desk.archive().await?;
    let shown = desk.store.archived_projects("home").await?.remove(0);
    done(
        desk.store
            .delete_project(
                tap(),
                &shown.id,
                shown.pause,
                &shown.name,
                shown.only_here(&BTreeSet::new()),
                Default::default(),
            )
            .await?,
    );
    desk.restart().await
}

#[tokio::test]
async fn deleting_a_project_does_not_clear_a_limit_in_another() -> Result<()> {
    let mut desk = Desk::open().await?;
    let other = desk.elsewhere().await?;
    let task = desk.ready("At the limit").await?;
    let worker = done(desk.start(&task, 0).await?).worker;
    let until = sqlx::query_scalar("SELECT unixepoch()+3600")
        .fetch_one(&desk.raw)
        .await?;
    assert!(
        desk.store
            .end_run(&worker, Ending::Failed, "Private detail", Some(until))
            .await?
    );
    assert!(desk.store.confirm_stopped(&worker).await?);
    desk.in_project(&other, async |there| {
        let task = there.ready("Waiting").await?;
        done(there.by_itself(&task, &[0]).await?);
        Ok::<_, sqlx::Error>(())
    })
    .await?;
    let before = desk.store.to_start("home").await?.remove(0);
    assert!(before.limited);
    delete_and_reopen(&mut desk).await?;
    let limit = desk.store.accounts("home").await?.remove(0).limit.unwrap();
    assert_eq!((limit.until_at, limit.guessed), (until, false));
    assert!(
        !rows(&desk)
            .await?
            .iter()
            .any(|row| row.contains("Private detail"))
    );
    let start = desk
        .store
        .start_approved(
            "home",
            &before.phase,
            "base",
            order(),
            before.signed_in.as_deref(),
        )
        .await?;
    assert_eq!(start, Err(Refusal::Handoff(Blocked::Denied)));
    sqlx::query("UPDATE plan_limits SET until_at=unixepoch()")
        .execute(&desk.raw)
        .await?;
    assert_eq!(desk.start_approved().await?.len(), 1);
    assert!(desk.start_approved().await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn deleting_a_run_that_never_started_keeps_no_recovery() -> Result<()> {
    let mut desk = Desk::open().await?;
    let other = desk.elsewhere().await?;
    let task = desk
        .in_project(&other, async |there| there.ready("At the limit").await)
        .await?;
    let hit = done(desk.start(&task, 0).await?).worker;
    let waiting = done(desk.start(&desk.ready("Waiting").await?, 0).await?).worker;
    let until = sqlx::query_scalar("SELECT unixepoch()+3600")
        .fetch_one(&desk.raw)
        .await?;
    let store = &desk.store;
    assert!(
        store
            .end_run(&hit, Ending::Failed, "Limit", Some(until))
            .await?
    );
    assert!(store.confirm_stopped(&hit).await?);
    // The second run got its turn after the limit, but the agent never used the account.
    sqlx::query("UPDATE runs SET ended_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-1 minute') WHERE limited_until IS NOT NULL")
        .execute(&desk.raw)
        .await?;
    let why = Some(orchard_store::Reason::NotStarted);
    assert!(
        store
            .end_run_for(&waiting, Ending::Finished, why, "", None)
            .await?
    );
    assert!(store.confirm_stopped(&waiting).await?);
    delete_and_reopen(&mut desk).await?;
    let account = desk.store.accounts("home").await?.remove(0);
    assert_eq!(account.limit.map(|limit| limit.until_at), Some(until));
    Ok(())
}

#[tokio::test]
async fn deleting_a_project_does_not_revive_a_limit_in_another() -> Result<()> {
    let mut desk = Desk::open().await?;
    let other = desk.elsewhere().await?;
    let task = desk
        .in_project(&other, async |there| there.ready("At the limit").await)
        .await?;
    let worker = done(desk.start(&task, 0).await?).worker;
    let until = sqlx::query_scalar("SELECT unixepoch()+3600")
        .fetch_one(&desk.raw)
        .await?;
    assert!(
        desk.store
            .end_run(&worker, Ending::Failed, "Limit", Some(until))
            .await?
    );
    assert!(desk.store.confirm_stopped(&worker).await?);
    sqlx::query("UPDATE runs SET ended_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-1 minute')")
        .execute(&desk.raw)
        .await?;
    desk.in_project(&other, async |there| {
        let task = there.ready("Waiting").await?;
        done(there.by_itself(&task, &[0]).await?);
        Ok::<_, sqlx::Error>(())
    })
    .await?;
    assert!(desk.store.to_start("home").await?.remove(0).limited);
    let task = desk.ready("Works again").await?;
    desk.accept(&task, 0).await?;
    assert!(desk.store.accounts("home").await?[0].limit.is_none());
    delete_and_reopen(&mut desk).await?;
    assert!(desk.store.accounts("home").await?[0].limit.is_none());
    assert_eq!(desk.start_approved().await?.len(), 1);
    Ok(())
}

async fn choose_lighter(desk: &Desk) -> Result<(Asks, orchard_store::KnownAs<&'static str>)> {
    use orchard_core::limit::Step;
    use orchard_store::{KnownAs, NewLimitChoice, StartsShown};

    let model = Asks {
        model: Some("small".into()),
        effort: None,
    };
    done(desk.store.set_balanced(tap(), "codex", true, false).await?);
    let known = KnownAs {
        own: Some("drew"),
        onto: Some("drew"),
    };
    let lighter = NewLimitChoice {
        step: Step::Lighter,
        onto: "codex",
        asks: &model,
        person: Some("drew"),
        onto_person: Some("drew"),
        known,
    };
    done(
        desk.store
            .choose_at_limit(tap(), "codex", StartsShown::default(), Some(lighter))
            .await?,
    );
    Ok((model, known))
}

async fn large_hits(desk: &Desk, task: &str) -> Result<i64> {
    use orchard_store::Named;
    let worker = done(desk.start(task, 0).await?).worker;
    desk.store.runs_for(&worker, "drew").await?;
    let large = Named {
        model: "large".into(),
        answered: false,
    };
    assert!(desk.store.name_model(&worker, &large).await?);
    let soon: i64 = sqlx::query_scalar("SELECT unixepoch()+300")
        .fetch_one(&desk.raw)
        .await?;
    assert!(
        desk.store
            .end_run(&worker, Ending::Failed, "Limit", Some(soon))
            .await?
    );
    assert!(desk.store.confirm_stopped(&worker).await?);
    Ok(soon)
}

#[tokio::test]
async fn a_deleted_projects_guess_holds_its_model_through_the_extra_minute() -> Result<()> {
    use orchard_store::{NO_RESET, Named, NextAfterLimit, Order};

    let mut desk = Desk::open().await?;
    let other = desk.elsewhere().await?;
    let (model, known) = choose_lighter(&desk).await?;
    let task = desk
        .in_project(&other, async |there| there.ready("Goes lighter").await)
        .await?;
    large_hits(&desk, &task).await?;
    let before = desk.store.to_go_on("home").await?.remove(0);
    assert!(!before.waits);
    sqlx::query("UPDATE runs SET limited_until=unixepoch()-120")
        .execute(&desk.raw)
        .await?;

    let lost = desk.ready("Default").await?;
    let hit = done(desk.start(&lost, 0).await?).worker;
    let small = Named {
        model: "small".into(),
        answered: false,
    };
    assert!(desk.store.name_model(&hit, &small).await?);
    assert!(
        desk.store
            .end_run(&hit, Ending::Failed, "Limit", Some(NO_RESET))
            .await?
    );
    assert!(desk.store.confirm_stopped(&hit).await?);
    let guess = desk.store.accounts("home").await?.remove(0).limit.unwrap();
    assert!(guess.guessed);
    delete_and_reopen(&mut desk).await?;
    let after = desk
        .store
        .task("home", &task)
        .await?
        .unwrap()
        .summary
        .phases[0]
        .after_limit
        .clone()
        .unwrap();
    assert!(after.guessed);
    assert_eq!(after.next, NextAfterLimit::GoesOn(guess.until_at + 60));
    let moments = desk.store.moments_after_limits("home", 0).await?;
    assert!(moments.contains(&(guess.until_at, task.clone())));
    assert!(moments.contains(&(guess.until_at + 60, task)));
    let order = Order {
        asks: &model,
        ..order()
    };
    let go = async |desk: &Desk| {
        desk.store
            .go_on_after_limit("home", &before, order, known)
            .await
    };
    sqlx::query("UPDATE plan_limits SET until_at=unixepoch()-1")
        .execute(&desk.raw)
        .await?;
    assert_eq!(go(&desk).await?, Err(Refusal::Outdated));
    sqlx::query("UPDATE plan_limits SET until_at=unixepoch()-61")
        .execute(&desk.raw)
        .await?;
    desk.restart().await?;
    assert!(go(&desk).await?.is_ok());
    assert_eq!(go(&desk).await?, Err(Refusal::Outdated));
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM plan_limits")
        .fetch_one(&desk.raw)
        .await?;
    assert_eq!(kept, 0);
    Ok(())
}

/// A guess made while the named limit held must not come back at the reset, even if the
/// project that heard the named time was deleted before the guess.
#[tokio::test]
async fn a_deleted_projects_reset_still_ends_a_later_guess() -> Result<()> {
    let mut desk = Desk::open().await?;
    let other = desk.elsewhere().await?;
    let task = desk
        .in_project(&other, async |there| there.ready("Guess").await)
        .await?;
    let guess = done(desk.start(&task, 0).await?).worker;
    let task = desk.ready("Named").await?;
    let named = done(desk.start(&task, 0).await?).worker;
    let until: i64 = sqlx::query_scalar("SELECT unixepoch()+300")
        .fetch_one(&desk.raw)
        .await?;
    assert!(
        desk.store
            .end_run(&named, Ending::Failed, "Limit", Some(until))
            .await?
    );
    assert!(desk.store.confirm_stopped(&named).await?);
    delete_and_reopen(&mut desk).await?;
    assert!(
        desk.store
            .end_run(
                &guess,
                Ending::Failed,
                "Limit",
                Some(orchard_store::NO_RESET)
            )
            .await?
    );
    assert!(desk.store.confirm_stopped(&guess).await?);
    let shown = desk.store.accounts("home").await?.remove(0).limit.unwrap();
    assert_eq!((shown.until_at, shown.guessed), (until, false));

    sqlx::raw_sql(
        "UPDATE runs SET ended_at=strftime('%Y-%m-%dT%H:%M:%fZ',ended_at,'-10 minutes');
        UPDATE plan_limits SET until_at=until_at-600;",
    )
    .execute(&desk.raw)
    .await?;
    desk.restart().await?;
    assert!(desk.store.accounts("home").await?[0].limit.is_none());
    Ok(())
}

#[tokio::test]
async fn deleting_a_lighter_success_keeps_only_its_model_free() -> Result<()> {
    let mut desk = Desk::open().await?;
    let other = desk.elsewhere().await?;
    let (model, known) = choose_lighter(&desk).await?;
    let task = desk.ready("Goes lighter").await?;
    let until = large_hits(&desk, &task).await?;
    let first = desk.store.to_go_on("home").await?.remove(0);
    let order = orchard_store::Order {
        asks: &model,
        ..order()
    };
    let light = desk
        .store
        .go_on_after_limit("home", &first, order, known)
        .await?
        .unwrap();
    let waiting = desk
        .in_project(&other, async |there| {
            let waiting = there.ready("Waits for the account").await?;
            done(there.by_itself(&waiting, &[0]).await?);
            let task = there.ready("Waits for the lighter model").await?;
            large_hits(there, &task).await?;
            Ok::<_, sqlx::Error>(task)
        })
        .await?;

    assert!(
        desk.store
            .end_run(&light.worker, Ending::Failed, "Limit", Some(until))
            .await?
    );
    assert!(desk.store.confirm_stopped(&light.worker).await?);
    let view = desk.store.task("home", &waiting).await?.unwrap();
    let held = view.summary.phases[0].after_limit.as_ref().unwrap();
    assert_eq!(held.next, orchard_store::NextAfterLimit::GoesOn(until + 60));
    sqlx::query("UPDATE runs SET ended_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-1 minute')")
        .execute(&desk.raw)
        .await?;
    let retry = done(desk.start_on(&task, 0, "codex", &model).await?);
    desk.finish(&retry).await?;
    for deleted in [false, true] {
        if deleted {
            delete_and_reopen(&mut desk).await?;
        }
        assert!(
            desk.store.to_start("home").await?.remove(0).limited,
            "account, deleted={deleted}"
        );
        let ready = desk.store.to_go_on("home").await?;
        assert_eq!(ready.len(), 1, "model, deleted={deleted}");
        assert_eq!(ready[0].task, waiting);
    }
    Ok(())
}

#[tokio::test]
async fn a_deleted_projects_limit_still_belongs_to_the_same_plan() -> Result<()> {
    let mut desk = Desk::open().await?;
    let kind = orchard_core::AccountKind::Claude;
    desk.store
        .save_account("home", "claude", "Claude", kind)
        .await?;
    done(
        desk.store
            .set_budget(tap(), "claude", Budget::NoLimit, Budget::NotSet)
            .await?,
    );
    let task = desk.ready("At the limit").await?;
    let phase = desk.phases(&task).await?.remove(0).0;
    let mut plan = orchard_store::Order {
        account: "claude",
        ..order()
    };
    plan.policy.route = kind.route();
    let run = done(
        desk.store
            .start(tap(), &phase, "base", &[], &[], plan)
            .await?,
    );
    desk.store.runs_for(&run.worker, "personal").await?;
    let until = sqlx::query_scalar("SELECT unixepoch()+3600")
        .fetch_one(&desk.raw)
        .await?;
    assert!(
        desk.store
            .end_run(&run.worker, Ending::Failed, "Limit", Some(until))
            .await?
    );
    assert!(desk.store.confirm_stopped(&run.worker).await?);
    delete_and_reopen(&mut desk).await?;
    for (who, held) in [("personal", true), ("team", false)] {
        let all = desk
            .store
            .accounts_for("home", |_| Some(who.into()))
            .await?;
        let claude = all.into_iter().find(|one| one.id == "claude").unwrap();
        assert_eq!(claude.limit.is_some(), held);
    }
    Ok(())
}

#[tokio::test]
async fn deleting_a_success_keeps_the_model_that_answered() -> Result<()> {
    let mut desk = Desk::open().await?;
    let other = desk.elsewhere().await?;
    desk.in_project(&other, async |there| {
        let hit = there.ready("At the limit").await?;
        large_hits(there, &hit).await?;
        let waiting = there.ready("Waiting").await?;
        done(there.by_itself(&waiting, &[0]).await?);
        Ok::<_, sqlx::Error>(())
    })
    .await?;
    sqlx::query("UPDATE runs SET ended_at=strftime('%Y-%m-%dT%H:%M:%fZ','now','-1 minute')")
        .execute(&desk.raw)
        .await?;
    let task = desk.ready("Try anyway").await?;
    let asks = Asks {
        model: Some("alias".into()),
        effort: None,
    };
    let run = done(desk.start_on(&task, 0, "codex", &asks).await?);
    let named = orchard_store::Named {
        model: "large".into(),
        answered: true,
    };
    assert!(desk.store.name_model(&run.worker, &named).await?);
    desk.finish(&run).await?;
    assert!(!desk.store.to_start("home").await?.remove(0).limited);
    delete_and_reopen(&mut desk).await?;
    assert_eq!(desk.start_approved().await?.len(), 1);
    Ok(())
}
