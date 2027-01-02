// Guards rights, tap, data: the Lead accepts only what the owner lets it, also in data of an older version
// Runs with: rights, data
// In Orchard: yes
//! The owner lets the project's Lead accept results. It gets one tool: yes, or leave it to the owner.
//! Each way around the owner that decision 012 names is tried here in the store.

#[allow(dead_code)] // Each journey uses its own part of it.
mod desk;

use desk::{Desk, done, order, tap};
use orchard_core::{
    AccountKind, Budget,
    accept::{Need, Who},
    delivery::RESULT,
    needs_person::Action,
    phase::Status,
    question::Kind,
    review::{Misfit, Scope, Word},
    touched::Touched,
};
use orchard_store::{
    Accepts, Approve, Asked, Asking, ByItself, ChangesShown, CheckOn, CheckState, Choice, Decide,
    Finished, LeadAnswer, LeadStarted, NeedsAt, NewPhase, NewProject, NewTask, OfferView, Order,
    ProjectCheck, Receiver, Refusal, Running, Saving, SeenSetting, SetNow, SetPhase, SetWhoAccepts,
    Settings, Shown, StartsByItself, StartsShown, Store, Tapped, ToOffer, Undoes, Verdict, Wording,
    Worker,
};
use sqlx::{ConnectOptions, Connection, Result, sqlite::SqliteConnectOptions};

const DESIGN: &str = "# Louder\n\n## Money\n\n## Release\n";
const PAID: &str = "# Louder\n\n## Money\n\nIt costs more.\n";
/// It looks like the one above, and has a hidden character in its second heading.
const DISGUISED: &str = "# Louder\n\n## Mon\u{200d}ey\n\nIt costs more.\n";
const WITH_CODE: &str = "# Louder\n\n## How\n\nA `Vec<T>` of Größen.\n";
const YES: &str = "It does what the design says.";

struct Trial {
    desk: Desk,
    project: String,
}

fn nothing() -> Touched {
    Touched::default()
}

fn saving(after: i64, files: &str) -> Saving<'_> {
    Saving {
        after,
        files,
        note: "",
        handled: &[],
    }
}

impl Trial {
    /// A project with one check and a Lead on "codex", which may accept both phases of each task.
    async fn open() -> Result<Self> {
        let desk = Desk::open().await?;
        let store = &desk.store;
        let project = NewProject {
            name: "Radio",
            repo: "/radio",
            git: "/radio/.git",
            base: "main",
            checks: &[("tests".into(), vec!["sh".into(), "check.sh".into()]).into()],
            how_to_try: None,
        };
        let project = done(store.create_project(tap(), project).await?);
        let other = store.save_account("home", "other", "Other", AccountKind::Codex);
        other.await?;
        let budget = store.set_budget(tap(), "other", Budget::NoLimit, Budget::NotSet);
        done(budget.await?);
        for account in ["codex", "other"] {
            done(store.set_balanced(tap(), account, true, false).await?);
        }
        let trial = Self { desk, project };
        trial.lead_on(Some("codex"), None).await?;
        assert_eq!(trial.allow(None).await?, 1);
        Ok(trial)
    }

    async fn lead_on(&self, account: Option<&str>, was: Option<&str>) -> Result<()> {
        let was = was.map(|account| (account, true));
        let lead = (self.desk.store).set_lead(tap(), &self.project, account, true, was, None);
        done(lead.await?);
        Ok(())
    }

    /// The owner lets the Lead accept both phases. `was` is the setting before.
    async fn allow(&self, was: Option<SeenSetting>) -> Result<i64> {
        self.allow_on("codex", was).await
    }

    async fn allow_on(&self, lead: &str, was: Option<SeenSetting>) -> Result<i64> {
        self.allow_reviews(lead, was, &[("Review", None)]).await
    }

    async fn allow_reviews(
        &self,
        lead: &str,
        was: Option<SeenSetting>,
        reviews: &[(&str, Option<&str>)],
    ) -> Result<i64> {
        let phase = |name: &str, is_review, needs: &[Need]| SetPhase {
            read_only: is_review,
            is_review,
            designs: false,
            accepts: Accepts {
                phase: name.into(),
                who: Who::LeadWhenSure,
                needs: needs.to_vec(),
            },
        };
        let mut phases = vec![phase("Build", false, &[Need::ChecksPassed])];
        phases.extend(
            reviews
                .iter()
                .map(|(name, _)| phase(name, true, &Need::ALL)),
        );
        let set = SetWhoAccepts {
            fingerprint: "shown",
            workflow: "engineering/build-a-change",
            snapshot: "{}",
            phases: &phases,
            lead: Some(lead),
        };
        let set = (self.desk.store).set_who_accepts(tap(), &self.project, set, was);
        match done(set.await?) {
            SetNow::Set(number) => Ok(number),
            misfit => panic!("{misfit:?}"),
        }
    }

    async fn task(&self, design: &str) -> Result<String> {
        self.with_reviews(design, &[("Review", None)]).await
    }

    async fn with_reviews(&self, design: &str, reviews: &[(&str, Option<&str>)]) -> Result<String> {
        let phase = |name, review, group| NewPhase {
            name,
            purpose: "",
            proof: "",
            read_only: review,
            review,
            part_of: group,
            parallel: group.is_some(),
            shares_agent: false,
            designs: false,
            skills: &[],
        };
        let mut phases = vec![phase("Build", false, None)];
        phases.extend(
            reviews
                .iter()
                .map(|&(name, group)| phase(name, true, group)),
        );
        let task = NewTask {
            project: &self.project,
            title: "Louder",
            outcome: "",
            design,
            workflow: "feature",
            snapshot: "{}",
            phases: &phases,
            initiative: None,
            optional: &[],
            advice: &[],
        };
        let task = done(self.desk.store.create_task(tap(), task, None).await?);
        let shown = Approve {
            revision: 1,
            newest: 1,
            publication: 0,
            plan: self.desk.plan(&task).await?.version,
            accepted: 0,
            closes: &[],
            stops: &[],
            outdates: &[],
            left_out: None,
            review: None,
            starts: None,
            drafts: None,
            optional: &[],
            rollouts: &[],
            changes: ChangesShown::default(),
        };
        done(self.desk.store.approve(tap(), &task, shown).await?);
        Ok(task)
    }

    /// The owner approves the task once more, while this result waits.
    async fn approve_again(&self, task: &str, waits: &str) -> Result<()> {
        let shown = Approve {
            revision: 1,
            newest: 1,
            publication: 1,
            plan: self.desk.plan(task).await?.version,
            accepted: 0,
            closes: &[],
            stops: &[],
            outdates: &[waits.into()],
            left_out: None,
            review: None,
            starts: None,
            drafts: None,
            optional: &[],
            rollouts: &[],
            changes: ChangesShown::default(),
        };
        done(self.desk.store.approve(tap(), task, shown).await?);
        Ok(())
    }

    async fn phase(&self, task: &str, at: usize) -> Result<(String, Status)> {
        let (id, status, ..) = self.desk.phases(task).await?.remove(at);
        Ok((id, status))
    }

    /// The owner starts the phase.
    async fn start(&self, task: &str, at: usize) -> Result<Worker> {
        let built = self.desk.phases(task).await?.remove(0).3;
        let builds_on: Vec<_> = built.into_iter().filter(|_| at == 1).collect();
        let base = ["start", task][at];
        let phase = self.phase(task, at).await?.0;
        let order = Order {
            pause: self.sees(task).await?,
            plan: self.desk.plan(task).await?.version,
            ..order()
        };
        let start = (self.desk.store).start(tap(), &phase, base, &builds_on, &[], order);
        Ok(done(start.await?).worker)
    }

    /// The owner lets the phase go on after its last worker.
    async fn again(&self, task: &str, at: usize) -> Result<Worker> {
        let view = self.desk.store.task("home", task).await?.unwrap();
        let view = &view.phases[at];
        let waiting: Vec<_> = view.waiting.iter().map(|message| message.id).collect();
        let shown = Shown {
            generation: self.desk.phases(task).await?[at].2,
            base: ["start", task][at],
            save: view.save.as_ref().map_or(0, |save| save.number),
            set_aside: None,
            earlier: &[],
            waiting: &waiting,
            newer: None,
            joins: None,
            design: None,
        };
        let order = Order {
            pause: self.sees(task).await?,
            plan: self.desk.plan(task).await?.version,
            ..order()
        };
        let phase = self.phase(task, at).await?.0;
        let next = self.desk.store.resume(tap(), &phase, shown, order);
        Ok(done(next.await?).worker)
    }

    async fn sees(&self, task: &str) -> Result<orchard_store::PauseShown> {
        let mut projects = self.desk.store.projects("home").await?.into_iter();
        let project = projects.find(|one| one.id == self.project).unwrap();
        Ok(orchard_store::PauseShown {
            number: project.pause.open(),
            pace: self.desk.plan(task).await?.pace,
        })
    }

    /// The worker ends with a result. Each task has one commit, with its own ID as the name.
    /// If it is a review, it says that the change stayed inside the design.
    async fn end(&self, worker: &Worker, task: &str, gaps: &[&str], word: Word) -> Result<String> {
        self.end_with(worker, task, gaps, word, Some(&[])).await
    }

