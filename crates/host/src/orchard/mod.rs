//! Joins the store, git, the agents' processes, the checks and the packs. This is the only place
//! that knows all of them, and it alone keeps them in step.
//!
//! The database is what is true. Work on files and processes is recorded before it starts or
//! right after it is done, always in an order that [`repair`] can finish after a crash.

mod accepts;
mod accounts;
mod acting;
mod agents_outside;
mod artifacts;
mod asks;
mod before_upgrade;
mod beforehand;
mod begin;
mod behind;
mod brief;
mod bundles;
mod came_back;
mod checks;
mod checks_accept;
mod confirmed;
mod conversations;
mod demo;
mod disk_room;
mod downloads;
mod drafts;
mod evidence;
pub(crate) mod fault;
mod first;
mod fits;
mod flag_ends;
mod follow;
mod found;
pub mod go_back;
mod holds;
mod incoming;
mod interrupts;
mod kinds;
mod kinds_copied;
mod kinds_different;
mod lead;
mod left_by_plugins;
mod limits;
mod lines;
mod lists;
mod log_readers;
mod may_create;
mod merges;
mod moments;
mod named_entries;
mod needs_person;
mod newer;
mod optional;
mod owner;
mod places;
mod plans;
mod previews;
mod programs;
mod projects;
mod readers;
mod reading;
mod repair;
mod resolve_start;
mod resume;
mod review_requests;
mod review_text;
mod reviews;
mod rollouts;
mod runs;
mod sending;
mod show;
mod steering;
mod step_plan;
mod storage;
mod threads;
mod tool_logs;
mod trials;
mod unsaved;
mod upstream;
mod who_may;
mod worker;
mod workflows;

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    ffi::OsStr,
    io,
    ops::Deref,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use orchard_store::{AccountView, OfPlugin, ProjectView, Store, Worker};
use tokio::{
    sync::{Notify, watch},
    task::JoinHandle,
};

pub use demo::Demo;
pub use previews::PREVIEW_PORTS;
#[cfg(test)]
pub(crate) use runs::{DESIGN_REVIEWER, DESIGNER, LEAD, LOGS, THREAD, WORKER};

use crate::{
    Feed, Host, HostKey, RoomTools,
    by_use::{All, BY_USE, Is, Kept, Tokens},
    desk::Reply,
    guard::unless_cut_off,
    panel::Panels,
    types::{Changed, Problem, Refusal},
};
use accounts::{Ask, Tools};
use places::Places;

/// One Host works for one owner, who has one space.
const SPACE: &str = "home";

/// How often to look for questions a Lead had too long and branches the owner's repository does
/// not have.
const TICK: Duration = Duration::from_secs(5);
/// How often to look at everything that nobody told Orchard about.
const SWEEP: Duration = Duration::from_secs(60);

/// How long an owner waits for a tool to say whether it is ready. The page gives up after 40
/// seconds without an answer.
const PATIENCE: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 30 });

pub struct Options {
    /// Orchard's data folder, as a real path that this process holds alone.
    pub data: PathBuf,
    /// This program, which also is the guard, the bridge, the leash and the stand-in.
    pub program: PathBuf,
    /// Each is a pack or a folder of packs.
    pub packs: Vec<PathBuf>,
    /// Private folders that the owner attached. A pack in one is text, and nothing else counts yet.
    pub bundles: Vec<PathBuf>,
    /// The pack that comes with Orchard. How to work in a run is only ever read from here.
    pub own_pack: PathBuf,
    /// The folder of the `run-checks` extension.
    pub run_checks: PathBuf,
    /// The artifact types that come with Orchard, one in each folder. It can be missing.
    pub own_kinds: PathBuf,
    /// `PATH` for agents and checks.
    pub path: String,
    /// Offers the stand-in, which follows the scripts in this folder.
    pub stand_in: Option<PathBuf>,
    /// The folder of a demo. It takes no repository outside of it, and only stand-ins work there.
    pub demo: Option<PathBuf>,
}

