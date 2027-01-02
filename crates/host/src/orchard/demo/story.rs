//! Plays what `story.json` tells, through the Host's own operations, as the owner of the demo would
//! have tapped. So nothing on the page can be in a state that the real thing does not reach.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::Duration,
};

use futures_util::future::try_join_all;
use serde::Deserialize;
use tokio::{
    sync::{oneshot, watch},
    time::sleep,
};

use super::{BEGAN, Demo, HOST, OVERRIDES, REVIEWED, REVIEWERS_COUNT};
use crate::{
    desk::{LogPart, OwnerDesk},
    orchard::{Orchard, Reply, SPACE, accounts::STAND_IN, upstream::Wants},
    secret,
    types::*,
};

const WORKFLOW: &str = "engineering/small-change";
const WEB: &str = "ridgeline-web";
/// Orchard starts nothing by itself on a Claude plan, so the Lead works on this one.
const LEAD: &str = "codex";
/// Little is left of its week, so an approval in [`WEB`] shows what the page says about that.
const USUAL: &str = "codex";

/// Whoever works says a real model, so that the owner sees what stands there with agents of their own.
fn asks(model: &str, effort: &str) -> Asks {
    Asks {
        model: Some(model.into()),
        effort: Some(effort.into()),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Story {
    pub projects: Vec<Project>,
    asked: Vec<Asked>,
    threads: Vec<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Project {
    /// Also of its folder.
    pub name: String,
    /// Which folder of the demo's files it is made of.
    pub files: String,
    /// The first commit.
    pub says: String,
    /// At the demo's GitHub.
    pub repository: String,
    checks: Vec<ToCheck>,
    try_it: Option<HowToTry>,
    initiatives: Vec<Goal>,
    tasks: Vec<ToDo>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToCheck {
    name: String,
    command: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Goal {
    name: String,
    goal: String,
    reached_when: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToDo {
    title: String,
    outcome: String,
    approach: String,
    acceptance: Vec<String>,
    scope: String,
    initiative: Option<String>,
    flag: Option<String>,
    /// The lines of the schedule in its design. The owner lets Orchard move the flag once it is linked.
    #[serde(default)]
    rollout: Vec<String>,
    #[serde(default)]
    waits: Vec<ToWait>,
    #[serde(default)]
    links: Vec<ToLink>,
    /// What the owner asked the Lead once it was that far.
    ask: Option<String>,
    /// Who works on it.
    account: String,
    /// What its workers are asked for. Without it the account takes its own default.
    asks: Option<Asks>,
    /// The owner went on after its first phase, without those that look at it once more.
    #[serde(default)]
    is_small: bool,
    /// The owner let its first phase start by itself, and Orchard may send that back so often. Then the
    /// task stands still only once nothing of that is left to do.
    tries: Option<i64>,
    /// How far it is when the owner sees it first.
    to: Stand,
    /// The same for the small world that tests begin with. Without it, the task is not in there.
    prepared: Option<Stand>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToWait {
    /// The title of the other task, in whatever project.
    on: String,
    #[serde(default = "first_phase")]
    step: StepKind,
    until: Point,
    why: String,
}

fn first_phase() -> StepKind {
    StepKind::Phase
}

/// Something outside that belongs to a task.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ToLink {
    /// As the owner would write it, see [`Story::named`].
    names: String,
    role: String,
    #[serde(default, rename = "allowChange")]
    allow_change: bool,
}

/// What the owner wrote to a Lead before.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Asked {
    project: String,
    text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Stand {
    /// Its design waits for the owner.
    Design,
    /// Its first phase starts by itself once nothing holds it back.
    Approved,
    Working,
    /// A question waits for the owner.
    Asks,
    /// The Lead answered, and the next worker waits for a tap.
    Continue,
    Result,
    Accepted,
    /// Its pull request is open.
    Open,
    Merged,
}

pub(super) fn story() -> &'static Story {
    static STORY: LazyLock<Story> = LazyLock::new(|| {
        let text = include_str!("../../../demo/story.json");
        serde_json::from_str(text).expect("a test reads this story")
    });
    &STORY
}

impl Story {
    /// Some names are known only once the demo has its folder.
    pub fn named(folder: &Path, text: &str) -> String {
        let began = fs::read_to_string(folder.join(BEGAN)).unwrap_or_default();
        let conversation = format!(
            "https://ridgeline.slack.com/archives/C0BOOKING/p{}",
            began.replace('.', "")
        );
        text.replace("{folder}", &folder.to_string_lossy())
            .replace("{conversation}", &conversation)
    }
}

#[cfg(test)]
impl Story {
    fn tasks(&self) -> impl Iterator<Item = &ToDo> {
        self.projects.iter().flat_map(|one| &one.tasks)
    }

    pub fn titles(&self) -> impl Iterator<Item = &str> {
        self.tasks().map(|task| &*task.title)
    }

    pub fn awaited(&self) -> impl Iterator<Item = &str> {
        let waits = self.tasks().flat_map(|task| &task.waits);
        waits.map(|wait| &*wait.on)
    }
}

impl ToDo {
    fn design(&self) -> String {
        let cases: Vec<_> = self
            .acceptance
            .iter()
            .map(|one| format!("- {one}"))
            .collect();
        let rollout = match &self.rollout[..] {
            [] => String::new(),
            lines => format!("\n## Rollout\n\n```rollout\n{}\n```\n", lines.join("\n")),
        };
        format!(
            "## Outcome\n\n{}\n\n## Approach\n\n{}\n\n## Acceptance\n\n{}\n\n## Scope\n\n{}\n{rollout}",
            self.outcome,
            self.approach,
            cases.join("\n"),
            self.scope
        )
    }
}

/// The owner of the demo, who taps like any other.
struct Visitor {
    orchard: Orchard,
    owner: String,
    /// All of the demo.
    folder: PathBuf,
    /// Tests know only one account.
    only: Option<&'static str>,
    /// How many tasks have a result by now.
    handed_in: watch::Sender<usize>,
}

impl Orchard {
    /// The small world that tests begin with: one project with a task in each state that waits for the
    /// owner. Without the things outside, because whoever goes on with the data elsewhere has other
    /// files of their artifact types. Some still work when it returns.
    pub async fn play(&self, demo: &Demo, owner: &str) -> Reply<()> {
        let visitor = Visitor {
            orchard: self.clone(),
            owner: owner.into(),
            folder: demo.folder().into(),
            only: Some(STAND_IN),
            handed_in: watch::Sender::new(0),
        };
        visitor.let_spend(STAND_IN).await?;
        let web = story().projects.iter().find(|one| one.name == WEB);
        let web = web.expect("the story has it");
        let project = visitor.add_project(web).await?;
        visitor.set_lead(&project).await?;
        let mut all = Vec::new();
        for told in &web.tasks {
            if let Some(stand) = told.prepared {
                all.push((visitor.new_task(&project, told).await?, told, stand));
            }
        }
        try_join_all(
            all.iter()
                .map(|(task, told, stand)| visitor.bring(task, told, *stand)),
        )
        .await
        .map(drop)
    }

    /// The whole story, in the background. The receiver hears when everything stands where the owner
    /// is to see it, and nothing moves any more but what they can watch.
    pub fn play_demo(&self, demo: &Demo, owner: &str) -> oneshot::Receiver<()> {
        let visitor = || Visitor {
            orchard: self.clone(),
            owner: owner.into(),
            folder: demo.folder().into(),
            only: None,
            handed_in: watch::Sender::new(0),
        };
        let (reviewers, tells) = (visitor(), visitor());
        self.until_closing("No rule waits for the reviewers", async move {
            reviewers.let_all_reviewers_count().await
        });
        let (tell, filled) = oneshot::channel();
        self.until_closing("The demo is not complete", async move {
            tells.tell().await?;
            let _ = tell.send(());
            Ok(())
        });
        filled
    }

    fn until_closing(
        &self,
        otherwise: &'static str,
        play: impl Future<Output = Reply<()>> + Send + 'static,
    ) {
        // On the heap, because all of it is more than the stack of a thread holds without optimizations.
        let play = Box::pin(play);
        self.spawn(|orchard| async move {
            let mut closing = orchard.closing.subscribe();
            let played = tokio::select! {
                played = play => played,
                _ = closing.wait_for(|closing| *closing) => return,
            };
            if let Err(refusal) = played {
                eprintln!("{otherwise}: {}", refusal.message);
            }
        });
    }
}

impl Visitor {
    fn tap() -> RequestId {
        let id = format!("demo-{}", secret::random::<16>());
        RequestId::try_from(id).expect("this is a good ID")
    }

    async fn tell(&self) -> Reply<()> {
        let story = story();
        for account in self.orchard.accounts().await? {
            self.let_spend(&account.id).await?;
        }
        let (tasks, ()) =
            tokio::try_join!(Box::pin(self.add_all()), Box::pin(self.agree_to_kinds()))?;
        let (projects, mut all) = tasks;
        for project in projects.values() {
            self.let_a_flag_go_on(project).await?;
        }
        let ids: BTreeMap<_, _> = (all.iter())
            .map(|(task, told)| (&*told.title, task.summary.id.clone()))
            .collect();
        for (task, told) in &mut all {
            *task = self.plan(task, told, &ids).await?;
        }
        for project in projects.values() {
            self.set_lead(project).await?;
        }
        if let Some(web) = projects.get(WEB) {
            self.set_agent(web).await?;
        }
        // Checks run one after the other. So the longest way goes first, and nobody waits for the
        // checks of a task that only asks something.
        let before = |told: &ToDo| {
            let first = |other: &&(Task, &ToDo)| match other.1.to {
                to if to >= Stand::Accepted => told.to < Stand::Accepted,
                to => to == Stand::Result && told.to < Stand::Result,
            };
            all.iter().filter(first).count()
        };
        let bring = async |task: &Task, told: &ToDo| {
            let (many, mut handed_in) = (before(told), self.handed_in.subscribe());
            let there = handed_in.wait_for(|now| *now >= many).await;
            drop(there.expect("this one sends it"));
            Box::pin(self.bring(task, told, told.to)).await?;
            if !told.rollout.is_empty() {
                Box::pin(self.let_its_flag_move(task)).await?;
            }
            match &told.ask {
                Some(text) => self.ask_lead(&task.summary.project_id, text).await,
                None => Ok(()),
            }
        };
        let tasks = all.iter().map(async |(task, told)| {
            let done = Box::pin(bring(task, told)).await;
            done.map_err(|why| Refusal::new(why.error, format!("{}: {}", told.title, why.message)))
        });
        let questions = story.asked.iter();
        let questions = questions.map(|one| self.ask_lead(&projects[&*one.project], &one.text));
        let threads = story.threads.iter().map(|texts| self.talk(texts));
        tokio::try_join!(
            try_join_all(tasks),
            try_join_all(questions),
            try_join_all(threads)
        )?;
        try_join_all(projects.values().map(|id| self.until_still(id))).await?;
        Ok(())
    }

    /// All of them first, because one can wait for another project's.
    async fn add_all(&self) -> Reply<(BTreeMap<&'static str, String>, Vec<(Task, &'static ToDo)>)> {
        let mut all = Vec::new();
        let mut projects = BTreeMap::new();
        for told in &story().projects {
            let id = self.add_project(told).await?;
            let goals = self.add_initiatives(&id, told).await?;
            for one in &told.tasks {
                let mut task = self.new_task(&id, one).await?;
                if let Some(name) = &one.initiative {
                    task = self.put_into(&goals[name], &task).await?;
                }
                all.push((task, one));
            }
            projects.insert(&*told.name, id);
        }
        Ok((projects, all))
    }

    /// The one account of the tests has no models.
    fn asks(&self, asks: Option<Asks>) -> Option<Asks> {
        asks.filter(|_| self.only.is_none())
    }

    fn account<'a>(&self, told: &'a str) -> &'a str {
        self.only.unwrap_or(told)
    }

    async fn let_spend(&self, account: &str) -> Reply<()> {
        let budget = SetBudget {
            request_id: Self::tap(),
            budget: BudgetChoice::NoLimit,
            was: Budget::NotSet,
            starts: None,
            goes_on: None,
            later: Some(true),
        };
        let done = self.orchard.set_budget(&self.owner, account, budget).await;
        done.map(drop)
    }

    async fn add_project(&self, told: &Project) -> Reply<String> {
        let (desk, owner) = (&self.orchard, &*self.owner);
        let folder = self.folder.join(&told.name);
        let found = desk.repository(&folder.to_string_lossy()).await?;
        let checks = told.checks.iter().map(|check| CheckCommand {
            name: check.name.clone(),
            command: check.command.clone(),
            loopback: None,
        });
        let new = NewProject {
            request_id: Self::tap(),
            name: told.name.clone(),
            repo: folder.to_string_lossy().into(),
            git: found.git,
            base: "main".into(),
            checks: checks.collect(),
            how_to_try: None,
        };
        let project = desk.add_project(owner, new).await?.id;
        if self.only.is_some() {
            return Ok(project);
        }
        let place = SetUpstream {
            request_id: Self::tap(),
            upstream: Some(UpstreamAt {
                host: HOST.into(),
                repository: told.repository.clone(),
                branch: "main".into(),
                opens: None,
            }),
            was: None,
        };
        desk.set_upstream(owner, &project, place).await?;
        if let Some(how) = &told.try_it {
            let how = SetHowToTry {
                request_id: Self::tap(),
                how_to_try: Some(how.clone()),
                was: None,
            };
            desk.set_how_to_try(owner, &project, how).await?;
        }
        Ok(project)
    }

    async fn add_initiatives(
        &self,
        project: &str,
        told: &Project,
    ) -> Reply<BTreeMap<String, String>> {
        let mut ids = BTreeMap::new();
        for one in &told.initiatives {
            let new = NewInitiative {
                request_id: Self::tap(),
                name: one.name.clone(),
                goal: one.goal.clone(),
                reached_when: one.reached_when.clone(),
                wanted_by: None,
            };
            let added = self
                .orchard
                .add_initiative(&self.owner, project, new)
                .await?;
            ids.insert(one.name.clone(), added.summary.id);
        }
        Ok(ids)
    }

    async fn set_lead(&self, project: &str) -> Reply<()> {
        let lead = SetLead {
            request_id: Self::tap(),
            account_id: Some(self.account(LEAD).into()),
            starts_itself: true,
            asks: self.asks(Some(asks("gpt-6.2-sol", "high"))),
            was: None,
            working: None,
        };
        self.orchard.set_lead(&self.owner, project, lead).await?;
        Ok(())
    }

    /// Otherwise a page proposes whoever worked last, and that changes while the owner looks around.
    async fn set_agent(&self, project: &str) -> Reply<()> {
        let set = SetAgent {
            request_id: Self::tap(),
            agent: Some(Agent {
                account_id: self.account(USUAL).into(),
                asks: self.asks(Some(asks("gpt-6.2-sol", "medium"))),
            }),
            was: None,
        };
        self.orchard.set_agent(&self.owner, project, set).await?;
        Ok(())
    }

    async fn new_task(&self, project: &str, told: &ToDo) -> Reply<Task> {
        let packs = OwnerDesk::packs(&self.orchard).await?;
        let mut flows = packs.into_iter().flat_map(|pack| pack.workflows);
        let flow = flows.find(|flow| flow.id == WORKFLOW);
        let new = NewTask {
            request_id: Self::tap(),
            title: told.title.clone(),
            outcome: told.outcome.clone(),
            workflow: WORKFLOW.into(),
            fingerprint: flow.map(|flow| flow.fingerprint).unwrap_or_default(),
            design: Story::named(&self.folder, &told.design()),
            draft: None,
            thread: None,
            initiative: None,
        };
        self.orchard.add_task(&self.owner, project, new).await
    }

    async fn put_into(&self, initiative: &str, task: &Task) -> Reply<Task> {
        let to = MoveTask {
            request_id: Self::tap(),
            was: None,
            initiative_id: Some(initiative.into()),
        };
        let id = &task.summary.id;
        self.orchard.move_task(&self.owner, id, to).await
    }

    async fn plan(&self, task: &Task, told: &ToDo, ids: &BTreeMap<&str, String>) -> Reply<Task> {
        if told.waits.is_empty() && told.flag.is_none() {
            return Ok(task.clone());
        }
        let first = &task.phase_details[0].name;
        let waits = told.waits.iter().map(|wait| NewWait {
            on: ids[&*wait.on].clone(),
            step: wait.step,
            phase: (wait.step == StepKind::Phase).then(|| first.clone()),
            until: wait.until,
            why: Some(wait.why.clone()),
        });
        let plan = SetPlan {
            request_id: Self::tap(),
            version: task.plan.version,
            flag: told.flag.clone(),
            waits: waits.collect(),
        };
        let id = &task.summary.id;
        self.orchard.set_plan(&self.owner, id, plan).await
    }

    /// Takes the task as far as the story wants it.
    async fn bring(&self, task: &Task, told: &ToDo, to: Stand) -> Reply<()> {
        // Polling all the phases and sending a pull request in the same frame overflows
        // a worker's stack in a debug build. Finish the phases before polling the send.
        Box::pin(self.play_phases(task, told, to)).await?;
        if to > Stand::Accepted {
            let pull = self.send(task).await?;
            if to == Stand::Merged {
                self.merge(&pull).await?;
                self.until_merged(task).await?;
            }
        }
        Ok(())
    }

    async fn play_phases(&self, task: &Task, told: &ToDo, to: Stand) -> Reply<()> {
        let account = self.account(&told.account);
        let asks = self.asks(told.asks.clone());
        let by_itself = to == Stand::Approved || told.tries.is_some();
        let approved = if to == Stand::Design {
            None
        } else {
            Some(Box::pin(self.approve(task, account, &asks, by_itself, told.tries)).await?)
        };
        // Approval changes what the link card promises. It must not land between reading and confirming it.
        if self.only.is_none() {
            let links = told
                .links
                .iter()
                .map(|link| Box::pin(self.link(task, link)));
            try_join_all(links).await?;
        }
        let Some(task) = approved else { return Ok(()) };
        if to == Stand::Approved {
            return Ok(());
        }
        if told.tries.is_some() {
            Box::pin(self.wait(&task, 0, |phase| is_proposed(phase) && !goes_back(phase))).await?;
        } else {
            self.start(&task, 0, account, &asks).await?;
        }
        if to == Stand::Working {
            let begun = |phase: &Phase| match phase.status {
                PhaseStatus::Working => phase.save.is_some(),
                status => status == PhaseStatus::Continue && phase.handoff_blocked.is_none(),
            };
            let now = Box::pin(self.wait(&task, 0, begun)).await?;
            let phase = &now.phase_details[0];
            return match phase.status {
                PhaseStatus::Continue => self.go_on(&now, phase, account, &asks).await,
                _ => Ok(()),
            };
        }
        let asks_or_ends = |phase: &Phase| {
            let answered = phase.status == PhaseStatus::Continue;
            phase.handoff_blocked.is_none()
                && (answered || phase.status == PhaseStatus::Asks || is_proposed(phase))
        };
        if to >= Stand::Result {
            let handed = |phase: &Phase| phase.result.is_some();
            Box::pin(self.wait(&task, 0, handed)).await?;
            self.handed_in.send_modify(|now| *now += 1);
        }
        loop {
            let now = Box::pin(self.wait(&task, 0, asks_or_ends)).await?;
            let phase = &now.phase_details[0];
            if phase.status == PhaseStatus::Continue && to > Stand::Continue {
                match self.go_on(&now, phase, account, &asks).await {
                    Err(refusal) if is_for_now(&refusal) => {}
                    done => done?,
                }
            } else if phase.status != PhaseStatus::Asks || self.asks_owner(&now) {
                break;
            }
            sleep(BETWEEN).await;
        }
        if to < Stand::Accepted {
            return Ok(());
        }
        for position in 0..task.phase_details.len() {
            if position > 0 {
                let now = Box::pin(self.orchard.task(&task.summary.id)).await?;
                self.start(&now, position, account, &asks).await?;
            }
            let done = Box::pin(self.wait(&task, position, is_proposed)).await?;
            Box::pin(self.accept(&done, position)).await?;
            if told.is_small {
                self.leave_out_the_rest(&task).await?;
                break;
            }
        }
        Ok(())
    }

    fn asks_owner(&self, task: &Task) -> bool {
        let open = |one: &HelpRequest| one.state == HelpState::Open && one.with == With::Owner;
        task.requests.iter().any(open)
    }

    async fn approve(
        &self,
        task: &Task,
        account: &str,
        asks: &Option<Asks>,
        by_itself: bool,
        tries: Option<i64>,
    ) -> Reply<Task> {
        let project = &task.summary.project_id;
        let first = ByItself {
            choices: None,
            agents: None,
            starts_from: self.orchard.project_view(project).await?.starts_from(),
            account_id: account.into(),
            phases: vec![SeenWorker {
                phase_id: task.phase_details[0].id.clone(),
                generation: 0,
            }],
            pause: None,
            pace: None,
            keep: None,
            signed_in: self.orchard.tools.who(account),
            before: StartsShown {
                number: 0,
                holds: false,
            },
            asks: asks.clone(),
            tries,
            checks_accept: None,
            request_checks: None,
            checks_shown: None,
        };
        let approval = Approval {
            reviews: None,
            behind: None,
            limits: None,
            access: None,
            effects: None,
            request_id: Self::tap(),
            revision: 1,
            newest: 1,
            publication: 0,
            accepted: None,
            plan: task.plan.version,
            closes: vec![],
            stops: vec![],
            outdates: vec![],
            left_out: None,
            review: None,
            without_review: None,
            starts_itself: by_itself.then_some(first),
            drafts: None,
            optional: None,
            rollouts: None,
            changes: None,
        };
        let id = &task.summary.id;
        Box::pin(self.orchard.approve(&self.owner, id, approval)).await
    }

    /// Another task can be merged meanwhile, and then this one starts from something newer. A busy
    /// computer can also be too slow for the look at what is merged, and Orchard says to try again.
    async fn start(
        &self,
        task: &Task,
        position: usize,
        account: &str,
        asks: &Option<Asks>,
    ) -> Reply<()> {
        let mut begun = Err(too_slow());
        for _ in 0..10 {
            let task = self.orchard.task(&task.summary.id).await?;
            let phase = &task.phase_details[position];
            let start = Start {
                warning: None,
                request_id: Self::tap(),
                account_id: account.into(),
                command_warning: None,
                signed_in: self.orchard.tools.who(account),
                publication: 1,
                plan: task.plan.version,
                generation: 0,
                base_commit: phase.base_commit.clone().unwrap_or_default(),
                earlier: phase.earlier.clone(),
                waiting: phase.waiting.iter().map(|one| one.id.clone()).collect(),
                pause: None,
                pace: None,
                asks: asks.clone(),
                keep: None,
                design: None,
            };
            begun = Box::pin(self.orchard.start(&self.owner, &phase.id, start)).await;
            match &begun {
                Err(refusal) if is_for_now(refusal) => sleep(BETWEEN).await,
                _ => break,
            }
        }
        begun.map(drop)
    }

    /// The next worker takes the Lead's answer.
    async fn go_on(
        &self,
        task: &Task,
        phase: &Phase,
        account: &str,
        asks: &Option<Asks>,
    ) -> Reply<()> {
        let run = phase.run.as_ref();
        let resume = Continue {
            warning: None,
            command_warning: None,
            request_id: Self::tap(),
            account_id: account.into(),
            signed_in: self.orchard.tools.who(account),
            publication: 1,
            plan: task.plan.version,
            generation: run.map_or(0, |run| run.generation),
            base_commit: phase.base_commit.clone().unwrap_or_default(),
            earlier: phase.earlier.clone(),
            waiting: phase.waiting.iter().map(|one| one.id.clone()).collect(),
            save: phase.save.as_ref().map_or(0, |save| save.number),
            set_aside: None,
            pause: None,
            pace: None,
            asks: asks.clone(),
            newer_base: None,
            design: None,
        };
        Box::pin(self.orchard.resume(&self.owner, &phase.id, resume)).await?;
        Ok(())
    }

    async fn accept(&self, shown: &Task, position: usize) -> Reply<()> {
        let phase = &shown.phase_details[position];
        let Some(result) = &phase.result else {
            return Ok(());
        };
        let seen = |check: &Check| SeenCheck {
            name: check.name.clone(),
            state: check.state,
            attempt: check.attempt,
        };
        let accept = ResultDecision {
            finishes: Some(shown.change.after_acceptance.is_some()),
            effects: shown
                .change
                .after_acceptance
                .as_ref()
                .map(|after| after.facts(super::super::owner::Acceptance::Plain)),
            request_id: Self::tap(),
            result_id: result.id.clone(),
            commit: result.commit.clone(),
            publication: result.publication,
            checks: phase.checks.iter().map(seen).collect(),
            despite_checks: None,
            decision: Verdict::Accept,
            findings: None,
            note: None,
            continues: None,
            sends: None,
        };
        let done = self.orchard.decide_result(&self.owner, &phase.id, accept);
        done.await.map(drop)
    }

    async fn leave_out_the_rest(&self, task: &Task) -> Reply<()> {
        let id = &task.summary.id;
        let shown = self.orchard.task(id).await?.change;
        let rest = shown.rest;
        let leave = LeaveOut {
            effects: shown
                .after_ending
                .map(|after| after.facts(super::super::owner::Acceptance::Ending)),
            request_id: Self::tap(),
            rest: rest.expect("its first phase is accepted"),
        };
        Box::pin(self.orchard.leave_out(&self.owner, id, leave)).await?;
        Ok(())
    }

    /// Opens the pull request as Orchard suggests it. Gives the ID of what it became.
    async fn send(&self, task: &Task) -> Reply<String> {
        let (desk, id) = (&self.orchard, &task.summary.id);
        let shown = desk.pull_request(id, None, None).await?;
        let send = SendPullRequest {
            request_id: Self::tap(),
            sends: shown.sends,
            instead: shown.instead,
            title: shown.title,
            text: shown.text,
            draft: shown.draft,
            wish: None,
        };
        desk.send_pull_request(&self.owner, id, send).await?;
        for _ in 0..TRIES {
            let artifacts = desk.task(id).await?.artifacts;
            let mut read = artifacts.iter().map(|one| &one.artifact);
            let pull = read.find(|one| one.kind_id == PULL_REQUEST && one.version.is_some());
            if let Some(pull) = pull {
                return Ok(pull.id.clone());
            }
            sleep(BETWEEN).await;
        }
        Err(too_slow())
    }

    async fn merge(&self, artifact: &str) -> Reply<()> {
        let (desk, owner) = (&self.orchard, &*self.owner);
        let now = desk.artifact(artifact).await?;
        let merge = now.can.iter().find(|one| one.name == "merge");
        let (Some(merge), Some(version)) = (merge, now.summary.version) else {
            return Err(Refusal::new(Problem::Failed, "Nobody can merge it."));
        };
        let text = |name: &str, value: &str| InputValue {
            name: name.into(),
            value: Scalar::Text(value.into()),
        };
        let act = ActOnArtifact {
            request_id: Self::tap(),
            action: merge.name.clone(),
            input: vec![text("method", "squash"), text("base", "main")],
            version,
            reading: now.summary.reading,
            shown: merge.shown.clone(),
            proposal: None,
            again_of: None,
            by_itself: None,
            retry_of: None,
        };
        desk.act(owner, artifact, act).await.map(drop)
    }

    /// Orchard looks at a repository once a minute, and the owner sees the demo before that.
    async fn until_merged(&self, task: &Task) -> Reply<()> {
        let desk = &self.orchard;
        let projects = desk.store.projects(SPACE).await?;
        let project = projects
            .iter()
            .find(|one| one.id == task.summary.project_id);
        let project = project.expect("the task is in it");
        for _ in 0..TRIES {
            let id = &task.summary.id;
            if desk.task(id).await?.summary.stage == TaskStage::Done {
                return Ok(());
            }
            desk.ask_pull_requests_now(project, [id.clone()].into())
                .await;
            desk.ask_upstream_soon(project, Wants::Anew).await;
            desk.look_for_merges(project).await;
            sleep(BETWEEN).await;
        }
        Err(too_slow())
    }

    /// The Lead begins and ends work at any moment, and then the tap is outdated or too early.
    async fn ask_lead(&self, project: &str, text: &str) -> Reply<()> {
        let desk = &self.orchard;
        for _ in 0..TRIES {
            let projects = desk.projects().await?;
            let lead = projects.into_iter().find(|one| one.id == project);
            let lead = lead.and_then(|one| one.lead);
            let run = lead.as_ref().and_then(|lead| lead.run.as_ref());
            let talk = desk.lead_talk(project, LogPart::default()).await?;
            let write = WriteToLead {
                warning: None,
                request_id: Self::tap(),
                text: Some(text.into()),
                thread: None,
                about: None,
                initiative: None,
                new_initiative: None,
                draft: None,
                account_id: LEAD.into(),
                signed_in: desk.tools.who(LEAD),
                generation: run.map_or(0, |run| run.generation),
                working: (lead.as_ref()).is_some_and(|lead| lead.status == LeadStatus::Working),
                newest: talk.last().map_or(0, |one| one.n),
                mark: talk
                    .last()
                    .and_then(|one| one.marks.last())
                    .map(|mark| mark.n),
                pause: None,
                interrupt: None,
                steer: None,
            };
            match desk.write_to_lead(&self.owner, project, write).await {
                Err(refusal) if is_for_now(&refusal) => sleep(BETWEEN).await,
                done => return done.map(drop),
            }
        }
        Err(too_slow())
    }

    async fn talk(&self, texts: &[String]) -> Reply<()> {
        let (desk, owner) = (&self.orchard, &*self.owner);
        let account = "claude";
        let asks = Some(asks("sonnet", "medium"));
        let signed_in = desk.tools.who(account);
        let mut thread: Option<Thread> = None;
        for text in texts {
            let now = match thread {
                None => {
                    let start = StartThread {
                        request_id: Self::tap(),
                        text: text.clone(),
                        account_id: account.into(),
                        signed_in: signed_in.clone(),
                        asks: asks.clone(),
                        folder: None,
                        git: None,
                        commit: None,
                    };
                    desk.start_thread(owner, start).await?
                }
                Some(before) => {
                    let write = WriteInThread {
                        request_id: Self::tap(),
                        text: Some(text.clone()),
                        account_id: account.into(),
                        signed_in: signed_in.clone(),
                        asks: asks.clone(),
                        generation: before.run.generation,
                        working: false,
                        newest: before.newest,
                        interrupt: None,
                        steer: None,
                    };
                    let id = &before.id;
                    desk.write_in_thread(owner, id, write).await?
                }
            };
            thread = Some(self.until_answered(&now).await?);
        }
        Ok(())
    }

    async fn until_answered(&self, thread: &Thread) -> Reply<Thread> {
        for _ in 0..TRIES {
            let now = OwnerDesk::thread(&self.orchard, &thread.id).await?;
            let over = now.status != LeadStatus::Working && !now.is_ending;
            if over && now.newest > thread.newest {
                return Ok(now);
            }
            sleep(BETWEEN).await;
        }
        Err(too_slow())
    }

    async fn agree_to_kinds(&self) -> Reply<()> {
        let (desk, owner) = (&self.orchard, &*self.owner);
        for kind in OwnerDesk::kinds(desk).await?.attached {
            let agree = AgreeToKind {
                request_id: Self::tap(),
                shown: kind.shown.clone(),
                over: None,
            };
            desk.agree_to_kind(owner, &kind.id, agree).await?;
            if kind.id == PULL_REQUEST {
                let different = SetOverride {
                    request_id: Self::tap(),
                    text: OVERRIDES.into(),
                    after: 0,
                    files: kind.shown,
                };
                desk.set_override(owner, &kind.id, different).await?;
            }
        }
        Ok(())
    }

    async fn link(&self, task: &Task, told: &ToLink) -> Reply<()> {
        let (desk, owner) = (&self.orchard, &*self.owner);
        let text = Story::named(&self.folder, &told.names);
        let known = desk.find_artifact(&text).await?;
        let Some(one) = known.found.into_iter().next() else {
            let why = known.problems.join(" ");
            return Err(Refusal::new(Problem::Failed, why));
        };
        let task_id = &task.summary.id;
        let place = one.place.as_deref().unwrap_or_default();
        let then = desk.would_act(task_id, &one.kind_id, &one.theirs, place);
        let then = then.await?;
        let link = LinkArtifact {
            ends_yes: None,
            by_itself: Some(then.by_itself),
            lead: Some(then.lead),
            worker: Some(then.worker),
            request_id: Self::tap(),
            kind_id: one.kind_id,
            theirs: one.theirs,
            place: one.place,
            task_id: task_id.clone(),
            role: told.role.clone(),
            wants: vec![],
            phase_id: None,
        };
        let mut artifact = desk.link_artifact(owner, link).await?;
        if !told.allow_change {
            return Ok(());
        }
        for _ in 0..TRIES {
            let link = artifact
                .summary
                .links
                .iter()
                .find(|link| &link.task_id == task_id);
            if let Some(link) = link
                && let Some(access) = &link.access
                && access.change == Some(false)
            {
                let allow = SetTaskAccess {
                    request_id: Self::tap(),
                    number: link.number,
                    shown: access.shown.clone(),
                    action: "change".into(),
                    allow: true,
                };
                match desk.set_task_access(owner, &link.id, allow).await {
                    Err(refusal) if matches!(refusal.error, Problem::Outdated) => {}
                    done => return done.map(drop),
                }
            }
            sleep(BETWEEN).await;
            artifact = desk.artifact(&artifact.summary.id).await?;
        }
        Err(too_slow())
    }

    /// As the page shows it once everything that the design names is linked and was read.
    async fn let_its_flag_move(&self, task: &Task) -> Reply<()> {
        let (desk, id) = (&self.orchard, &task.summary.id);
        for _ in 0..TRIES {
            let now = desk.task(id).await?;
            let plans = now.rollout_plans.as_ref();
            let plans = plans.map_or(&[][..], |all| &all.plans);
            if plans.iter().all(|plan| plan.missing.is_empty())
                && let Some(approved) = &now.design.publication
            {
                let new = LetMove {
                    request_id: Self::tap(),
                    publication: approved.number,
                    revision: approved.revision,
                    rollouts: (plans.iter())
                        .map(|plan| ReadPlan {
                            says: plan.says.clone(),
                            shown: plan.shown.clone().unwrap_or_default(),
                            before: plan.before.clone(),
                            reader: None,
                        })
                        .collect(),
                };
                match desk.let_move_by_owner(&self.owner, id, new).await {
                    Err(refusal) if is_for_now(&refusal) => {}
                    done => return done.map(drop),
                }
            }
            sleep(BETWEEN).await;
        }
        Err(too_slow())
    }

    /// As soon as somebody added this one, because an exception needs the artifact. Nothing merges it
    /// before that, because its tests end only once the file is there.
    async fn let_all_reviewers_count(&self) -> Reply<()> {
        let (desk, owner) = (&self.orchard, &*self.owner);
        let artifact = loop {
            // Only a reading says where it is, and what is different there.
            let all = desk.store.artifacts(SPACE).await?;
            let mut read = all.iter().filter(|one| one.reading > 0);
            if let Some(one) = read.find(|one| one.link.as_deref() == Some(REVIEWED)) {
                break desk.artifact(&one.id).await?;
            }
            sleep(Duration::from_millis(500)).await;
        };
        let merge = artifact.can.iter().find(|one| one.name == "merge");
        let link = artifact.summary.links.first();
        let (Some(merge), Some(link)) = (merge, link) else {
            return Err(Refusal::new(Problem::Failed, "Nobody can merge it."));
        };
        let rule = SetRule {
            request_id: Self::tap(),
            kind_id: artifact.summary.kind_id.clone(),
            action: merge.name.clone(),
            task_id: None,
            artifact_id: Some(artifact.summary.id.clone()),
            who: Some(WhoMay::ByItself),
            conditions: vec![],
            input: vec![],
            every_hours: None,
            when: Some("all_agreed".into()),
            again: Some(Again {
                tries: 3,
                minutes: 1,
            }),
            shown: merge.shown.clone(),
            number: 0,
        };
        let project = desk.task(&link.task_id).await?.summary.project_id;
        desk.set_rule(owner, &project, rule).await?;
        fs::write(self.folder.join(REVIEWERS_COUNT), "")
            .map_err(|error| Refusal::new(Problem::Failed, error.to_string()))?;
        let look = LookAgain {
            request_id: Self::tap(),
        };
        desk.look_again(owner, &artifact.summary.id, look).await?;
        Ok(())
    }

    /// The flag is off, so the owner sees this rule at work once they switch it on.
    async fn let_a_flag_go_on(&self, project: &str) -> Reply<()> {
        let (desk, owner) = (&self.orchard, &*self.owner);
        let kinds = OwnerDesk::kinds(desk).await?.attached;
        let flags = kinds.iter().find(|kind| kind.id == "orchard/flag-file");
        let steps = flags.and_then(|kind| {
            let mut actions = kind.actions.iter();
            Some((kind, actions.find(|one| one.name == "advance")?))
        });
        let (kind, steps) = steps.expect("the demo has this artifact type");
        let limit = |name: &str| InputLimit {
            name: name.into(),
            is: None,
            from: None,
            step: None,
            at_least: None,
            at_most: None,
        };
        let rule = SetRule {
            request_id: Self::tap(),
            kind_id: kind.id.clone(),
            action: steps.name.clone(),
            task_id: None,
            artifact_id: None,
            when: None,
            again: None,
            who: Some(WhoMay::ByItself),
            conditions: steps.suggests.clone(),
            input: vec![
                InputLimit {
                    is: Some(Scalar::Text("shown".into())),
                    ..limit("variant")
                },
                InputLimit {
                    from: Some("percent".into()),
                    step: Some(Scalar::Number(10.into())),
                    at_most: Some(Scalar::Number(100.into())),
                    ..limit("percent")
                },
            ],
            every_hours: Some(24),
            shown: steps.shown.clone(),
            number: 0,
        };
        desk.set_rule(owner, project, rule).await?;
        Ok(())
    }

    /// Nobody works in the project any more but those that the owner can watch, and no result waits for a check.
    async fn until_still(&self, project: &str) -> Reply<()> {
        let desk = &self.orchard;
        let watched = |task: &TaskSummary| {
            let mut told = story().projects.iter().flat_map(|one| &one.tasks);
            told.any(|one| one.title == task.title && one.to == Stand::Working)
        };
        let is_still = async || -> Reply<bool> {
            let projects = desk.projects().await?;
            let lead = projects.iter().find(|one| one.id == project);
            let lead = lead.and_then(|one| one.lead.as_ref());
            let busy = |lead: &Lead| {
                lead.status == LeadStatus::Working || lead.is_ending || !lead.waiting.is_empty()
            };
            if lead.is_some_and(busy) {
                return Ok(false);
            }
            for task in desk.project_tasks(project).await? {
                if watched(&task) {
                    continue;
                }
                let task = desk.task(&task.id).await?;
                // The checks of a result say what there is to decide. Those of a question do not.
                let rests = |phase: &Phase| match phase.status {
                    PhaseStatus::Working => false,
                    PhaseStatus::Asks | PhaseStatus::Continue => true,
                    _ => is_checked(phase),
                };
                if !task.phase_details.iter().all(rests) {
                    return Ok(false);
                }
            }
            Ok(true)
        };
        for _ in 0..TRIES {
            if is_still().await? {
                return Ok(());
            }
            sleep(BETWEEN).await;
        }
        Err(too_slow())
    }

    /// Until this phase of the task is like this. Gives the task as it is then.
    async fn wait(
        &self,
        task: &Task,
        position: usize,
        until: impl Fn(&Phase) -> bool,
    ) -> Reply<Task> {
        for _ in 0..TRIES {
            // Each wait in play_phases would otherwise reserve a full task read on the worker stack.
            let now = Box::pin(self.orchard.task(&task.summary.id)).await?;
            if until(&now.phase_details[position]) {
                return Ok(now);
            }
            sleep(BETWEEN).await;
        }
        Err(too_slow())
    }
}

const PULL_REQUEST: &str = "orchard/pull-request";
/// A busy computer may need long, and a demo that gave up would stay half empty.
const TRIES: usize = 1200;
const BETWEEN: Duration = Duration::from_millis(100);

fn too_slow() -> Refusal {
    Refusal::new(Problem::Failed, "Something in it took too long.")
}

/// Something changed under the tap, or has not ended yet.
fn is_for_now(refusal: &Refusal) -> bool {
    matches!(refusal.error, Problem::Outdated | Problem::Blocked)
}

fn is_checked(phase: &Phase) -> bool {
    let ended = |check: &Check| !matches!(check.state, CheckState::Waiting | CheckState::Running);
    phase.checks.iter().all(ended)
}

/// Orchard goes on with it by itself.
fn goes_back(phase: &Phase) -> bool {
    let next = phase.tries.as_ref().and_then(|tries| tries.next.as_ref());
    next.is_some_and(|next| matches!(next.is, TryStep::Later | TryStep::Again))
}

/// The owner can decide about its result.
fn is_proposed(phase: &Phase) -> bool {
    phase.status == PhaseStatus::Result && phase.handoff_blocked.is_none() && is_checked(phase)
}