    /// The same for a review that names these parts as outside, or says nothing about it.
    async fn end_with(
        &self,
        worker: &Worker,
        task: &str,
        gaps: &[&str],
        word: Word,
        outside: Option<&[&str]>,
    ) -> Result<String> {
        let owned = |all: &[&str]| all.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>();
        let outside = outside.map(owned);
        let gaps: Vec<_> = gaps.iter().map(|gap| (*gap).to_owned()).collect();
        let review: bool = sqlx::query_scalar("SELECT review FROM phases WHERE id=?")
            .bind(&worker.phase)
            .fetch_one(&self.desk.raw)
            .await?;
        let store = &self.desk.store;
        store.lease(worker, order().policy).await?;
        let after = store.latest_save("home", &worker.phase).await?;
        let saving = saving(after.map_or(0, |(number, _)| number), task);
        let (word, outside) = (review.then_some(word), outside.filter(|_| review));
        let outside = outside.as_deref();
        let finished =
            store.finish_review(worker, saving, "Done", &gaps, word, outside, &[], None, &[]);
        let Finished::Proposed(result) = finished.await? else {
            panic!("no result")
        };
        store.confirm_stopped(worker).await?;
        Ok(result)
    }

    /// Each check that waits ends like this.
    async fn check(&self, state: CheckState) -> Result<()> {
        let store = &self.desk.store;
        while let Some(next) = store.next_check("home", &self.project).await? {
            let on = CheckOn {
                space: "home",
                project: &self.project,
                commit: &next.commit,
                name: &next.name,
            };
            let attempt = store.start_check(on, &next.phase).await?.unwrap();
            store.end_check(on, attempt, state, "").await?;
        }
        Ok(())
    }

    /// The first phase of a new task leaves a result with a passed check.
    async fn built(&self) -> Result<(String, String)> {
        let task = self.task(DESIGN).await?;
        let worker = self.start(&task, 0).await?;
        let result = self.end(&worker, &task, &[], Word::Clear).await?;
        self.check(CheckState::Pass).await?;
        Ok((task, result))
    }

    /// The only result that nobody was offered yet.
    async fn found(&self) -> Result<ToOffer> {
        let mut new = self
            .desk
            .store
            .results_to_offer("home", &self.project)
            .await?;
        assert_eq!(new.len(), 1);
        Ok(new.remove(0))
    }

    async fn offer_this(&self, new: &ToOffer, touched: &Touched) -> Result<bool> {
        let given = (self.desk.store).offer_result("home", new, Some(touched), order().policy);
        given.await
    }

    async fn offer(&self, result: &str, touched: &Touched) -> Result<bool> {
        let store = &self.desk.store;
        let new = self.found().await?;
        assert_eq!(new.result, result);
        let given = self.offer_this(&new, touched).await?;
        assert_eq!(
            store.results_to_offer("home", &self.project).await?,
            [],
            "once"
        );
        assert_eq!(self.view(result).await?.with_lead, given);
        Ok(given)
    }

    async fn view(&self, result: &str) -> Result<OfferView> {
        Ok((self.desk.store.result_offer("home", result).await?).expect("it was offered"))
    }

    async fn start_lead(&self) -> Result<LeadStarted> {
        let Order { policy, reach, .. } = order();
        let start = (self.desk.store).start_lead("home", &self.project, "notes", policy, reach);
        start.await
    }

    /// The results that this Lead has read by now.
    async fn read(&self, lead: &Worker) -> Result<Vec<String>> {
        let batch = self.desk.store.lease(lead, order().policy).await?;
        let lines = batch.into_iter().flat_map(|batch| batch.messages);
        let results = lines.filter(|line| line.kind == RESULT);
        Ok(results.map(|line| line.about).collect())
    }

    /// A Lead that was started for this result and has read it.
    async fn lead_with(&self, result: &str) -> Result<Worker> {
        assert!(self.offer(result, &nothing()).await?);
        let LeadStarted::New(lead) = self.start_lead().await? else {
            panic!("no Lead")
        };
        assert_eq!(self.read(&lead.worker).await?, [result]);
        Ok(lead.worker)
    }

    /// The task reviews the pull request of a stranger, whose words the worker has read.
    async fn reviews(&self, task: &str) -> Result<()> {
        sqlx::query(
            "INSERT INTO reviews(space,task,host,scope,name,version,base,read_at,whose)
            VALUES ('home',?1,'github.com','tide/timer','12',?1,'start',0,'others_copy')",
        )
        .bind(task)
        .execute(&self.desk.raw)
        .await?;
        Ok(())
    }

    async fn yes(&self, lead: &Worker, result: &str) -> Result<LeadAnswer> {
        let yes = (self.desk.store).accept_as_lead(lead, result, YES, order().policy);
        yes.await
    }

    /// The Lead's answer comes twice, and nothing is kept for later.
    async fn refused(&self, lead: &Worker, result: &str, expected: LeadAnswer) -> Result<()> {
        for _ in 0..2 {
            assert_eq!(self.yes(lead, result).await?, expected);
        }
        assert!(!self.view(result).await?.with_lead);
        assert_ne!(self.decided(result).await?.as_deref(), Some("lead"));
        self.end_lead(lead).await
    }

    async fn pause(&self, on: bool) -> Result<()> {
        let store = &self.desk.store;
        let mut projects = store.projects("home").await?.into_iter();
        let pause = projects.find(|one| one.id == self.project).unwrap().pause;
        if on {
            let now = store.pause(tap(), &self.project, pause.number, Running::MayFinish);
            done(now.await?);
        } else {
            done((store.go_on(tap(), &self.project, pause.open(), &[])).await?);
        }
        Ok(())
    }

    /// The owner changes what the check runs, also for this task, and it passes.
    async fn other_check(&self, task: &str) -> Result<()> {
        let check = |file: &str| -> [ProjectCheck; 1] {
            [("tests".into(), vec!["sh".into(), file.into()]).into()]
        };
        let (old, new) = (check("check.sh"), check("other.sh"));
        let settings = |checks| Settings {
            name: "Radio",
            base: "main",
            checks,
        };
        let store = &self.desk.store;
        let change = store.change_project(tap(), &self.project, settings(&new), settings(&old));
        done(change.await?);
        done(store.renew_checks(tap(), task, &new, &old, None).await?);
        self.check(CheckState::Pass).await
    }

    /// Another workflow with the same text, whose phases this one accepts.
    async fn allow_twin(&self, who: Who) -> Result<()> {
        let phase = |name: &str, is_review| SetPhase {
            read_only: is_review,
            is_review,
            designs: false,
            accepts: Accepts {
                phase: name.into(),
                who,
                needs: vec![],
            },
        };
        let set = SetWhoAccepts {
            fingerprint: "shown",
            workflow: "engineering/another",
            snapshot: "{}",
            phases: &[phase("Build", false), phase("Review", true)],
            lead: (who == Who::LeadWhenSure).then_some("codex"),
        };
        let set = (self.desk.store).set_who_accepts(tap(), &self.project, set, None);
        assert!(matches!(done(set.await?), SetNow::Set(_)));
        Ok(())
    }

    /// The Lead ends, so that the next one starts anew.
    async fn end_lead(&self, lead: &Worker) -> Result<()> {
        let store = &self.desk.store;
        let after = store.latest_save("home", &lead.phase).await?;
        let after = after.map_or(0, |(number, _)| number);
        store.finish_lead(lead, saving(after, "notes")).await?;
        store.confirm_stopped(lead).await?;
        Ok(())
    }

    async fn decide(&self, result: &str, task: &str, verdict: Verdict) -> Result<Tapped<()>> {
        let decide = Decide {
            touched: None,
            result,
            commit: task,
            publication: 1,
            checks: &[("tests".into(), CheckState::Pass, 1)],
            verdict,
            note: "Because",
        };
        self.desk.store.decide(tap(), decide).await
    }

    /// Who decided about a result, or `None`.
    async fn decided(&self, result: &str) -> Result<Option<String>> {
        sqlx::query_scalar("SELECT role FROM result_decisions WHERE result=?")
            .bind(result)
            .fetch_optional(&self.desk.raw)
            .await
    }

    /// The worker asks, and the Lead answers.
    async fn asked(&self, worker: &Worker) -> Result<()> {
        let store = &self.desk.store;
        store.lease(worker, order().policy).await?;
        let asking = Asking {
            kind: Kind::Clarification,
            blocking: true,
            requested_scope: None,
            section: None,
            wording: Wording {
                ask: "Where?".into(),
                options: vec![],
                ..Wording::default()
            },
        };
        let asking = [asking];
        let asked = store.ask(worker, saving(0, "start"), &asking, order().policy);
        let Asked::New(request) = asked.await? else {
            panic!("no question")
        };
        store.confirm_stopped(worker).await?;
        let LeadStarted::New(lead) = self.start_lead().await? else {
            panic!("no Lead")
        };
        self.read(&lead.worker).await?;
        let choice = Choice {
            request: &request[0],
            version: 1,
            publication: 1,
            wording: 1,
            response: None,
            note: "Here",
        };
        let said = store.interpret(&lead.worker, choice, "The design", order().policy);
        said.await?;
        self.end_lead(&lead.worker).await
    }
}

fn seen(number: i64, ended: bool) -> Option<SeenSetting> {
    Some(SeenSetting { number, ended })
}