/// Everything behind the Host. Copies share it.
#[derive(Clone)]
pub struct Orchard(Arc<Parts>);

pub struct Parts {
    store: Store,
    places: Places,
    options: Options,
    tools: Tools,
    programs: programs::Programs,
    /// See [`left_by_plugins::products`].
    products: BTreeMap<String, String>,
    /// The owner looked for an agent that a plugin started.
    looked_after: watch::Sender<()>,
    disk_room: disk_room::DiskRoom,
    /// One change of the owner at a time, so what the Host compared still holds when the store
    /// makes the change.
    owner_turn: Arc<tokio::sync::Mutex<()>>,
    live: runs::Live,
    tokens: Tokens,
    /// Why a run could not be finished, as its log says already.
    said: Mutex<HashSet<(Worker, String)>>,
    checks: checks::Checks,
    /// Where the panels of the artifact types are, as long as this Host runs.
    panels: Panels,
    /// One at a time, so that a file which nothing shows in the end can be removed again.
    attaching: tokio::sync::Mutex<()>,
    artifacts: artifacts::Looks,
    /// The logs that agents read right now. They are nowhere else.
    reads_logs: log_readers::Kept,
    /// The rollouts that go on by themselves right now.
    moving: Mutex<BTreeSet<String>>,
    /// The files that have the name of a flag, by its rollout.
    flag_names: Mutex<HashMap<String, flag_ends::Named>>,
    /// Those whose logs somebody gets now.
    fetching: Mutex<BTreeSet<String>>,
    lead_model_waits: Mutex<BTreeMap<String, beforehand::WaitReason>>,
    log_model_waits: Mutex<BTreeMap<String, beforehand::WaitReason>>,
    /// Something can be read now that could not be read before.
    look_soon: Notify,
    /// Something happened that an artifact type may want to hear.
    moments_soon: Notify,
    /// The projects whose new results Orchard looks at for the Lead.
    offering: checks::OneEach,
    trials: trials::Trials,
    previews: previews::Previews,
    storage: storage::Known,
    /// When each connected tool read last, in Unix milliseconds, by its ID.
    readers_used: Mutex<HashMap<String, i64>>,
    heads: Mutex<HashMap<String, projects::Head>>,
    upstreams: Mutex<HashMap<String, upstream::Asked>>,
    /// The try of each half one that can still arrive, and when it ended.
    settling: Mutex<HashMap<String, (i64, tokio::time::Instant)>>,
    /// The tries that ended half, and of which nobody could find out more after waiting long enough.
    unsure: Mutex<HashMap<String, i64>>,
    creating: may_create::Tries,
    /// The changes that the owner accepts and sends with one tap, until the sending is on record.
    accepting: Mutex<Arc<sending::Accepting>>,
    /// How often an artifact type did not find an opened one, and when it was asked last.
    linking: Mutex<HashMap<String, (u32, tokio::time::Instant)>>,
    /// How asking about each opened pull request went.
    followed: Mutex<HashMap<String, follow::Followed>>,
    /// When GitHub first said of what was sent that it is merged, by the ID of the record.
    merged_since: Mutex<HashMap<String, Instant>>,
    /// Until when each project was searched for merges.
    searched: Mutex<HashMap<String, merges::Searched>>,
    looked: Mutex<HashMap<String, Arc<tokio::sync::Mutex<merges::Looked>>>>,
    /// The newest look at a pull request in each project, for a while.
    offered: Mutex<HashMap<String, Arc<reviews::Offered>>>,
    /// The last look for merges in each project that ended.
    looks: Mutex<HashMap<String, merges::Look>>,
    /// The last answer in each project.
    fits: Mutex<HashMap<String, (fits::Sides, fits::Fits)>>,
    /// What git is asked about the newer base of each phase.
    would_bring: Mutex<HashMap<String, newer::Asking>>,
    /// When a start of a task was tried for which a repository was too slow, until the next try.
    too_slow: Mutex<HashMap<(String, first::StartedBy), tokio::time::Instant>>,
    /// A worker can stop before or after acceptance. Keep a wakeup even during removal.
    forget_soon: Notify,
    /// Git locks a file while it makes a copy or reads a branch, and refuses a second one.
    copies: tokio::sync::Mutex<HashMap<PathBuf, orchard_runner::Project>>,
    reading_head: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Shared by whoever looks into the folders of a project, and taken alone by the tap that deletes it.
    looking: Mutex<HashMap<String, Arc<tokio::sync::RwLock<()>>>>,
    /// A tap and the sweep take turns, so that one result gets one branch.
    giving: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Why a phase that should start by itself does not, by phase, with its task.
    stuck: Mutex<BTreeMap<String, (String, beforehand::WaitReason)>>,
    /// Since when a phase waits for the end of a worker that nobody has confirmed.
    unconfirmed: Mutex<BTreeMap<String, tokio::time::Instant>>,
    /// Results whose comparison or branch write is already under way.
    comparing: Mutex<HashSet<String>>,
    /// The runs that the owner interrupted, as long as somebody waits for their end.
    interrupted: Mutex<HashSet<runs::Key>>,
    /// Phases that were to go on after a limit, and what the tools said against it, see [`limits`].
    asked_in_vain: Mutex<BTreeMap<String, limits::InVain>>,
    /// Something changed, so a phase may start by itself now.
    maybe_free: Notify,
    places_changed: watch::Sender<()>,
    /// Set once the Host listens.
    outside: OnceLock<Outside>,
    news: Notify,
    /// Each piece of work in the background holds a receiver of this.
    work: watch::Sender<()>,
    closing: watch::Sender<bool>,
}

struct Outside {
    port: u16,
    key: HostKey,
    feed: Arc<Feed>,
    /// For runs whose own network leads only here and to their gateway.
    tools: RoomTools,
}

impl Deref for Orchard {
    type Target = Parts;

    fn deref(&self) -> &Parts {
        &self.0
    }
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// As one word of a shell.
fn quoted(word: &OsStr) -> String {
    let word = word.to_string_lossy();
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-=+:,@".contains(c);
    match !word.is_empty() && word.chars().all(plain) {
        true => word.into(),
        false => format!("'{}'", word.replace('\'', r"'\''")),
    }
}

/// Git, processes and files block, so they get a thread of their own.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Reply<T> {
    let done = unless_cut_off(tokio::task::spawn_blocking(work)).await;
    done.map_err(|_| Refusal::new(Problem::Failed, "Orchard could not finish this."))
}

/// The same for the runner's steps.
async fn runner<T: Send + 'static>(
    work: impl FnOnce() -> orchard_runner::Result<T> + Send + 'static,
) -> Reply<T> {
    Ok(blocking(work).await??)
}

impl From<orchard_store::Error> for Refusal {
    fn from(error: orchard_store::Error) -> Self {
        if let orchard_store::Error::Configuration(why) = &error
            && why.is::<orchard_core::project_limits::Wait>()
        {
            return Self {
                project_limit: Some(true),
                ..Self::new(Problem::Blocked, why.to_string())
            };
        }
        if orchard_store::is_busy(&error) {
            let why = "Orchard was too busy to write this down. Try the same again in a minute.";
            return Self::new(Problem::Busy, why);
        }
        let message = match error {
            // It says itself what to do.
            orchard_store::Error::Configuration(why) => why.to_string(),
            error => format!("Orchard's database did not take this: {error}."),
        };
        Self::new(Problem::Failed, message)
    }
}

impl From<orchard_runner::Error> for Refusal {
    fn from(error: orchard_runner::Error) -> Self {
        let problem = match error {
            orchard_runner::Error::Refused(_) | orchard_runner::Error::NoRoom(_) => {
                Problem::Blocked
            }
            orchard_runner::Error::Moved(_) | orchard_runner::Error::Failed(_) => Problem::Failed,
        };
        Self::new(problem, sentence(&error.to_string()))
    }
}

impl From<io::Error> for Refusal {
    fn from(error: io::Error) -> Self {
        Self::new(Problem::Failed, sentence(&error.to_string()))
    }
}