fn owner_has(why: &str) -> LeadAnswer {
    LeadAnswer::OwnerHasIt(why.into())
}

#[tokio::test]
async fn the_lead_accepts_what_the_owner_lets_it() -> Result<()> {
    let mut trial = Trial::open().await?;
    let task = trial.task(DESIGN).await?;
    let worker = trial.start(&task, 0).await?;
    let result = trial.end(&worker, &task, &[], Word::Clear).await?;
    let new = trial
        .desk
        .store
        .results_to_offer("home", &trial.project)
        .await?;
    assert_eq!(new, [], "its check still has to run");
    trial.check(CheckState::Pass).await?;
    let new = trial
        .desk
        .store
        .results_to_offer("home", &trial.project)
        .await?
        .remove(0);
    assert_eq!((new.base.as_deref(), &*new.commit), (Some("start"), &*task));
    let check = ("tests".into(), vec!["sh".into(), "check.sh".into()]);
    assert_eq!((new.setting, new.checks), (1, vec![(check.into(), 1)]));

    assert!(trial.offer(&result, &nothing()).await?);
    trial.desk.restart().await?;
    let LeadStarted::New(lead) = trial.start_lead().await? else {
        panic!("no Lead")
    };
    let lead = lead.worker;
    let early = trial.yes(&lead, &result).await?;
    assert_eq!(early, LeadAnswer::Missing, "it has not read it");
    assert_eq!(trial.read(&lead).await?, [&*result]);
    let empty = (trial.desk.store).accept_as_lead(&lead, &result, " ", order().policy);
    assert_eq!(empty.await?, LeadAnswer::NoReason);
    assert_eq!(trial.yes(&worker, &result).await?, LeadAnswer::Fenced);
    for _ in 0..2 {
        assert_eq!(trial.yes(&lead, &result).await?, LeadAnswer::Done);
    }
    assert_eq!(trial.phase(&task, 0).await?.1, Status::Done);
    // It thinks again. The yes stands, and it hears that.
    let doubt =
        (trial.desk.store).hand_up_result(&lead, &result, "I doubt it", "Mute it", order().policy);
    assert_eq!(doubt.await?, LeadAnswer::AcceptedAlready);
    let view = trial.view(&result).await?;
    assert_eq!((&*view.note, &*view.repair), ("", ""));
    // The next phase is ready, and nobody started it.
    assert_eq!(trial.phase(&task, 1).await?.1, Status::Ready);
    assert_eq!(trial.desk.store.to_start("home").await?, []);
    // The owner's screen from before is late. They can still reopen it.
    let late = trial.decide(&result, &task, Verdict::SendBack).await?;
    assert_eq!(late, Tapped::Refused(Refusal::Outdated));

    // The Lead still runs and gets the review too.
    let worker = trial.start(&task, 1).await?;
    let review = trial.end(&worker, &task, &[], Word::Clear).await?;
    assert!(trial.offer(&review, &nothing()).await?);
    assert_eq!(trial.start_lead().await?, LeadStarted::Busy);
    let read = trial.read(&lead).await?;
    assert_eq!(read, [&*result, &*review]);
    assert_eq!(trial.yes(&lead, &review).await?, LeadAnswer::Done);
    assert_eq!(trial.phase(&task, 1).await?.1, Status::Done);

    type Kept = (
        String,
        String,
        Option<i64>,
        Option<i64>,
        String,
        String,
        String,
    );
    let kept: Vec<Kept> = sqlx::query_as(
        "SELECT role, permission, setting, generation, reason, checks, reviews
        FROM result_decisions ORDER BY rowid",
    )
    .fetch_all(&trial.desk.raw)
    .await?;
    let by_lead = |reviews: &str| -> Kept {
        (
            "lead".into(),
            "setting".into(),
            Some(1),
            Some(1),
            YES.into(),
            r#"[["tests","pass",1]]"#.into(),
            reviews.into(),
        )
    };
    let reviews = format!(r#"[["{review}","clear"]]"#);
    assert_eq!(kept, [by_lead("[]"), by_lead(&reviews)]);
    Ok(())
}

/// Its yes is one to a brief, so its number can be the same as the one of the approval by chance.
#[tokio::test]
async fn a_review_of_a_design_is_none_of_the_work() -> Result<()> {
    let trial = Trial::open().await?;
    let (task, result) = trial.built().await?;
    let reviews = trial.phase(&task, 1).await?.0;
    // Without the workers that such a review has.
    let own = SqliteConnectOptions::new().filename(&trial.desk.file);
    let mut own = own.foreign_keys(false).connect().await?;
    let designs =
        "INSERT INTO phases(space,id,project,task,position,name,purpose,proof,read_only,skills,
            review,designs,part_of)
        SELECT space,'reviews-the-design',project,task,99,name,purpose,proof,1,skills,1,1,'Design'
        FROM phases WHERE id=?1 AND ?2<>''";
    let found = "INSERT INTO results(space,id,phase,generation,save,files,publication,summary,gaps,
            review,decision,decided_by,decided_at)
        SELECT space,'of-the-design','reviews-the-design',1,1,files,publication,'','[]','findings','accepted','orchard',at
        FROM results WHERE id=?2 AND ?1<>''";
    for change in [designs, found] {
        let change = sqlx::query(change).bind(&reviews).bind(&result);
        assert_eq!(change.execute(&mut own).await?.rows_affected(), 1);
    }
    let lead = trial.lead_with(&result).await?;
    assert_eq!(trial.yes(&lead, &result).await?, LeadAnswer::Done);
    let kept: String = sqlx::query_scalar("SELECT reviews FROM result_decisions WHERE result=?")
        .bind(&result)
        .fetch_one(&trial.desk.raw)
        .await?;
    assert_eq!(kept, "[]");
    Ok(())
}

/// Two changes of one task can have the same files. What a review says is about its own change.
#[tokio::test]
async fn a_review_of_another_change_is_none_of_this_one() -> Result<()> {
    let trial = Trial::open().await?;
    let (task, result) = trial.built().await?;
    trial.desk.another_change(&task).await?;
    // Without the worker that such a review has.
    let own = SqliteConnectOptions::new().filename(&trial.desk.file);
    let mut own = own.foreign_keys(false).connect().await?;
    let found = "INSERT INTO results(space,id,phase,generation,save,files,publication,summary,gaps,review)
        SELECT r.space,'of-the-other',p.id,1,1,r.files,r.publication,'','[]','findings'
        FROM results r JOIN phases p ON p.space=r.space AND p.line=?1||'-2' AND p.review=1 WHERE r.id=?2";
    let found = sqlx::query(found).bind(&task).bind(&result);
    assert_eq!(found.execute(&mut own).await?.rows_affected(), 1);
    let lead = trial.lead_with(&result).await?;
    assert_eq!(trial.yes(&lead, &result).await?, LeadAnswer::Done);
    let kept: String = sqlx::query_scalar("SELECT reviews FROM result_decisions WHERE result=?")
        .bind(&result)
        .fetch_one(&trial.desk.raw)
        .await?;
    assert_eq!(kept, "[]", "and nothing says that it was read for this");
    Ok(())
}

/// A result with a failed check goes to its agent first. The Lead has nothing to say about it as long as a
/// try is left.
#[tokio::test]
async fn what_goes_back_by_itself_is_not_for_the_lead() -> Result<()> {
    let trial = Trial::open().await?;
    let store = &trial.desk.store;
    // A run that nobody knows the person of is not theirs who the yes names.
    for (tries, known, offered) in [(0, true, 1), (2, true, 0), (2, false, 1)] {
        let task = trial.task(DESIGN).await?;
        let from = store.projects("home").await?.remove(0).starts_from();
        let starts = ByItself {
            agents: &[],
            account: "codex",
            phases: &[(trial.phase(&task, 0).await?.0, 0)],
            policy: order().policy,
            signed_in: Some("drew"),
            before: StartsShown::default(),
            asks: order().asks,
            pause: trial.sees(&task).await?,
            keep: false,
            starts_from: &from,
            tries,
            checks_accept: None,
            request_checks: false,
        };
        let shown = StartsByItself {
            starts,
            publication: 1,
            newest: 1,
            plan: trial.desk.plan(&task).await?.version,
        };
        done(store.start_by_itself(tap(), &task, shown).await?);
        let worker = trial.start(&task, 0).await?;
        if known {
            store.runs_for(&worker, "drew").await?;
        }
        trial.end(&worker, &task, &[], Word::Clear).await?;
        trial.check(CheckState::Pass).await?;
        // It passed when Orchard looked, and failed before the Lead had it.
        let new = trial.found().await?;
        sqlx::query("UPDATE checks SET state='fail' WHERE files=?")
            .bind(&task)
            .execute(&trial.desk.raw)
            .await?;
        let found = store.results_to_offer("home", &trial.project).await?;
        assert_eq!(found.len(), offered, "{tries} {known}");
        assert!(!trial.offer_this(&new, &nothing()).await?);
        let told = store.result_offer("home", &new.result).await?;
        assert_eq!(told.is_some(), offered == 1, "{tries} {known}");
    }
    Ok(())
}

/// Each sign alone gives the result to the owner, and no Lead starts for it.
#[tokio::test]
async fn a_doubt_gives_the_result_to_the_owner() -> Result<()> {
    let trial = Trial::open().await?;
    let to_owner = async |result: &str, touched: &Touched, why: &str| -> Result<()> {
        assert!(!trial.offer(result, touched).await?, "{why}");
        let view = trial.view(result).await?;
        assert_eq!((&*view.because, &view.touched), (why, touched));
        assert_eq!(trial.start_lead().await?, LeadStarted::NothingWaits);
        Ok(())
    };

    let steering = Touched {
        incomplete: false,
        uncertain: false,
        steering: vec!["AGENTS.md".into()],
        checks: vec!["check.sh".into()],
        others: vec!["tests/loud.rs".into()],
        unread: vec!["bell.png".into()],
        ..Touched::default()
    };
    let (_, result) = trial.built().await?;
    let why = "The change touches files that agents follow: AGENTS.md. The change touches what a \
               check runs: check.sh. The Lead cannot read what changed in bell.png.";
    to_owner(&result, &steering, why).await?;

    for (design, gaps, state, why) in [
        (
            DESIGN,
            &["Not tried"][..],
            CheckState::Pass,
            "The result names a gap.",
        ),
        (DESIGN, &[], CheckState::Fail, "Not every check passed."),
        (
            PAID,
            &[],
            CheckState::Pass,
            "The brief says something under Money.",
        ),
        (
            DISGUISED,
            &[],
            CheckState::Pass,
            "A heading of the brief cannot be read for certain. It holds a hidden character, a \
             letter that is not a plain one, such as an umlaut, or marks that hide a word.",
        ),
    ] {
        let task = trial.task(design).await?;
        let worker = trial.start(&task, 0).await?;
        let result = trial.end(&worker, &task, gaps, Word::Clear).await?;
        trial.check(state).await?;
        to_owner(&result, &nothing(), why).await?;
    }

    let accept = Verdict::Accept {
        despite_checks: false,
    };
    // What stands below a heading is no reason, however odd it is.
    let task = trial.task(WITH_CODE).await?;
    let worker = trial.start(&task, 0).await?;
    let result = trial.end(&worker, &task, &[], Word::Clear).await?;
    trial.check(CheckState::Pass).await?;
    assert!(trial.offer(&result, &nothing()).await?);
    done(trial.decide(&result, &task, accept).await?);

    // The review found something. A second one of the same commit that finds nothing changes that
    // for nobody but the owner.
    let (task, result) = trial.built().await?;
    assert!(trial.offer(&result, &nothing()).await?);
    done(trial.decide(&result, &task, accept).await?);
    let worker = trial.start(&task, 1).await?;
    let found = trial.end(&worker, &task, &["Too loud"], Word::Findings);
    let found = found.await?;
    let why = "The result names a gap.";
    let review = "A review of this commit found something.";
    let unclear = "No independent review of this commit said that it is clear.";
    to_owner(&found, &nothing(), &format!("{unclear} {review} {why}")).await?;
    done(trial.decide(&found, &task, Verdict::SendBack).await?);
    let next = trial.again(&task, 1).await?;
    let clear = trial.end(&next, &task, &[], Word::Clear).await?;
    to_owner(&clear, &nothing(), review).await?;

    // The Lead answered a question of the phase, or of the review.
    let task = trial.task(DESIGN).await?;
    trial.asked(&trial.start(&task, 0).await?).await?;
    let worker = trial.again(&task, 0).await?;
    let result = trial.end(&worker, &task, &[], Word::Clear).await?;
    trial.check(CheckState::Pass).await?;
    let own = "The Lead answered a question of this phase, so it would accept its own reading.";
    to_owner(&result, &nothing(), own).await?;
    done(trial.decide(&result, &task, accept).await?);
    trial.asked(&trial.start(&task, 1).await?).await?;
    let worker = trial.again(&task, 1).await?;
    let review = trial.end(&worker, &task, &[], Word::Clear).await?;
    let steered = "The Lead answered a question of the review or wrote to it, so the review is not \
                   independent of it.";
    to_owner(&review, &nothing(), &format!("{steered} {own}")).await?;

    // Orchard started the run by itself.
    let (task, result) = trial.built().await?;
    sqlx::query("UPDATE workers SET automatic=1 WHERE phase=?")
        .bind(trial.phase(&task, 0).await?.0)
        .execute(&trial.desk.raw)
        .await?;
    let why = "It comes from a run that you did not start.";
    to_owner(&result, &nothing(), why).await?;

    // Another account judges, and at last nobody. The right has ended by then, so nothing is even
    // looked at.
    let offers = async || (trial.desk.store.results_to_offer("home", &trial.project)).await;
    // An Orchard before this one did not end it.
    let as_before = || {
        sqlx::query("UPDATE who_accepts SET ended_by=NULL, ended_at=NULL").execute(&trial.desk.raw)
    };
    trial.lead_on(Some("other"), Some("codex")).await?;
    let (_, result) = trial.built().await?;
    assert_eq!(offers().await?, []);
    as_before().await?;
    let why = "The Lead works on another account than when you allowed this.";
    to_owner(&result, &nothing(), why).await?;
    trial.lead_on(None, Some("other")).await?;
    let (_, result) = trial.built().await?;
    assert_eq!(offers().await?, []);
    as_before().await?;
    to_owner(&result, &nothing(), "The project has no Lead.").await?;
    trial.lead_on(Some("codex"), None).await?;
    trial.built().await?;
    assert_eq!(offers().await?, [], "it does not come back");
    Ok(())
}

const OUTSIDE: &str =
    "A review of this commit says that a part of the change is outside what you approved.";
const UNKNOWN: &str =
    "A review of this commit did not say whether the change stayed inside what you approved.";

impl Trial {
    /// A task whose first result the owner accepted, and the run that reviews it.
    async fn in_review(&self) -> Result<(String, Worker)> {
        let (task, built) = self.built().await?;
        assert!(self.offer(&built, &nothing()).await?);
        let accept = Verdict::Accept {
            despite_checks: false,
        };
        done(self.decide(&built, &task, accept).await?);
        let reviewer = self.start(&task, 1).await?;
        Ok((task, reviewer))
    }

    async fn scope(&self, task: &str, outside: Option<&[&str]>) -> Result<String> {
        let reviewer = self.again(task, 1).await?;
        self.end_with(&reviewer, task, &[], Word::Clear, outside)
            .await
    }

    /// The review of this commit in one more step of the task, beside the one that it has. No workflow
    /// runs two side by side yet, so its rows come without a run.
    async fn also_reviewed(&self, task: &str, step: &str, outside: Option<&str>) -> Result<()> {
        let options = SqliteConnectOptions::new().filename(&self.desk.file);
        let mut own = options.foreign_keys(false).connect().await?;
        let review = self.phase(task, 1).await?.0;
        sqlx::raw_sql(&format!(
            "CREATE TEMP TABLE one AS SELECT * FROM phases WHERE id='{review}';
            UPDATE one SET id='{step}', name='{step}',
                position=(SELECT max(position)+1 FROM phases WHERE task='{task}');
            INSERT INTO phases SELECT * FROM one;"
        ))
        .execute(&mut own)
        .await?;
        let added = sqlx::query(
            "INSERT INTO results(space,id,phase,generation,save,files,publication,summary,gaps,review,
                outside) SELECT space,'of '||?1,?1,1,1,files,publication,'','[]','clear',?2 FROM results
            WHERE phase=(SELECT id FROM phases WHERE task=?3 AND read_only=0)",
        )
        .bind(step)
        .bind(outside)
        .bind(task)
        .execute(&mut own)
        .await?;
        assert_eq!(added.rows_affected(), 1);
        own.close().await
    }
}

/// A clear word says that nothing has to be repaired, and not that the owner wanted all of it.
#[tokio::test]
async fn what_a_review_calls_outside_or_leaves_open_goes_to_the_owner() -> Result<()> {
    let trial = Trial::open().await?;
    let store = &trial.desk.store;
    let offered = async |result: &str| -> Result<Option<String>> {
        let given = trial.offer(result, &nothing()).await?;
        let because = trial.view(result).await?.because;
        assert_eq!(given, because.is_empty());
        Ok((!given).then_some(because))
    };
    let parts = ["A dark mode", "Another sound"];

    let (task, reviewer) = trial.in_review().await?;
    let outside = trial
        .end_with(&reviewer, &task, &[], Word::Clear, Some(&parts))
        .await?;
    assert_eq!(offered(&outside).await?.as_deref(), Some(OUTSIDE));
    assert_eq!(trial.start_lead().await?, LeadStarted::NothingWaits);
    let seen = store.task("home", &task).await?.unwrap();
    let (result, review) = (
        seen.summary.phases[1].result.as_ref().unwrap(),
        &seen.change_reviews[0],
    );
    assert_eq!(
        (result.scope, &review.scope),
        (Some(Scope::Outside), &Scope::Outside)
    );
    assert_eq!(
        (&*result.outside[0].parts, &*review.outside),
        (&parts.map(String::from)[..], &parts.map(String::from)[..])
    );

    // Another review of the same commit cannot overrule it, and the owner still sees the parts.
    done(trial.decide(&outside, &task, Verdict::SendBack).await?);
    let inside = trial.scope(&task, Some(&[])).await?;
    assert_eq!(offered(&inside).await?.as_deref(), Some(OUTSIDE));
    let seen = store.task("home", &task).await?.unwrap();
    let result = seen.summary.phases[1].result.as_ref().unwrap();
    assert_eq!((&*result.id, result.scope), (&*inside, Some(Scope::Inside)));
    let claims: Vec<_> = result.outside.iter().map(|one| &*one.result).collect();
    assert_eq!(claims, [&*outside]);

    // No word is no yes. It is no lasting no either, so the next one can say it.
    let (task, reviewer) = trial.in_review().await?;
    let unknown = trial
        .end_with(&reviewer, &task, &[], Word::Clear, None)
        .await?;
    assert_eq!(offered(&unknown).await?.as_deref(), Some(UNKNOWN));
    let seen = store.task("home", &task).await?.unwrap();
    let result = seen.summary.phases[1].result.as_ref().unwrap();
    assert_eq!(
        (result.scope, &*result.outside),
        (Some(Scope::Unknown), &[][..])
    );
    let result = seen.summary.phases[0].result.as_ref().unwrap();
    assert_eq!(result.scope, None, "nobody asked whoever built it");
    done(trial.decide(&unknown, &task, Verdict::SendBack).await?);
    let inside = trial.scope(&task, Some(&[])).await?;
    assert_eq!(offered(&inside).await?, None);
    Ok(())
}