/// Other parts leave out the full stop.
fn sentence(text: &str) -> String {
    let text = text.trim_end();
    if text.ends_with(['.', '!', '?', ':']) {
        text.into()
    } else {
        format!("{text}.")
    }
}

fn check_sign_in(change: &orchard_store::CheckSignIn) -> String {
    use orchard_store::CheckSignIn;
    match change {
        CheckSignIn::Earlier => {
            "Orchard doesn't know who was signed in when you allowed this. Check and tap Continue."
                .into()
        }
        CheckSignIn::SignedOut(name) => {
            format!("{name} signed out. Check who is signed in and tap Continue.")
        }
        CheckSignIn::Another(name) => format!(
            "Somebody else is signed in to {name}. Check who is signed in and tap Continue."
        ),
    }
}

impl Orchard {
    /// Opens the data and makes the tools known. Nothing runs yet. The caller holds the lock on the
    /// data folder, so there is no other Host.
    pub async fn open(options: Options) -> Reply<Self> {
        let places = Places::open(&options.data)?;
        if go_back::broke_off(&places) {
            let why = format!(
                "Going back to older data broke off. Run this again, and it ends that: {}",
                go_back::command(&options.program, places.root())
            );
            return Err(Refusal::new(Problem::Blocked, why));
        }
        let copy = before_upgrade::copy(&places, &options.program).await?;
        fault::point("data copied");
        let store = Store::open(&places.database()).await?;
        fault::point("data opened");
        if let Some(copy) = copy {
            copy.drop_older().await?;
        }
        store.forget_reads().await?;
        store.stopped_sending().await?;
        let stand_in = options.stand_in.as_deref();
        let stand_in = stand_in.map(|scripts| (&*options.program, scripts));
        // Only then it is certain that the owner took away every account that is not there.
        let mut knows_all = true;
        let mut tools = match stand_in.filter(|_| options.demo.is_some()) {
            Some((program, scripts)) => Tools::of_demo(program, scripts),
            None => {
                let kept = Kept::of(&options.data).and_then(|kept| kept.read());
                let (by_use, unread) = match kept {
                    Ok(all) => (all, None),
                    Err(error) => (All::default(), Some(sentence(&error.to_string()))),
                };
                if let Some(why) = &unread {
                    eprintln!("Orchard starts without the accounts that are paid by use. {why}");
                }
                for one in &by_use.unusable {
                    eprintln!("Nothing starts on the account {}. {}", one.name, one.why);
                }
                let is_unknown = by_use.unusable.iter().any(|one| one.is == Is::Unknown);
                knows_all = unread.is_none() && !is_unknown;
                let mut tools = Tools::new(
                    &options.path,
                    &options.data,
                    stand_in,
                    &options.program,
                    &by_use,
                );
                tools.unread = unread;
                tools
            }
        };
        if knows_all {
            let by_use = tools.all().map(|one| one.id);
            let by_use: Vec<_> = by_use.filter(|id| id.starts_with(BY_USE)).collect();
            store.forget_by_use(SPACE, BY_USE, &by_use).await?;
        }
        let of_plugins = store.of_plugins(SPACE).await?;
        let products = left_by_plugins::products(&of_plugins);
        let there = store.accounts(SPACE).await?;
        for OfPlugin {
            account,
            plugin,
            product,
        } in of_plugins
        {
            let product = product.unwrap_or_else(|| left_by_plugins::of_plugin(&plugin));
            tools.through.insert(account, product);
        }
        for mut one in tools.all() {
            if one.is_unread {
                // What the owner allowed waits until its settings can be compared again.
                if there.iter().any(|known| known.id == one.id) {
                    continue;
                }
                one.by_use = Some("");
            }
            let known =
                store.know_account(SPACE, one.id, one.name, one.kind, one.itself, one.by_use);
            known.await?;
        }
        let orchard = Self(Arc::new(Parts {
            store,
            places,
            options,
            tools,
            programs: programs::Programs::default(),
            products,
            looked_after: watch::Sender::new(()),
            disk_room: disk_room::DiskRoom::default(),
            owner_turn: Arc::default(),
            live: runs::Live::default(),
            tokens: Tokens::default(),
            said: Mutex::default(),
            panels: Panels::default(),
            attaching: tokio::sync::Mutex::default(),
            artifacts: artifacts::Looks::default(),
            reads_logs: log_readers::Kept::default(),
            moving: Mutex::default(),
            flag_names: Mutex::default(),
            fetching: Mutex::default(),
            lead_model_waits: Mutex::default(),
            log_model_waits: Mutex::default(),
            look_soon: Notify::new(),
            moments_soon: Notify::new(),
            checks: checks::Checks::default(),
            offering: checks::OneEach::default(),
            trials: trials::Trials::default(),
            previews: previews::Previews::default(),
            storage: storage::Known::default(),
            readers_used: Mutex::default(),
            heads: Mutex::default(),
            upstreams: Mutex::default(),
            settling: Mutex::default(),
            unsure: Mutex::default(),
            creating: may_create::Tries::default(),
            accepting: Mutex::default(),
            linking: Mutex::default(),
            followed: Mutex::default(),
            merged_since: Mutex::default(),
            searched: Mutex::default(),
            looked: Mutex::default(),
            offered: Mutex::default(),
            looks: Mutex::default(),
            fits: Mutex::default(),
            would_bring: Mutex::default(),
            too_slow: Mutex::default(),
            forget_soon: Notify::new(),
            copies: tokio::sync::Mutex::default(),
            reading_head: Mutex::default(),
            looking: Mutex::default(),
            giving: Mutex::default(),
            stuck: Mutex::default(),
            unconfirmed: Mutex::default(),
            comparing: Mutex::default(),
            interrupted: Mutex::default(),
            asked_in_vain: Mutex::default(),
            maybe_free: Notify::new(),
            places_changed: watch::Sender::new(()),
            outside: OnceLock::new(),
            news: Notify::new(),
            work: watch::Sender::new(()),
            closing: watch::Sender::new(false),
        }));
        orchard.all_kinds().await?;
        Ok(orchard)
    }

    /// The Host listens now, so workers can reach it. Call [`Orchard::repair`] before this.
    pub async fn begin(&self, host: &Host<Self>, key: HostKey) -> Reply<()> {
        let outside = Outside {
            port: host.port(),
            key,
            feed: host.feed(),
            tools: host.tools_of_own_runs(),
        };
        if self.outside.set(outside).is_err() {
            return Err(Refusal::new(Problem::Failed, "Orchard already runs."));
        }
        self.tools.listens_at(host.port());
        self.tell_readers().await?;
        self.store.end_old_drafts().await?;
        self.drop_unfinished_copies().await;
        let cursor = self.store.changes(SPACE, None).await?.cursor;
        self.spawn(|orchard| orchard.tell(cursor));
        self.spawn(|orchard| async move {
            if let Err(refusal) = orchard.settle_cut_off().await {
                eprintln!("What came of an action is not known: {}", refusal.message);
            }
        });
        self.spawn(Self::look_after);
        self.spawn(Self::watch_conversations);
        self.spawn(Self::start_what_is_approved);
        self.spawn(Self::tell_the_kinds);
        self.ask_tools(Ask::Often);
        self.go_on_after_interrupts().await?;
        for project in self.store.projects(SPACE).await? {
            self.check(&project.id);
            // The last Host can have died before it did this.
            if project.lead.is_some_and(|lead| !lead.waiting.is_empty()) {
                self.spawn(|orchard| async move { orchard.wake_lead(&project.id).await });
            }
        }
        Ok(())
    }

    /// Orchard stops. Requests that wait for the database hear that, before their time is up.
    pub fn hurry(&self) {
        self.store.hurry();
        self.tools.stop_reading();
    }