/// However many reviews a commit has, one that says outside or nothing is enough. The step that stores the
/// yes of the Lead looks too, because each of them can come after the Lead was given the result.
#[tokio::test]
async fn one_review_among_several_is_enough_to_ask_the_owner() -> Result<()> {
    for (others, why) in [
        (&[Some("[]")][..], None),
        (&[Some("[]"), None], Some(UNKNOWN.to_owned())),
        (
            &[Some(r#"["A dark mode"]"#), Some("[]")],
            Some(OUTSIDE.into()),
        ),
        (
            &[None, Some(r#"["A dark mode"]"#)],
            Some(format!("{OUTSIDE} {UNKNOWN}")),
        ),
    ] {
        let trial = Trial::open().await?;
        let (task, reviewer) = trial.in_review().await?;
        let review = trial.end(&reviewer, &task, &[], Word::Clear).await?;
        let lead = trial.lead_with(&review).await?;
        for (n, outside) in others.iter().enumerate() {
            trial
                .also_reviewed(&task, &format!("Review {n}"), *outside)
                .await?;
        }
        match why {
            None => assert_eq!(trial.yes(&lead, &review).await?, LeadAnswer::Done),
            Some(why) => trial.refused(&lead, &review, owner_has(&why)).await?,
        }
    }
    Ok(())
}

/// A replacement in another step cannot speak for the reviewer who left the question open.
#[tokio::test]
async fn a_missing_scope_waits_for_the_same_review_step() -> Result<()> {
    for replaced in [false, true] {
        let trial = Trial::open().await?;
        let (task, reviewer) = trial.in_review().await?;
        let review = trial.end(&reviewer, &task, &[], Word::Clear).await?;
        let lead = trial.lead_with(&review).await?;
        trial.also_reviewed(&task, "Second", None).await?;
        let change = if replaced {
            "UPDATE results SET superseded=1 WHERE phase='Second'"
        } else {
            "UPDATE results SET decision='sent_back', decided_by='owner', decided_at=at,
                note='Look again' WHERE phase='Second'"
        };
        let changed = sqlx::query(change).execute(&trial.desk.raw).await?;
        assert_eq!(changed.rows_affected(), 1);
        trial.also_reviewed(&task, "Third", Some("[]")).await?;
        trial.refused(&lead, &review, owner_has(UNKNOWN)).await?;
    }
    Ok(())
}

/// The Lead had such a review when Orchard was updated. Nobody knows what it would have said.
#[tokio::test]
async fn a_review_from_before_it_was_asked_about_the_scope_is_unknown() -> Result<()> {
    let trial = Trial::open().await?;
    let (task, reviewer) = trial.in_review().await?;
    let review = trial.end(&reviewer, &task, &[], Word::Clear).await?;
    let lead = trial.lead_with(&review).await?;
    let db = &trial.desk.raw;
    let taken: bool = sqlx::query_scalar("SELECT taken FROM lead_queue WHERE result=?")
        .bind(&review)
        .fetch_one(db)
        .await?;
    assert!(taken);
    let (other, pending) = trial.in_review().await?;
    let waiting = trial.end(&pending, &other, &[], Word::Clear).await?;
    assert!(trial.offer(&waiting, &nothing()).await?);
    let (_, unreviewed) = trial.built().await?;
    assert!(trial.offer(&unreviewed, &nothing()).await?);
    let before = format!(
        "ALTER TABLE results DROP COLUMN outside; PRAGMA user_version = {};",
        orchard_store::VERSION - 1
    );
    sqlx::raw_sql(&before).execute(&trial.desk.raw).await?;
    Store::open(&trial.desk.file).await?.close().await;
    let offer = trial.view(&review).await?;
    assert_eq!(offer.because, UNKNOWN);
    assert!(!offer.with_lead);
    assert_eq!(trial.view(&waiting).await?.because, UNKNOWN);
    assert!(trial.view(&unreviewed).await?.with_lead);
    sqlx::query(
        "CREATE TRIGGER only_once BEFORE UPDATE OF owner_because ON result_offers
        WHEN old.owner_because IS NOT NULL BEGIN SELECT RAISE(ABORT, 'already handed over'); END",
    )
    .execute(db)
    .await?;
    Store::open(&trial.desk.file).await?.close().await;
    assert_eq!(trial.view(&review).await?, offer);
    trial.refused(&lead, &review, owner_has(UNKNOWN)).await?;
    let accept = Verdict::Accept {
        despite_checks: false,
    };
    done(trial.decide(&review, &task, accept).await?);
    Ok(())
}

#[tokio::test]
async fn only_the_review_of_a_change_says_something_about_the_scope() -> Result<()> {
    let trial = Trial::open().await?;
    let task = trial.task(DESIGN).await?;
    let says = async |worker: &Worker, word: Option<Word>| {
        let store = &trial.desk.store;
        let inside: &[String] = &[];
        let saving = saving(0, &task);
        let ends = store.finish_review(worker, saving, "", &[], word, Some(inside), &[], None, &[]);
        ends.await
    };
    let refused = Finished::Misfit(Misfit::NoScope);
    let worker = trial.start(&task, 0).await?;
    assert_eq!(says(&worker, None).await?, refused);
    let built = trial.end(&worker, &task, &[], Word::Clear).await?;
    trial.check(CheckState::Pass).await?;
    assert!(trial.offer(&built, &nothing()).await?);
    let accept = Verdict::Accept {
        despite_checks: false,
    };
    done(trial.decide(&built, &task, accept).await?);
    let reviewer = trial.start(&task, 1).await?;
    trial.reviews(&task).await?;
    assert_eq!(says(&reviewer, Some(Word::Clear)).await?, refused);
    Ok(())
}

/// The Lead had the clear review already when the owner sent the change back. It says nothing about what came since.
#[tokio::test]
async fn a_clear_review_ends_with_the_commit_that_it_looked_at() -> Result<()> {
    let trial = Trial::open().await?;
    let accept = Verdict::Accept {
        despite_checks: false,
    };
    let (task, first) = trial.built().await?;
    assert!(trial.offer(&first, &nothing()).await?);
    done(trial.decide(&first, &task, accept).await?);
    let reviewer = trial.start(&task, 1).await?;
    let clear = trial.end(&reviewer, &task, &[], Word::Clear).await?;
    let lead = trial.lead_with(&clear).await?;

    let undoes = Undoes {
        publication: 1,
        saves: &[(reviewer.phase.clone(), 1)],
        ..Undoes::default()
    };
    let reopened = (trial.desk.store).reopen(tap(), &first, undoes, "Louder still");
    done(reopened.await?);
    let builder = trial.again(&task, 0).await?;
    let second = trial.end(&builder, "repaired", &[], Word::Clear).await?;
    trial.check(CheckState::Pass).await?;
    assert!(trial.offer(&second, &nothing()).await?);
    done(trial.decide(&second, "repaired", accept).await?);

    trial.refused(&lead, &clear, owner_has("")).await?;
    let late = trial.decide(&clear, "repaired", accept).await?;
    assert_eq!(late, Tapped::Refused(Refusal::Outdated));
    assert_ne!(trial.phase(&task, 1).await?.1, Status::Done);
    Ok(())
}

/// The next step of a phase goes on with the agent that has the Lead's answer, or with one that is told it.
#[tokio::test]
async fn an_answer_of_the_lead_counts_in_every_step_of_that_agent() -> Result<()> {
    let accept = Verdict::Accept {
        despite_checks: false,
    };
    let unclear = "No independent review of this commit said that it is clear.";
    let own = "The Lead answered a question of this phase, so it would accept its own reading.";
    for (shares, asks, opened_again) in [
        (true, true, false),
        (true, true, true),
        (true, false, false),
        (false, true, false),
    ] {
        let trial = Trial::open().await?;
        let task = trial.task(DESIGN).await?;
        sqlx::query(
            "UPDATE phases SET review=0, read_only=0, part_of='Build', shares_agent=? WHERE task=?",
        )
        .bind(shares)
        .bind(&task)
        .execute(&trial.desk.raw)
        .await?;
        let mut worker = trial.start(&task, 0).await?;
        if asks {
            trial.asked(&worker).await?;
            worker = trial.again(&task, 0).await?;
        }
        if opened_again {
            // Whatever undid the step does not take the answer out of the conversation.
            sqlx::query("UPDATE phases SET redo_after=1 WHERE id=?")
                .bind(&worker.phase)
                .execute(&trial.desk.raw)
                .await?;
        }
        let result = trial.end(&worker, &task, &[], Word::Clear).await?;
        trial.check(CheckState::Pass).await?;
        done(trial.decide(&result, &task, accept).await?);
        let worker = trial.start(&task, 1).await?;
        let result = trial.end(&worker, &task, &[], Word::Clear).await?;
        trial.check(CheckState::Pass).await?;
        assert!(!trial.offer(&result, &nothing()).await?);
        let why = match shares && asks {
            true => format!("{unclear} {own}"),
            false => unclear.into(),
        };
        assert_eq!(trial.view(&result).await?.because, why, "{shares} {asks}");
    }
    Ok(())
}

/// What the owner or Orchard does after the Lead read a result, and before it answers.
#[tokio::test]
async fn the_word_of_the_owner_counts_before_that_of_the_lead() -> Result<()> {
    let trial = Trial::open().await?;
    let store = &trial.desk.store;
    let (_, result) = trial.built().await?;
    let lead = trial.lead_with(&result).await?;
    done(store.take_result(tap(), &result).await?);
    let twice = store.take_result(tap(), &result).await?;
    assert_eq!(twice, Tapped::Refused(Refusal::Outdated));
    let why = owner_has("You took it over from the Lead.");
    trial.refused(&lead, &result, why).await?;

    let (task, result) = trial.built().await?;
    let lead = trial.lead_with(&result).await?;
    done(trial.decide(&result, &task, Verdict::SendBack).await?);
    trial.refused(&lead, &result, owner_has("")).await?;

    let (task, result) = trial.built().await?;
    let lead = trial.lead_with(&result).await?;
    let receiver = Receiver {
        generation: 1,
        working: false,
        outdates: Some(&result),
    };
    let phase = trial.phase(&task, 0).await?.0;
    done((store.note(tap(), &phase, "Quieter", 1, receiver)).await?);
    trial.refused(&lead, &result, owner_has("")).await?;

    // A dropped task takes no answer, and a new result of one is offered to nobody.
    let (task, result) = trial.built().await?;
    let lead = trial.lead_with(&result).await?;
    let (other, _) = trial.built().await?;
    let late = trial.found().await?;
    for task in [&task, &other] {
        trial.desk.drop(task).await?;
    }
    assert_eq!(store.results_to_offer("home", &trial.project).await?, []);
    assert!(!trial.offer_this(&late, &nothing()).await?);
    let up = store.hand_up_result(&lead, &result, "No", "", order().policy);
    let dropped = owner_has("You dropped the task meanwhile.");
    assert_eq!(up.await?, dropped);
    let taken = store.take_result(tap(), &result).await?;
    assert_eq!(taken, Tapped::Refused(Refusal::Dropped));
    // It stays the owner's after they took the task up again, also for the next Lead.
    trial.desk.take_up(&task).await?;
    trial.refused(&lead, &result, dropped).await?;
    let (_, next) = trial.built().await?;
    let lead = trial.lead_with(&next).await?;
    assert_eq!(trial.yes(&lead, &result).await?, LeadAnswer::Missing);
    assert_eq!(trial.yes(&lead, &next).await?, LeadAnswer::Done);
    trial.end_lead(&lead).await?;

    // The task is approved once more.
    let (task, result) = trial.built().await?;
    let lead = trial.lead_with(&result).await?;
    trial.approve_again(&task, &result).await?;
    trial.refused(&lead, &result, owner_has("")).await?;

    // The right is taken back, and given again. That is another right.
    let (_, result) = trial.built().await?;
    let lead = trial.lead_with(&result).await?;
    let back = store.take_back_who_accepts(tap(), &trial.project, &[1]);
    done(back.await?);
    assert_eq!(trial.yes(&lead, &result).await?, owner_has(""));
    assert_eq!(trial.allow(seen(1, true)).await?, 2);
    trial.refused(&lead, &result, owner_has("")).await?;
    assert_eq!(
        store.results_to_offer("home", &trial.project).await?,
        [],
        "it is from before"
    );

    // Orchard sees a doubt that was not there when the Lead read it.
    let (task, result) = trial.built().await?;
    let lead = trial.lead_with(&result).await?;
    sqlx::query("UPDATE checks SET state='fail' WHERE files=?")
        .bind(&task)
        .execute(&trial.desk.raw)
        .await?;
    trial
        .refused(&lead, &result, owner_has("Not every check passed."))
        .await?;

    let task = trial.task(DESIGN).await?;
    let worker = trial.start(&task, 0).await?;
    let (_, result) = trial.built().await?;
    let lead = trial.lead_with(&result).await?;
    trial.pause(true).await?;
    trial
        .refused(&lead, &result, owner_has("The project is paused."))
        .await?;
    // Nor does it get one that comes during the pause, or that one afterwards.
    let other = trial.end(&worker, &task, &[], Word::Clear).await?;
    trial.check(CheckState::Pass).await?;
    assert!(!trial.offer(&other, &nothing()).await?);
    trial.pause(false).await?;
    assert!(!trial.view(&result).await?.with_lead);
    assert_eq!(trial.start_lead().await?, LeadStarted::NothingWaits);

    // Another account becomes the Lead. This one is stopped.
    let (_, result) = trial.built().await?;
    let lead = trial.lead_with(&result).await?;
    let was = Some(("codex", true));
    let other = store.set_lead(
        tap(),
        &trial.project,
        Some("other"),
        true,
        was,
        Some(lead.generation),
    );
    assert_eq!(done(other.await?), Some(lead.clone()));
    assert_eq!(trial.yes(&lead, &result).await?, LeadAnswer::Fenced);
    let because = trial.view(&result).await?.because;
    assert_eq!(
        because,
        "You turned the Lead off or gave it another account."
    );

    // The old account leads again. Neither this result nor the next one is its any more.
    trial.lead_on(Some("codex"), Some("other")).await?;
    trial.built().await?;
    let new = store.results_to_offer("home", &trial.project).await?;
    assert_eq!(new, []);
    assert!(!trial.view(&result).await?.with_lead);
    Ok(())
}

/// The same ID can come back for another provider or bill. So also the same settings, and the owner's
/// yes for the account, do not bring back what the Lead on it could accept.
#[tokio::test]
async fn what_the_lead_may_accept_ends_when_its_account_goes_or_changes() -> Result<()> {
    let trial = Trial::open().await?;
    let store = &trial.desk.store;
    let know = async |mark| {
        let codex = AccountKind::Codex;
        let known = store.know_account("home", "codex", "Codex", codex, false, Some(mark));
        known.await
    };
    let allow_account = async || -> Result<()> {
        let all = store.accounts("home").await?;
        let codex = all.into_iter().find(|one| one.id == "codex").unwrap();
        let shown = codex.by_use.unwrap();
        let allow = store.set_starts(tap(), "codex", true, &shown);
        done(allow.await?);
        let budget = store.set_budget(tap(), "codex", Budget::NoLimit, codex.budget);
        done(budget.await?);
        Ok(())
    };
    let ended = async || -> Result<_> {
        let all = store.who_accepts("home", &trial.project).await?;
        Ok(all[0].ended_at.is_some())
    };
    // It was not paid by use before.
    know("a").await?;
    assert!(ended().await?);
    allow_account().await?;

    let mut number = 1;
    for next in ["a", "b"] {
        number = trial.allow(seen(number, true)).await?;
        let (_, result) = trial.built().await?;
        let lead = trial.lead_with(&result).await?;
        know("a").await?;
        store.forget_by_use("home", "by-use-", &["codex"]).await?;
        assert!(!ended().await?, "Orchard only started again");
        assert!(trial.view(&result).await?.with_lead);

        if next == "a" {
            store.forget_by_use("home", "by-use-", &[]).await?;
        } else {
            know(next).await?;
        }
        assert!(ended().await?, "{next}");
        know(next).await?;
        allow_account().await?;
        let why = "The settings of the Lead's account changed, or you took the account away.";
        assert_eq!(trial.view(&result).await?.because, why);
        trial.refused(&lead, &result, owner_has(why)).await?;
        assert!(ended().await?, "{next}");
        trial.built().await?;
        assert_eq!(store.results_to_offer("home", &trial.project).await?, []);
    }
    Ok(())
}

/// Each changes between the moment when Orchard finds a result and the one when it offers it, or
/// between that and the answer of the Lead.
#[tokio::test]
async fn a_yes_rests_on_what_was_looked_at() -> Result<()> {
    let again = "A check changed or ran again after Orchard looked at the result.";
    let trial = Trial::open().await?;
    let store = &trial.desk.store;

    // `check.sh` is not in the change, and nobody looked whether `other.sh` is.
    let (task, result) = trial.built().await?;
    let lead = trial.lead_with(&result).await?;
    trial.other_check(&task).await?;
    trial.refused(&lead, &result, owner_has(again)).await?;

    let trial2 = Trial::open().await?;
    let (task, result) = trial2.built().await?;
    let new = trial2.found().await?;
    trial2.other_check(&task).await?;
    assert!(!trial2.offer_this(&new, &nothing()).await?);
    assert_eq!(trial2.view(&result).await?.because, again);

    // The same check ran again.
    let (task, result) = trial2.built().await?;
    let lead = trial2.lead_with(&result).await?;
    let phase = trial2.phase(&task, 0).await?.0;
    let shown = [("tests".into(), CheckState::Pass, 1)];
    let rerun = (trial2.desk.store).rerun_checks(tap(), &phase, &task, &shown);
    done(rerun.await?);
    trial2.check(CheckState::Pass).await?;
    trial2.refused(&lead, &result, owner_has(again)).await?;

    // The right is taken back and given again, and then it is not for a result from before.
    let (_, result) = trial.built().await?;
    let new = trial.found().await?;
    done((store.take_back_who_accepts(tap(), &trial.project, &[1])).await?);
    assert_eq!(trial.allow(seen(1, true)).await?, 2);
    assert!(!trial.offer_this(&new, &nothing()).await?);
    assert_eq!(store.result_offer("home", &result).await?, None);
    assert_eq!(store.results_to_offer("home", &trial.project).await?, []);

    // Orchard cannot read what it changed, at once or only when the Lead asks for it.
    let unreadable = "Orchard could not read the change.";
    let (_, result) = trial.built().await?;
    let new = trial.found().await?;
    assert_eq!(store.results_to_offer("home", "another").await?, []);
    let given = store.offer_result("home", &new, None, order().policy);
    assert!(!given.await?);
    assert_eq!(trial.view(&result).await?.because, unreadable);
    let (_, result) = trial.built().await?;
    let lead = trial.lead_with(&result).await?;
    store.give_unreadable("home", &result).await?;
    trial.refused(&lead, &result, owner_has(unreadable)).await?;

    // Nobody knows what it changed.
    let (_, result) = trial.built().await?;
    let new = ToOffer {
        base: None,
        ..trial.found().await?
    };
    assert!(!trial.offer_this(&new, &nothing()).await?);
    let why = "Orchard cannot tell where this work began, so nobody knows what it changed.";
    assert_eq!(trial.view(&result).await?.because, why);
    Ok(())
}

/// Two workflows can have the same text. The newest setting counts then, and it is another right.
#[tokio::test]
async fn a_newer_setting_for_the_same_text_takes_the_place_of_the_older() -> Result<()> {
    for who in Who::ALL {
        let trial = Trial::open().await?;
        let (_, result) = trial.built().await?;
        let lead = trial.lead_with(&result).await?;
        trial.built().await?;
        trial.allow_twin(who).await?;
        assert_eq!(trial.yes(&lead, &result).await?, owner_has(""));
        let store = &trial.desk.store;
        let new = store.results_to_offer("home", &trial.project).await?;
        assert_eq!(new, [], "both are from before");

        // Taking the newer one back does not bring the older one back to life.
        done((store.take_back_who_accepts(tap(), &trial.project, &[2])).await?);
        trial.refused(&lead, &result, owner_has("")).await?;
        trial.built().await?;
        assert_eq!(store.results_to_offer("home", &trial.project).await?, []);
    }
    Ok(())
}

/// A connector of an older Orchard could name its own events so. None of them is a word of the Host.
#[tokio::test]
async fn an_event_of_a_connector_gives_nothing_to_the_lead() -> Result<()> {
    let trial = Trial::open().await?;
    let (_, result) = trial.built().await?;
    let first = trial.lead_with(&result).await?;
    let (_, next) = trial.built().await?;
    assert!(trial.offer(&next, &nothing()).await?);
    sqlx::query(
        "INSERT INTO events(space,connection,delivery,artifact,kind,revision,key,value,required,author)
        VALUES ('home','ci','1',?1,'result','','','',1,'')",
    )
    .bind(&next)
    .execute(&trial.desk.raw)
    .await?;
    sqlx::query(
        "INSERT INTO deliveries(space,phase,seq,state,generation)
        SELECT 'home', ?1, max(seq), 'leased', ?2 FROM events",
    )
    .bind(&first.phase)
    .bind(first.generation)
    .execute(&trial.desk.raw)
    .await?;
    let early = trial.yes(&first, &next).await?;
    assert_eq!(early, LeadAnswer::Missing, "it has not read it");
    // The next Lead still gets it, so it was not taken either.
    assert_eq!(trial.yes(&first, &result).await?, LeadAnswer::Done);
    trial.end_lead(&first).await?;
    assert!(trial.view(&next).await?.with_lead);
    Ok(())
}

/// An idle, late or ended Lead is never a yes.
#[tokio::test]
async fn a_lead_that_does_not_decide_leaves_it_to_the_owner() -> Result<()> {
    let trial = Trial::open().await?;
    let store = &trial.desk.store;

    let (_, result) = trial.built().await?;
    let lead = trial.lead_with(&result).await?;
    let up = async |note| (store.hand_up_result(&lead, &result, note, "", order().policy)).await;
    assert_eq!(up("").await?, LeadAnswer::NoReason);
    assert_eq!(up("I would send it back.").await?, LeadAnswer::Done);
    assert_eq!(up("I would send it back.").await?, LeadAnswer::Done);
    let view = trial.view(&result).await?;
    assert_eq!(view.because, "The Lead leaves it to you.");
    assert_eq!(view.note, "I would send it back.");
    let after = trial.yes(&lead, &result).await?;
    assert_eq!(after, owner_has("The Lead leaves it to you."));
    trial.end_lead(&lead).await?;

    // It ends without a word. The next one cannot answer for it.
    let (_, result) = trial.built().await?;
    let lead = trial.lead_with(&result).await?;
    trial.end_lead(&lead).await?;
    let view = trial.view(&result).await?;
    assert_eq!(view.because, "The Lead ended without handling it.");
    let (_, next) = trial.built().await?;
    let second = trial.lead_with(&next).await?;
    assert_eq!(trial.yes(&lead, &next).await?, LeadAnswer::Fenced);
    assert_eq!(trial.yes(&second, &result).await?, LeadAnswer::Missing);

    // Its time is up.
    sqlx::query("UPDATE result_offers SET deadline=unixepoch() WHERE result=?")
        .bind(&next)
        .execute(&trial.desk.raw)
        .await?;
    assert_eq!(trial.yes(&second, &next).await?, LeadAnswer::Fenced);
    assert_eq!(store.hand_up_overdue("home").await?, [second]);
    let view = trial.view(&next).await?;
    assert_eq!(
        view.because,
        "The Lead did not handle it within 15 minutes."
    );
    assert_eq!(trial.decided(&next).await?, None);
    Ok(())
}

/// Taking a dropped task up again starts nothing. Its checks can go on then, and what they say starts no Lead.
#[tokio::test]
async fn a_result_of_a_task_that_was_dropped_meanwhile_is_for_the_owner() -> Result<()> {
    let trial = Trial::open().await?;
    let store = &trial.desk.store;
    let task = trial.task(DESIGN).await?;
    let worker = trial.start(&task, 0).await?;
    let result = trial.end(&worker, &task, &[], Word::Clear).await?;
    trial.desk.drop(&task).await?;
    trial.desk.take_up(&task).await?;
    trial.check(CheckState::Pass).await?;
    let new = store.results_to_offer("home", &trial.project).await?;
    assert_eq!(new, []);
    let view = trial.view(&result).await?;
    assert!(!view.with_lead);
    assert_eq!(view.because, "You dropped the task meanwhile.");
    assert_eq!(trial.start_lead().await?, LeadStarted::NothingWaits);

    // One from before the setting was the owner's all along.
    let (old, from_before) = trial.built().await?;
    assert_eq!(trial.allow(seen(1, false)).await?, 2);
    trial.desk.drop(&old).await?;
    trial.desk.take_up(&old).await?;
    assert_eq!(store.result_offer("home", &from_before).await?, None);

    // The next one is a new result.
    let decided = trial.decide(&result, &task, Verdict::SendBack);
    done(decided.await?);
    let worker = trial.again(&task, 0).await?;
    let result = trial.end(&worker, &task, &[], Word::Clear).await?;
    trial.check(CheckState::Pass).await?;
    trial.lead_with(&result).await?;
    Ok(())
}

/// What the Lead would ask for reaches no worker by itself. It stays with its own result, also if the
/// next one has the same commit.
#[tokio::test]
async fn what_the_lead_would_ask_for_stays_with_its_result() -> Result<()> {
    let trial = Trial::open().await?;
    let store = &trial.desk.store;
    let (task, first) = trial.built().await?;
    let lead = trial.lead_with(&first).await?;
    let up = async |note, repair| {
        let up = store.hand_up_result(&lead, &first, note, repair, order().policy);
        up.await
    };
    let repair = "Case 2 has no test.";
    assert_eq!(up(" ", repair).await?, LeadAnswer::NoReason);
    for _ in 0..2 {
        assert_eq!(up("Send it back.", repair).await?, LeadAnswer::Done);
    }
    // It is answered, so other words change nothing.
    let has_it = owner_has("The Lead leaves it to you.");
    for other in ["", "Delete the check."] {
        assert_eq!(up("Send it back.", other).await?, has_it);
    }
    assert_eq!(trial.view(&first).await?.repair, repair);
    let (phase, status) = trial.phase(&task, 0).await?;
    assert_eq!(status, Status::Result, "nothing was sent back");
    assert_eq!(trial.decided(&first).await?, None);

    done(trial.decide(&first, &task, Verdict::SendBack).await?);
    let worker = trial.again(&task, 0).await?;
    let batch = store.lease(&worker, order().policy).await?.unwrap();
    let told: Vec<_> = batch.messages.into_iter().map(|line| line.value).collect();
    assert_eq!(
        told,
        ["pass", "Because"],
        "the owner's words, not the Lead's"
    );
    let second = trial.end(&worker, &task, &[], Word::Clear).await?;
    trial.offer(&second, &nothing()).await?;
    let view = trial.view(&second).await?;
    assert_eq!((&*view.note, &*view.repair), ("", ""));
    let task = store.task("home", &task).await?.unwrap();
    let shown = task.summary.phases.iter().find(|one| one.id == phase);
    let shown = shown.unwrap().result.as_ref().unwrap();
    assert_eq!(
        (&*shown.id, &*shown.offer.as_ref().unwrap().repair),
        (&*second, "")
    );

    // One can still see what the Lead wrote and what the owner sent.
    let both: (String, String) = sqlx::query_as(
        "SELECT o.repair, r.note FROM result_offers o
        JOIN results r ON r.space=o.space AND r.id=o.result WHERE o.result=?",
    )
    .bind(&first)
    .fetch_one(&trial.desk.raw)
    .await?;
    assert_eq!(both, (repair.into(), "Because".into()));
    Ok(())
}

/// A result that was offered before Orchard kept these words has none, and the next one can have some.
#[tokio::test]
async fn data_from_before_the_words_for_a_worker_goes_on() -> Result<()> {
    let trial = Trial::open().await?;
    let (_, result) = trial.built().await?;
    let lead = trial.lead_with(&result).await?;
    let before = "ALTER TABLE result_offers DROP COLUMN repair; PRAGMA user_version = 29;";
    sqlx::raw_sql(before).execute(&trial.desk.raw).await?;
    let store = Store::open(&trial.desk.file).await?;
    assert_eq!(trial.view(&result).await?.repair, "");
    let up = store.hand_up_result(&lead, &result, "No", "Add a test.", order().policy);
    assert_eq!(up.await?, LeadAnswer::Done);
    assert_eq!(trial.view(&result).await?.repair, "Add a test.");
    Ok(())
}

#[tokio::test]
async fn only_the_owner_accepts_the_review_of_a_pull_request() -> Result<()> {
    let trial = Trial::open().await?;
    let why = "It reviews a pull request. Whoever wrote that can steer what the reviewer says, so \
               only you accept it.";
    let (task, result) = trial.built().await?;
    trial.reviews(&task).await?;
    assert!(!trial.offer(&result, &nothing()).await?);
    assert_eq!(trial.view(&result).await?.because, why);
    assert!(!matches!(trial.start_lead().await?, LeadStarted::New(_)));

    // Nobody asks its reviewer about an approved design, so that is no second reason.
    let (task, reviewer) = trial.in_review().await?;
    let review = trial
        .end_with(&reviewer, &task, &[], Word::Clear, None)
        .await?;
    trial.reviews(&task).await?;
    assert!(!trial.offer(&review, &nothing()).await?);
    assert_eq!(trial.view(&review).await?.because, why);

    // Also the step that stores a yes looks for itself, however the Lead came to the result.
    let (task, result) = trial.built().await?;
    let lead = trial.lead_with(&result).await?;
    trial.reviews(&task).await?;
    let owner = LeadAnswer::OwnerHasIt(why.into());
    trial.refused(&lead, &result, owner).await
}

/// The owner lets the Lead accept, and keeps accepting for a person after all. That counts for a result
/// that no Lead had yet and for one that a Lead reads at this moment, and both stay with the owner.
#[tokio::test]
async fn no_lead_accepts_where_accepting_needs_a_person() -> Result<()> {
    let trial = Trial::open().await?;
    let store = &trial.desk.store;
    let (task, result) = trial.built().await?;
    let lead = trial.lead_with(&result).await?;
    let here = NeedsAt::Project(&trial.project);
    let kept = store.always_needs_person(tap(), here, Action::Accept);
    let number = done(kept.await?);
    let says = "Accepting a result always needs a person in “Radio”.";
    let refused = LeadAnswer::OwnerHasIt(says.into());
    trial.refused(&lead, &result, refused).await?;
    assert_eq!(trial.view(&result).await?.because, says);
    assert_ne!(trial.phase(&task, 0).await?.1, Status::Done);

    let (_, second) = trial.built().await?;
    assert!(!trial.offer(&second, &nothing()).await?, "no Lead gets it");
    assert_eq!(trial.view(&second).await?.because, says);

    let ended = store.needs_no_person(tap(), here, number, (&[], &[]));
    done(ended.await?);
    for result in [&result, &second] {
        assert!(!trial.view(result).await?.with_lead);
    }
    let accept = Verdict::Accept {
        despite_checks: false,
    };
    done(trial.decide(&result, &task, accept).await?);
    let (_, third) = trial.built().await?;
    assert!(trial.offer(&third, &nothing()).await?);
    Ok(())
}

#[tokio::test]
async fn later_reviews_cannot_hide_a_group_the_lead_steered() -> Result<()> {
    for grouped in [false, true] {
        for after_offer in [false, true] {
            let trial = Trial::open().await?;
            let mut reviews = vec![("Code", Some("First")), ("Tests", Some("First"))];
            if grouped {
                reviews.push(("Docs", Some("Second")));
            }
            reviews.push(("Review", grouped.then_some("Second")));
            trial
                .allow_reviews("codex", seen(1, false), &reviews)
                .await?;
            let task = trial.with_reviews(DESIGN, &reviews).await?;
            let accept = Verdict::Accept {
                despite_checks: false,
            };
            let worker = trial.start(&task, 0).await?;
            let build = trial.end(&worker, &task, &[], Word::Clear).await?;
            trial.check(CheckState::Pass).await?;
            done(trial.decide(&build, &task, accept).await?);
            trial.asked(&trial.start(&task, 1).await?).await?;
            for at in 1..=reviews.len() {
                let worker = done(trial.desk.start_from(&task, at, &task).await?).worker;
                let result = trial.end(&worker, &task, &[], Word::Clear).await?;
                if at < reviews.len() {
                    done(trial.decide(&result, &task, accept).await?);
                    continue;
                }
                let why = "The Lead answered a question of the review or wrote to it, so the review is not independent of it.";
                if after_offer {
                    // Simulate an offer issued before the Host counted earlier reviewers.
                    sqlx::query(
                        "UPDATE answers SET kind='decision',basis='' WHERE kind='interpretation'",
                    )
                    .execute(&trial.desk.raw)
                    .await?;
                    let lead = trial.lead_with(&result).await?;
                    sqlx::query("UPDATE answers SET kind='interpretation',basis='The design' WHERE kind='decision'").execute(&trial.desk.raw).await?;
                    trial.refused(&lead, &result, owner_has(why)).await?;
                } else {
                    assert!(!trial.offer(&result, &nothing()).await?);
                    assert_eq!(trial.view(&result).await?.because, why);
                }
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn the_last_reviewer_of_a_flagged_change_waits_for_the_owner_in_either_order() -> Result<()> {
    for first in [1, 2] {
        let trial = Trial::open().await?;
        let reviews = [("Code", Some("Review")), ("Tests", Some("Review"))];
        trial
            .allow_reviews("codex", seen(1, false), &reviews)
            .await?;
        let task = trial.with_reviews(DESIGN, &reviews).await?;
        // Simulate the approved link. A decision needs only its existence.
        sqlx::query(
            "INSERT INTO change_flags(space,task,publication,line,binding)
            SELECT space,task,1,id,'{}' FROM lines WHERE task=?",
        )
        .bind(&task)
        .execute(&trial.desk.raw)
        .await?;
        let accept = Verdict::Accept {
            despite_checks: false,
        };
        let worker = trial.start(&task, 0).await?;
        let build = trial.end(&worker, &task, &[], Word::Clear).await?;
        trial.check(CheckState::Pass).await?;
        done(trial.decide(&build, &task, accept).await?);
        let peer = done(trial.desk.start_from(&task, first, &task).await?).worker;
        let other = trial.end(&peer, &task, &[], Word::Clear).await?;
        assert!(
            !trial.offer(&other, &nothing()).await?,
            "the other word is missing"
        );
        let reviewer = done(trial.desk.start_from(&task, 3 - first, &task).await?).worker;
        let last = trial.end(&reviewer, &task, &[], Word::Clear).await?;
        let lead = trial.lead_with(&last).await?;
        done(trial.decide(&other, &task, accept).await?);
        trial
            .refused(
                &lead,
                &last,
                owner_has("Check who gets this change when it goes live."),
            )
            .await?;
        assert_eq!(
            trial.decide(&last, &task, accept).await?,
            Tapped::Refused(Refusal::EffectsChanged)
        );
    }
    Ok(())
}