    /// Stops every agent and check, keeps unfinished edits and lets go of the database. False
    /// means that something was still running after `limit`. The next start looks after that.
    pub async fn close(&self, limit: Duration) -> bool {
        self.closing.send_replace(true);
        self.tools.stop_reading();
        self.news.notify_waiters();
        self.stop_all();
        self.tokens.stop();
        self.artifacts.stop();
        tokio::time::timeout(limit, self.work.closed())
            .await
            .is_ok()
    }

    fn is_closing(&self) -> bool {
        *self.closing.borrow()
    }

    /// Work that goes on after a request was answered. [`Orchard::close`] waits for it.
    fn spawn<F>(&self, work: impl FnOnce(Self) -> F) -> JoinHandle<()>
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let held = self.work.subscribe();
        let work = work(self.clone());
        tokio::spawn(async move {
            work.await;
            drop(held);
        })
    }

    /// Something was stored. Open pages hear about it soon.
    fn changed(&self) {
        self.news.notify_one();
    }

    /// Passes on what the store says has changed. The store's cursor is the truth, so nothing is
    /// missed if a caller forgets to say so, only later.
    async fn tell(self, mut cursor: i64) {
        let mut closing = self.closing.subscribe();
        loop {
            tokio::select! {
                () = self.news.notified() => {}
                () = tokio::time::sleep(Duration::from_secs(1)) => {}
                _ = closing.wait_for(|closing| *closing) => return,
            }
            let Ok(changes) = self.store.changes(SPACE, Some(cursor)).await else {
                continue;
            };
            if changes.cursor == cursor {
                continue;
            }
            cursor = changes.cursor;
            if changes.everything || !changes.projects.is_empty() || !changes.tasks.is_empty() {
                self.places_changed.send_replace(());
            }
            self.maybe_free.notify_one();
            self.moments_soon.notify_one();
            let lists = [
                &changes.tasks,
                &changes.projects,
                &changes.threads,
                &changes.artifacts,
            ];
            let nothing = lists.iter().all(|list| list.is_empty());
            // Empty lists only mean everything, so an empty change must not be sent.
            if changes.everything {
                self.everything_changed();
            } else if !nothing && let Some(outside) = self.outside.get() {
                outside.feed.changed(Changed {
                    tasks: changes.tasks,
                    projects: changes.projects,
                    threads: changes.threads,
                    artifacts: changes.artifacts,
                });
            }
            // Agents can write many lines in a moment.
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// For what the store knows nothing about, so it cannot tell the page.
    fn tell_project(&self, project: &str) {
        if let Some(outside) = self.outside.get() {
            outside.feed.changed(Changed {
                projects: vec![project.into()],
                ..Changed::default()
            });
        }
    }

    fn everything_changed(&self) {
        if let Some(outside) = self.outside.get() {
            outside.feed.changed(Changed::default());
        }
    }

    /// What has to happen without anyone asking.
    async fn look_after(self) {
        let mut closing = self.closing.subscribe();
        let tick = fault::limit("look around", TICK);
        let mut swept: Option<tokio::time::Instant> = None;
        let mut giving: Option<JoinHandle<()>> = None;
        let mut looking: Option<JoinHandle<()>> = None;
        let mut cleaned: Option<tokio::time::Instant> = None;
        let mut cleaning: Option<JoinHandle<()>> = None;
        let sweep = fault::limit("sweep", SWEEP);
        let clean = fault::limit("clean up", orchard_core::room::LOOK);
        loop {
            self.stop_overdue_leads().await;
            self.start_what_waits_for_room();
            self.throw_away_old_drafts().await;
            self.wake_snoozed().await;
            self.ask_tools(Ask::Due);
            let due = self.tools.to_ask(Ask::Waiting);
            if !due.is_empty() {
                match self.store.waiting_for_sign_in(SPACE).await {
                    Ok(waiting) => {
                        for id in due.into_iter().filter(|id| waiting.contains(*id)) {
                            self.begin_to_ask(id, Ask::Waiting);
                        }
                    }
                    Err(error) => {
                        eprintln!("Could not check which starts wait for a sign-in: {error}")
                    }
                }
            }
            if let Err(refusal) = self.look_outside().await {
                eprintln!("What is outside could not be read: {}", refusal.message);
            }
            if let Err(refusal) = self.move_flags().await {
                eprintln!("The flags could not be looked up: {}", refusal.message);
            }
            self.watch_ends_soon();
            if swept.is_none_or(|at| at.elapsed() >= sweep) {
                swept = Some(tokio::time::Instant::now());
                if giving.as_ref().is_none_or(JoinHandle::is_finished) {
                    let give = |orchard: Self| async move { orchard.give_all_accepted().await };
                    giving = Some(self.spawn(give));
                }
                if looking.as_ref().is_none_or(JoinHandle::is_finished) {
                    let look = |orchard: Self| async move { orchard.look_everywhere().await };
                    looking = Some(self.spawn(look));
                }
                self.forget_old_tool_logs().await;
                self.forget_soon.notify_one();
                if let Err(refusal) = self.settle_loose().await {
                    eprintln!(
                        "Unfinished runs could not be looked up: {}",
                        refusal.message
                    );
                }
                self.tidy_again().await;
                if let Err(refusal) = self.go_on_after_interrupts().await {
                    eprintln!("Interrupts could not be looked up: {}", refusal.message);
                }
            }
            if cleaned.is_none_or(|at| at.elapsed() >= clean)
                && cleaning.as_ref().is_none_or(JoinHandle::is_finished)
            {
                cleaned = Some(tokio::time::Instant::now());
                cleaning = Some(self.spawn(Self::clean_up));
            }
            tokio::select! {
                () = tokio::time::sleep(tick) => {}
                () = self.look_soon.notified() => {}
                _ = closing.wait_for(|closing| *closing) => return,
            }
        }
    }

    fn ask_tools(&self, when: Ask) {
        for id in self.tools.to_ask(when) {
            self.begin_to_ask(id, when);
        }
    }

    /// Pages hear about the answer, whoever still waits for it. Closing does not wait: it changes
    /// nothing, and the tool ends by itself.
    fn begin_to_ask(&self, id: &str, when: Ask) -> JoinHandle<()> {
        let id = id.to_owned();
        self.spawn(|orchard| async move {
            let mut closing = orchard.closing.subscribe();
            tokio::select! {
                asked = orchard.ask_and_tell(&id, when) => if let Err(refusal) = asked {
                    eprintln!("{id} could not be asked: {}", refusal.message);
                },
                _ = closing.wait_for(|closing| *closing) => {}
            }
        })
    }

    async fn ask_and_tell(&self, id: &str, when: Ask) -> Reply<()> {
        let Some(observation) = self.tools.observation(id) else {
            return Ok(());
        };
        let mut pending = match when {
            Ask::Now => observation.lock().await,
            _ => match observation.try_lock() {
                Ok(guard) => guard,
                Err(_) => return Ok(()),
            },
        };
        if let Some(earlier) = pending.clone() {
            self.store.observed_person(SPACE, id, earlier).await?;
            *pending = None;
            self.everything_changed();
            self.maybe_free.notify_one();
        }
        let (orchard, tool, at) = (self.clone(), id.to_owned(), self.store.now().await?);
        // Whether an account can be used is not in the store.
        let (changed, sign_in) = blocking(move || orchard.tools.observe(&tool, when, &at)).await?;
        if changed
            || (when == Ask::Waiting && matches!(sign_in, Some(orchard_store::SignIn::In(_))))
        {
            if let Some(sign_in) = sign_in {
                *pending = Some(sign_in.clone());
                self.store.observed_person(SPACE, id, sign_in).await?;
                *pending = None;
                if when == Ask::Waiting {
                    self.name_when_asked(id).await?;
                }
            }
            self.everything_changed();
            // The owner may have signed in again.
            self.maybe_free.notify_one();
        }
        Ok(())
    }

    /// No request waits for this: a browser has few connections, and a tool that hangs would take
    /// them from everything else on the page. Closing waits, because it ends the tool.
    fn begin_to_read_left(&self, id: &str, begins: accounts::Begins, at: String) {
        let id = id.to_owned();
        self.spawn(|orchard| async move {
            let one = orchard.clone();
            if let Err(refusal) = blocking(move || one.tools.read_left(&id, begins, at)).await {
                eprintln!("What is left could not be read: {}", refusal.message);
            }
            orchard.everything_changed();
        });
    }

    /// Asks the tool now and waits for the answer, but not longer than a page does.
    async fn ask_in_time(&self, id: &str) {
        let asked = self.begin_to_ask(id, Ask::Now);
        let _ = tokio::time::timeout(PATIENCE, asked).await;
    }

    /// Before a worker starts, the tool has to say that it is ready if it did not do so a moment
    /// ago. This can take long, so call it before any lock.
    async fn ask_before_start(&self, id: &str) -> Reply<()> {
        if self.tools.is_fresh(id) {
            return Ok(());
        }
        self.ask_right_now(id).await
    }

    /// The same, but an answer from a moment ago is not enough.
    async fn ask_right_now(&self, id: &str) -> Reply<()> {
        let called = Instant::now();
        self.ask_in_time(id).await;
        match self.tools.why_still_unsure(id, called) {
            Some(why) => Err(Refusal::new(Problem::Blocked, why)),
            None => Ok(()),
        }
    }

    async fn confirm_sign_in(
        &self,
        tap: orchard_store::Tap<'_>,
        account: &str,
    ) -> Reply<Option<String>> {
        if !tap.sign_ins.iter().any(|(id, _)| id == account) {
            return Err(owner::refused(orchard_store::Refusal::Outdated));
        }
        self.ask_right_now(account).await?;
        self.usable(account).await?;
        let name = self.name_when_asked(account).await?;
        fault::point("sign-in read");
        Ok(name)
    }

    async fn accounts_on_current_plans(&self) -> Reply<Vec<AccountView>> {
        Ok(self
            .store
            .accounts_for(SPACE, |id| self.tools.who(id))
            .await?)
    }

    async fn account(&self, id: &str) -> Reply<AccountView> {
        let accounts = self.accounts_on_current_plans().await?;
        let found = accounts.into_iter().find(|account| account.id == id);
        found.ok_or_else(|| nothing_here("account"))
    }

    async fn project_view(&self, id: &str) -> Reply<ProjectView> {
        let projects = self.store.projects(SPACE).await?;
        match projects.into_iter().find(|project| project.id == id) {
            Some(found) => Ok(found),
            None if self.store.is_archived(SPACE, id).await? => Err(owner::archived(id)),
            None => Err(nothing_here("project")),
        }
    }

    /// The Lead's list with this number, if it is for this project.
    async fn proposal_of(&self, project: &str, number: i64) -> Reply<orchard_store::ProposalView> {
        let view = self.store.proposal(SPACE, number).await?;
        let view = view.filter(|view| view.project == project);
        let view = view.ok_or_else(|| nothing_here("list"))?;
        self.project_view(project).await?;
        Ok(view)
    }

    async fn account_names(&self) -> Reply<BTreeMap<String, String>> {
        let accounts = self.store.accounts(SPACE).await?.into_iter();
        Ok(accounts.map(|account| (account.id, account.name)).collect())
    }
}

fn nothing_here(what: &str) -> Refusal {
    Refusal::new(Problem::NotFound, format!("Orchard has no such {what}."))
}

/// A change can still get this far after the Host has stopped.
#[tokio::test]
async fn work_that_a_stop_kept_from_beginning_has_not_failed() {
    let host = tokio::runtime::Runtime::new().unwrap();
    let late = host.handle().clone();
    host.shutdown_background();
    let mut work = Box::pin(blocking(|| ()));
    {
        let _inside = late.enter();
        assert!(crate::guard::begun(work.as_mut()).is_pending());
    }
    let told = tokio::time::timeout(Duration::from_millis(300), work).await;
    assert!(told.is_err(), "it said {told:?}");
}
