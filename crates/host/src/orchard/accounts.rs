//! The tools Orchard can run work with, and what the owner is told about each.

use std::{
    collections::{BTreeMap, HashSet},
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError, TryLockError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use orchard_core::{
    AccountKind as Plan, Budget as Spending, RoutePolicy,
    beforehand::runs_as,
    limit::{self, Rest},
    pace::{self, Pace},
};
use orchard_runner::{
    Adapter, Antigravity, Claude, Codex, CommandCheck, Goal, GuardCommand, Launch, LeftOf,
    OnlyGateway, Reader, Route, RunFolder, StandIn, WhyNot,
};
use orchard_store::{AccountView, Reach};

use super::{Reply, fault, limits, runs::now, sentence, show};
use crate::{
    by_use::{All, BY_USE, ByUse, CAN_READ, CAN_STILL, Is, NOT_HELD, Program, Proxy},
    data::temporary_around,
    secret::{Deadline, hash},
    types::{
        Account, AccountKind, Billed, Cannot, KeptAnswer, Models, OfferedModel, PaidByUse, Problem,
        Refusal, Starts, UsageLimit,
    },
};

/// Tools change rarely, and asking one takes up to half a minute.
const FRESH: Duration = Duration::from_secs(60);
/// So long a reading counts that keeps a start waiting, or that a page promises one on. A meter that is read each
/// minute for something that waits would start the tool all night.
const HOLDS_BACK: Duration = Duration::from_secs(600);

/// How long a list of models counts if its tool does not say who is signed in. Orchard would not
/// notice that it is somebody else, with other models.
pub(super) const LISTED: Duration = Duration::from_secs(60 * 60);

/// How long a start that nobody taps waits before the tool is asked again for a model that it did not
/// list. Only a question shows that the model is back, and on a plan nothing is asked often in the
/// background.
const MISSED: Duration = Duration::from_secs(10 * 60);

/// How long Orchard waits before it asks a tool again that said nothing definite: after the first
/// time, the second and so on. The last one stays.
const AGAIN: [Duration; 4] = [
    Duration::from_secs(10),
    Duration::from_secs(30),
    Duration::from_secs(60),
    Duration::from_secs(300),
];

/// How long the end of a run may wait for its tool to say when the limit resets. Another reading can be
/// under way, and that one is from before the run ended.
const SAYS_WHEN: Duration = Duration::from_secs(45);

/// How long the system may look for a gateway before a start.
const LOOKS: Duration = Duration::from_secs(5);

pub const STAND_IN: &str = "stand-in";

pub struct Tools {
    known: Vec<Tool>,
    /// `None` where this system cannot do it.
    holder: Option<Holder>,
    /// Why Orchard does not know which accounts are paid by use.
    pub unread: Option<String>,
    /// What the agents ran in of each account whose plugin started them. Nothing starts there any more.
    pub through: BTreeMap<String, String>,
    /// Nobody wants to know any more what is left.
    stop: AtomicBool,
}

/// When a tool is asked about itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Unless it was asked a moment ago.
    Often,
    /// If it said nothing definite the last time, and it is time to ask again.
    Due,
    /// An approved start waits for this account to return, even without a page open.
    Waiting,
    /// In any case. If somebody else is asking it already, that answer can be from before the owner
    /// signed in another way. So it is asked again after that one.
    Now,
}

type Observation = (bool, Option<orchard_store::SignIn>);

/// What a tool said about itself.
#[derive(Clone, Default)]
struct Known {
    /// A bad one goes as soon as the tool says nothing definite. A good one stays.
    definite: Option<Definite>,
    /// The tool was asked again since then, and was only slow or failed.
    miss: Option<Miss>,
    /// When the last question began. The tool can have looked at any time since.
    asked: Option<Instant>,
}

#[derive(Clone, PartialEq, Eq)]
struct Definite {
    commands: Option<Warning>,
    /// `None` if it can be used.
    why_not: Option<String>,
    at: String,
    version: Option<String>,
    /// Who is signed in, as a hash. `None` if the tool does not say.
    who: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
struct Warning {
    why: &'static str,
    mark: String,
}

impl Warning {
    fn new(id: &str, version: Option<&str>, why: &'static str) -> Self {
        Self {
            why,
            mark: hash(&format!("{id:?} {version:?} {why}")),
        }
    }
}

/// What a tool said about its models.
struct Listed {
    /// The version, and who was signed in.
    by: (Option<String>, Option<String>),
    asked: Instant,
    /// `None` if it did not say.
    models: Option<Vec<orchard_runner::Model>>,
    /// The owner asked the tool about itself since. Then the list is too old for a start that nobody
    /// taps.
    owner_asked: bool,
}

impl Listed {
    fn counts(&self, by: &(Option<String>, Option<String>)) -> bool {
        let age = self.asked.elapsed();
        self.by == *by
            && match self.models {
                Some(_) => by.1.is_some() || age < LISTED,
                None => age < FRESH,
            }
    }

    /// The same for a start that nobody taps. `is_missed` if the list stands in its way.
    fn counts_for_a_start(&self, is_missed: bool) -> bool {
        let counts = if is_missed { MISSED } else { FRESH };
        !self.owner_asked && self.asked.elapsed() < counts
    }

    fn shown(&self) -> Vec<OfferedModel> {
        let models = self.models.iter().flatten();
        models.cloned().map(show::model).collect()
    }
}

/// The version that said something, and who was signed in.
type By = (Option<String>, Option<String>);

/// What came of asking a tool what is left.
#[derive(Clone, Debug)]
pub struct Read {
    by: By,
    began: Instant,
    /// Until then a page that is open does not start the tool again.
    counts: Deadline,
    holds_back: Deadline,
    pub at: String,
    /// The same in seconds since 1970, to compare with.
    pub read: i64,
    pub found: Result<orchard_runner::WhatIsLeft, WhyNot>,
}

impl Read {
    pub(super) fn source(&self, account: &str) -> String {
        hash(&format!("{account}/{:?}", self.by.1))
    }
}

#[derive(Default)]
struct Left {
    last: Option<Read>,
    /// One at a time.
    is_reading: bool,
    /// Goes up when somebody else can be signed in, because most tools do not say who it is. What a
    /// reading from before that finds is thrown away.
    round: u64,
}

impl Left {
    /// The owner asked the tool again, or it said for certain that it is not ready.
    fn forget(&mut self) {
        self.last = None;
        self.round += 1;
    }
}

pub struct LeftNow {
    pub last: Option<Read>,
    pub is_reading: bool,
    /// Whoever gets this has to pass it to [`Tools::read_left`].
    pub begins: Option<Begins>,
}

pub struct Begins {
    by: By,
    round: u64,
}

/// Also if the reading panics, or nobody could ever read again.
struct Reading<'a>(&'a Tool);

impl Drop for Reading<'_> {
    fn drop(&mut self) {
        lock(&self.0.left).is_reading = false;
    }
}

#[derive(Clone)]
struct Miss {
    why: String,
    in_a_row: usize,
}

struct Tool {
    id: String,
    name: String,
    kind: Plan,
    reach: String,
    pays: String,
    how: How,
    by_use: Option<Bill>,
    /// Those that the owner named for an account that is paid by use. Nobody asks its tool then.
    named: Vec<String>,
    /// Held while the tool is asked, so that never happens twice at a time.
    asking: Mutex<()>,
    // Serialize each observation through its commit, including a retry of a failed write.
    observation: tokio::sync::Mutex<Option<orchard_store::SignIn>>,
    answer: Mutex<Known>,
    /// Held while the tool is asked for them.
    listed: Mutex<Option<Listed>>,
    left: Mutex<Left>,
}

struct Bill {
    /// The command for a token.
    token: Vec<String>,
    /// Another one as soon as anything about the account is another.
    mark: String,
    /// The only one that a run needs, with its port.
    server: String,
    /// How the owner confirmed that it is reached.
    route: Option<Route>,
}

/// How to hold a tool to one server, on a system that can.
#[derive(Clone)]
struct Holder {
    private: PathBuf,
    helper: GuardCommand,
    /// Where the Host listens. Nobody knows it before it does.
    port: OnceLock<u16>,
}

/// One run that is held to the gateway of its account.
pub struct Held {
    holder: Holder,
    server: String,
    route: Route,
}

impl Held {
    /// The same program in a network with nothing but its gateway and these tools. Blocks.
    pub fn around(
        self,
        launch: Launch,
        reader: Box<dyn Reader>,
        tools: orchard_runner::Tools,
        run: &RunFolder,
    ) -> orchard_runner::Result<(Launch, Box<dyn Reader>)> {
        let Holder {
            private, helper, ..
        } = &self.holder;
        let goal = Goal {
            server: &self.server,
            route: self.route,
            tools,
            run,
        };
        OnlyGateway::try_out(private, helper)?.around(launch, reader, helper, goal)
    }
}

impl Bill {
    /// Why nothing can start on this account, whatever its tool says.
    fn why_not(&self, holder: Option<&Holder>) -> Option<WhyNot> {
        let (server, passing) = (&self.server, false);
        let Some(route) = &self.route else {
            let text = no_place(server);
            return Some(WhyNot {
                signed_out: false,
                text,
                passing,
            });
        };
        let has_proxy = matches!(route, Route::Proxy { .. });
        let Some(Holder {
            private,
            helper,
            port,
        }) = holder
        else {
            let text = format!("Nothing starts on this account. {NOT_HELD}");
            return has_proxy.then_some(WhyNot {
                signed_out: false,
                text,
                passing,
            });
        };
        let port = port.get().copied().unwrap_or_default();
        if let Some(why) = OnlyGateway::never(server, route, port) {
            let next = match has_proxy {
                true => "Add the account again without a proxy or with another one",
                false => {
                    "Let the gateway listen at another number, and add the account again with that"
                }
            };
            let text = format!("Nothing starts on this account. {why}. {next}");
            return Some(WhyNot {
                signed_out: false,
                text,
                passing,
            });
        }
        if let Some(mut why) = OnlyGateway::why_not_there(server, route, LOOKS) {
            if !why.passing {
                let hint = "Nothing starts on this account until it is there again. If it stays \
                            there, add the account again with the same `orchard account add`";
                why.text = format!("{}. {hint}", why.text);
            }
            return Some(why);
        }
        let why = OnlyGateway::try_out(private, helper).err()?;
        let text = format!(
            "Nothing starts on this account, because Orchard has to keep its tool to {server}. {why}"
        );
        Some(WhyNot {
            signed_out: false,
            text,
            passing,
        })
    }
}

/// What the owner reads about where the tool can send something.
fn held(account: &ByUse) -> String {
    if !OnlyGateway::EXISTS {
        return "Not enforced here: on this system Orchard cannot keep it from other addresses, and \
                does not look again where this one leads."
            .into();
    }
    let kept = "During a run Orchard keeps it from every other address.";
    match &account.proxy {
        None => format!("{kept} It {CAN_STILL}"),
        Some(Proxy { server, .. }) => format!(
            "{kept} It gets there only through your proxy {server}, which decides where the address \
             leads. Orchard cannot check or prevent that. {CAN_READ} The tool {CAN_STILL}"
        ),
    }
}

fn no_place(server: &str) -> String {
    format!(
        "You have not confirmed yet where {server} is. Add this account once more in a terminal, with \
         the same `orchard account add`, and restart Orchard"
    )
}

/// What the store has to know about a tool.
pub struct ToKnow<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub kind: Plan,
    /// Whether it may start by itself at first.
    pub itself: bool,
    /// The mark of an account that is paid by use.
    pub by_use: Option<&'a str>,
    /// Its settings could not be read, so nobody knows whether they are still the same.
    pub is_unread: bool,
}

enum How {
    Installed(Arc<dyn Adapter>),
    /// Nothing with this name is in these folders.
    Missing {
        program: String,
        path: String,
    },
    /// It is here, but would not be kept out of Orchard's own folder. This says what to do.
    Refused(String),
    Script {
        program: PathBuf,
        scripts: PathBuf,
        /// What the tool of this name would say, only in a demo.
        says: Option<Says>,
    },
}

/// Recorded, because a demo asks no tool.
#[derive(Clone)]
struct Says {
    left: orchard_runner::WhatIsLeft,
    models: Vec<OfferedModel>,
}

const CODEX: &str = "Only the folder that Orchard gives it, for a task a copy of the project. \
    Commands it runs have no network and cannot read your home folder. Codex itself runs as you, \
    with your sign-in, and sends what it reads to OpenAI.";
const ANTIGRAVITY: &str = "Only the folder that Orchard gives it, for a task a copy of the \
    project. Commands it runs have no network and cannot read your home folder, but they can use \
    the shared temporary folder. Antigravity itself runs as you, with your sign-in, and sends what \
    it reads to Google. Orchard blocks its web search, browser and helper agents.";
const CLAUDE: &str = "Only the folder that Orchard gives it, for a task a copy of the project. \
    By its documentation, commands it runs have no network and cannot read your home folder, but \
    Orchard has not tested that yet. Claude Code itself runs as you, with your sign-in, and sends \
    what it reads to Anthropic.";

impl Tools {
    /// The names of the real ones, so that a demo looks like an Orchard at work. Behind each is a
    /// script, so nothing here costs anything or leaves this computer.
    pub fn of_demo(program: &Path, scripts: &Path) -> Self {
        let nowhere = Path::new("");
        let mut tools = Self::new("", nowhere, None, nowhere, &All::default());
        for tool in &mut tools.known {
            let (pays, says) = in_a_demo(tool.kind);
            tool.pays = pays.into();
            tool.how = How::Script {
                program: program.into(),
                scripts: scripts.into(),
                says: Some(says),
            };
        }
        tools
    }

    /// The Host listens there now.
    pub fn listens_at(&self, port: u16) {
        if let Some(holder) = &self.holder {
            holder.port.get_or_init(|| port);
        }
    }

    /// `path` is where to look for them, and `data` is Orchard's own folder. `stand_in` adds that
    /// one, with its program and scripts.
    /// `own` is the `orchard` program, and `by_use` are the accounts that the owner added.
    pub fn new(
        path: &str,
        data: &Path,
        stand_in: Option<(&Path, &Path)>,
        own: &Path,
        by_use: &All,
    ) -> Self {
        let temporary = temporary_around(data);
        // Asking a tool that is not on this path could start another copy of it.
        let installed = |program: &str, adapter: Arc<dyn Adapter>| {
            let mut folders = std::env::split_paths(path);
            let found = folders.any(|folder| folder.join(program).is_file());
            match &temporary {
                _ if !found => How::Missing {
                    program: program.into(),
                    path: path.into(),
                },
                Some(temporary) => How::Refused(in_temporary(data, temporary)),
                None => How::Installed(adapter),
            }
        };
        let mut known = vec![
            Tool {
                id: "codex".into(),
                name: "Codex".into(),
                kind: Plan::Codex,
                reach: CODEX.into(),
                pays: "Your ChatGPT plan, within its limits.".into(),
                how: installed("codex", Arc::new(Codex::installed(path))),
                by_use: None,
                named: vec![],
                asking: Mutex::default(),
                observation: Default::default(),
                answer: Mutex::default(),
                listed: Mutex::default(),
                left: Mutex::default(),
            },
            Tool {
                id: "antigravity".into(),
                name: "Antigravity".into(),
                kind: Plan::Antigravity,
                reach: ANTIGRAVITY.into(),
                pays: "Extra credits stay off.".into(),
                how: installed("agy", Arc::new(Antigravity::installed(path))),
                by_use: None,
                named: vec![],
                asking: Mutex::default(),
                observation: Default::default(),
                answer: Mutex::default(),
                listed: Mutex::default(),
                left: Mutex::default(),
            },
            Tool {
                id: "claude".into(),
                name: "Claude Code".into(),
                kind: Plan::Claude,
                reach: CLAUDE.into(),
                pays: "Your Claude plan, within its limits. It starts by itself only where \
                       you approved that beforehand."
                    .into(),
                how: installed("claude", Arc::new(Claude::installed(path))),
                by_use: None,
                named: vec![],
                asking: Mutex::default(),
                observation: Default::default(),
                answer: Mutex::default(),
                listed: Mutex::default(),
                left: Mutex::default(),
            },
        ];
        known.extend(by_use.fit.iter().map(|one| {
            let by_use = Some(one.for_runs());
            let (program, adapter): (_, Arc<dyn Adapter>) = match one.program {
                Program::Claude => {
                    let Claude { program, .. } = Claude::installed(path);
                    ("claude", Arc::new(Claude { program, by_use }))
                }
                Program::Codex => {
                    let Codex { program, .. } = Codex::installed(path);
                    ("codex", Arc::new(Codex { program, by_use }))
                }
            };
            Tool::by_use(one, installed(program, adapter))
        }));
        for one in &by_use.unusable {
            let how = How::Refused(format!(
                "Nothing starts on this account. {} Add it again in a terminal with `orchard account \
                 add` and the same name, or take it away with `orchard account remove`.",
                one.why
            ));
            let tool = match &one.is {
                Is::Read(account) => Tool::unfit(account, how),
                Is::Known { id, program } => Tool::unread(id, &one.name, *program, how),
                Is::Unknown => continue,
            };
            if known.iter().all(|known| known.id != tool.id) {
                known.push(tool);
            }
        }
        known.extend(stand_in.map(|(program, scripts)| Tool::stand_in(program, scripts)));
        let holder = Holder {
            private: data.join("private"),
            helper: GuardCommand {
                program: own.into(),
                args: vec!["room".into()],
            },
            port: OnceLock::new(),
        };
        Self {
            known,
            holder: OnlyGateway::EXISTS.then_some(holder),
            unread: None,
            through: BTreeMap::new(),
            stop: AtomicBool::new(false),
        }
    }

    /// What holds a run to the gateway of its account. `None` for a plan, and where this system
    /// cannot do it.
    pub fn held(&self, id: &str) -> Reply<Option<Held>> {
        let bill = self.find(id).and_then(|tool| tool.by_use.as_ref());
        let Some((bill, holder)) = bill.zip(self.holder.as_ref()) else {
            return Ok(None);
        };
        let nowhere = || Refusal::new(Problem::Blocked, no_place(&bill.server));
        Ok(Some(Held {
            holder: holder.clone(),
            server: bill.server.clone(),
            route: bill.route.clone().ok_or_else(nowhere)?,
        }))
    }

    pub fn all(&self) -> impl Iterator<Item = ToKnow<'_>> {
        let known = self.known.iter();
        // Decision 003: only what the owner approved beforehand starts by itself on a Claude plan.
        // The others do more by default, once the owner sets a budget. Each run that is paid by use
        // costs money, so there the owner allows it first.
        known.map(|tool| ToKnow {
            id: &tool.id,
            name: &tool.name,
            kind: tool.kind,
            itself: tool.kind != Plan::Claude && !tool.id.starts_with(BY_USE),
            by_use: tool.by_use.as_ref().map(|by_use| &*by_use.mark),
            is_unread: tool.by_use.is_none() && tool.id.starts_with(BY_USE),
        })
    }

    /// The mark of all settings, if the account is paid by use.
    pub fn by_use(&self, id: &str) -> Option<&str> {
        self.find(id)?.by_use.as_ref().map(|by_use| &*by_use.mark)
    }

    /// The tools that have to be asked now. Asking one can take long and says nothing about the
    /// others, so each is asked for itself.
    pub fn to_ask(&self, when: Ask) -> Vec<&str> {
        let known = self.known.iter().filter(|tool| tool.is_asked(when, None));
        known.map(|tool| &*tool.id).collect()
    }

    /// Whether this tool has said nothing definite yet, so nobody knows whether it can be used.
    fn asking(&self, id: &str) -> bool {
        self.find(id).is_some_and(|tool| {
            !matches!(tool.how, How::Script { .. }) && lock(&tool.answer).definite.is_none()
        })
    }

    /// The change and the sign-in that went with it, from one answer. Another call can
    /// replace that answer as soon as the tool returns.
    pub fn observe(&self, id: &str, when: Ask, at: &str) -> Observation {
        self.find(id).map_or((false, None), |tool| {
            tool.ask(when, at, self.holder.as_ref())
        })
    }

    #[cfg(test)]
    fn ask(&self, id: &str, when: Ask, at: &str) -> bool {
        self.observe(id, when, at).0
    }

    /// Why this account cannot be used now, in plain words. A good answer counts until there is
    /// another definite one, because a tool can be slow for a moment.
    pub fn why_not(&self, id: &str) -> Option<String> {
        let (problem, warning) = self.readiness(id, false);
        problem.or_else(|| warning.map(|one| one.why.into()))
    }

    fn readiness(&self, id: &str, starting: bool) -> (Option<String>, Option<Warning>) {
        let mut warning = None;
        let problem = self.known(id, |known| match (&known.definite, &known.miss) {
            (_, Some(miss)) if starting => {
                Some(format!("{}. That can pass, so try again.", miss.why))
            }
            (Some(definite), _) => {
                warning = definite.commands.clone();
                definite.why_not.clone()
            }
            (None, Some(miss)) => Some(format!("{}. Orchard asks again by itself.", miss.why)),
            (None, None) => Some("Orchard is still asking this tool whether it is ready.".into()),
        });
        (problem, warning)
    }

    /// A start needs a fresh answer, even if the owner wants to try once.
    pub fn why_not_start(&self, id: &str) -> Option<String> {
        self.can_try(id, None).err().map(|why| why.message)
    }

    pub(super) fn can_try(&self, id: &str, seen: Option<&str>) -> Reply<()> {
        let (problem, warning) = self.readiness(id, true);
        if let Some(why) = problem {
            return Err(Refusal::new(Problem::Blocked, why));
        }
        match (warning, seen) {
            (Some(one), None) => Err(Refusal::new(Problem::Blocked, one.why)),
            (Some(one), Some(mark)) if one.mark == mark => Ok(()),
            (_, Some(_)) => Err(super::owner::outdated("The command check changed.")),
            (None, None) => Ok(()),
        }
    }

    /// Only the forecast may look past a missing answer. A start still asks again.
    pub(super) fn awaiting_sign_in(&self, id: &str) -> bool {
        self.find(id).is_some_and(|tool| {
            if matches!(tool.how, How::Script { .. }) {
                return false;
            }
            let known = lock(&tool.answer);
            match &known.definite {
                None => true,
                Some(answer) => answer.why_not.is_none() && known.miss.is_some(),
            }
        })
    }

    /// Who is signed in, as a hash. `None` if the tool does not say. A script is always itself.
    pub fn who(&self, id: &str) -> Option<String> {
        let tool = self.find(id)?;
        if matches!(tool.how, How::Script { .. }) {
            return Some(id.into());
        }
        lock(&tool.answer).definite.as_ref()?.who.clone()
    }

    /// Whether the tool said something definite a moment ago, or never has to be asked.
    pub fn is_fresh(&self, id: &str) -> bool {
        let old = |asked: Instant| fault::answers_age() || asked.elapsed() >= FRESH;
        self.is_sure(id, |asked| !old(asked))
    }

    /// Why no worker can start, if the tool was asked a moment ago and was not ready.
    pub fn just_said_no(&self, id: &str) -> Option<String> {
        let asked = lock(&self.find(id)?.answer).asked?;
        let why = self.why_not_start(id)?;
        (!fault::answers_age() && asked.elapsed() < FRESH).then_some(why)
    }

    /// Why no worker can start, right after the tool was asked at `called`. It can still be
    /// thinking, and then an older answer is not enough: the owner may have signed in another way
    /// since, which can cost money.
    pub fn why_still_unsure(&self, id: &str, called: Instant) -> Option<String> {
        if self.is_sure(id, |asked| asked >= called) {
            return None;
        }
        let tool = self.find(id)?;
        let (name, silent) = (&tool.name, lock(&tool.answer).asked.is_none());
        let slow = || format!("{name} is too slow at the moment. That can pass, so try again.");
        let why = self.why_not_start(id).filter(|_| !silent);
        Some(why.unwrap_or_else(slow))
    }

    /// Whether the tool said anything since then, also that it is slow or failed.
    pub fn answered_since(&self, id: &str, called: Instant) -> bool {
        self.find(id).is_none_or(|tool| {
            matches!(tool.how, How::Script { .. })
                || lock(&tool.answer)
                    .asked
                    .is_some_and(|asked| asked >= called)
        })
    }

    fn is_sure(&self, id: &str, counts: impl FnOnce(Instant) -> bool) -> bool {
        let Some(tool) = self.find(id) else {
            return true;
        };
        if matches!(tool.how, How::Script { .. }) {
            return true;
        }
        let known = lock(&tool.answer);
        known.miss.is_none() && known.asked.is_some_and(counts)
    }

    fn known(&self, id: &str, why: impl FnOnce(&Known) -> Option<String>) -> Option<String> {
        match self.find(id) {
            // It stays in the list, because earlier work names it.
            None if id.starts_with(BY_USE) => Some(match &self.unread {
                Some(why) => format!(
                    "Orchard could not read your accounts that are paid by use when it started. \
                     {why} Repair that and restart Orchard. What you chose for them is still there."
                ),
                None => {
                    "It was not among your accounts when Orchard started. `orchard account list` \
                         shows those."
                        .into()
                }
            }),
            None => Some(match self.through.get(id) {
                Some(product) => format!(
                    "Orchard started agents here through {product}. Now it starts them only by itself, \
                     so nothing starts on this account any more."
                ),
                None => "This Orchard was started without it.".into(),
            }),
            // It is part of this program, so there is nothing to ask.
            Some(Tool {
                how: How::Script { .. },
                ..
            }) => None,
            Some(tool) => why(&lock(&tool.answer)),
        }
    }

    pub(super) fn observation(
        &self,
        id: &str,
    ) -> Option<&tokio::sync::Mutex<Option<orchard_store::SignIn>>> {
        Some(&self.find(id)?.observation)
    }

    fn find(&self, id: &str) -> Option<&Tool> {
        self.known.iter().find(|tool| tool.id == id)
    }

    /// Which models there are on this account. Asks its tool, unless the present version said so
    /// already to whoever is signed in now. Blocks.
    pub fn models(&self, id: &str) -> Models {
        self.models_if(id, |_| true)
    }

    /// The full name of the model that this account takes if nobody asks for one, as far as its tool
    /// says. Asks it like [`Self::models`]. Blocks.
    pub fn default_model(&self, id: &str) -> Option<String> {
        full_default(&self.models(id).models)
    }

    /// The same right before a start that nobody taps. `unfit` says why it could not go with these.
    pub fn models_for_a_start(
        &self,
        id: &str,
        unfit: impl Fn(&[OfferedModel]) -> Option<String>,
    ) -> Models {
        self.models_if(id, |listed| {
            listed.counts_for_a_start(unfit(&listed.shown()).is_some())
        })
    }

    /// Why such a start could not go, from what the tool said last. Asks nobody, but waits for whoever
    /// asks it at this moment. Blocks.
    pub fn known_misfit<T>(
        &self,
        id: &str,
        unfit: impl Fn(&[OfferedModel]) -> Option<T>,
    ) -> Option<T> {
        let tool = self.find(id)?;
        if !tool.named.is_empty() {
            return unfit(&tool.named());
        }
        let listed = lock(&tool.listed);
        let listed = listed.as_ref()?;
        let counts = listed.counts(&tool.by()?) && listed.counts_for_a_start(true);
        unfit(&listed.shown()).filter(|_| counts)
    }

    /// The owner asked this tool about itself, so whatever waits for a model may look again. Blocks.
    pub fn owner_asked(&self, id: &str) {
        let Some(tool) = self.find(id) else {
            return;
        };
        if let Some(listed) = lock(&tool.listed).as_mut() {
            listed.owner_asked = true;
        }
        lock(&tool.left).forget();
    }

    fn models_if(&self, id: &str, counts: impl Fn(&Listed) -> bool) -> Models {
        let unknown = |why: String| Models {
            models: vec![],
            why: Some(why),
        };
        if let Some(why) = self.readiness(id, false).0 {
            return unknown(why);
        }
        let Some(tool) = self.find(id) else {
            return unknown("This Orchard was started without it.".into());
        };
        let recorded = match &tool.how {
            How::Script { says, .. } => says.as_ref().map(|says| says.models.clone()),
            _ if tool.named.is_empty() => None,
            _ => Some(tool.named()),
        };
        match recorded.or_else(|| tool.models(counts)) {
            Some(models) => Models { models, why: None },
            None => unknown(format!("{} does not say which models it has.", tool.name)),
        }
    }

    /// What is known of the limits of this account, and whether its tool has to be asked, which
    /// happens at most once a minute. An error says why nobody asks: a tool that is not ready could
    /// open a browser to sign in.
    /// `now` is for what the demo says about itself.
    pub fn left(&self, id: &str, now: &str) -> Result<LeftNow, String> {
        self.left_since(id, now, None)
    }

    /// The same, but only a reading counts that began after that.
    fn left_since(&self, id: &str, now: &str, since: Option<Instant>) -> Result<LeftNow, String> {
        if let Some(why) = self.why_not(id) {
            return Err(why);
        }
        let silent = || "Its tool does not say what is left.".to_owned();
        let tool = self.find(id).ok_or_else(silent)?;
        match &tool.how {
            How::Installed(_) => {}
            How::Script { says, scripts, .. } => {
                let left = says.as_ref().map(|says| says.left.clone());
                let left = left.or_else(|| played_left(scripts)).ok_or_else(silent)?;
                let last = Read {
                    by: (None, None),
                    began: Instant::now(),
                    counts: Deadline::after(FRESH),
                    holds_back: Deadline::after(HOLDS_BACK),
                    at: now.into(),
                    read: seconds(),
                    found: Ok(left),
                };
                return Ok(LeftNow {
                    last: Some(last),
                    is_reading: false,
                    begins: None,
                });
            }
            _ => return Err(silent()),
        }
        // Held until it is decided, or the tool could say meanwhile that it is signed out.
        let known = lock(&tool.answer);
        let definite = known.definite.as_ref().ok_or_else(silent)?;
        if let Some(why) = &definite.why_not {
            return Err(why.clone());
        }
        let by = (definite.version.clone(), definite.who.clone());
        let mut left = lock(&tool.left);
        let is_new = |read: &Read| since.is_none_or(|since| read.began >= since);
        let last = left.last.clone();
        let last = last.filter(|read| read.by == by && is_new(read));
        let counts = last.as_ref().is_some_and(|read| !read.counts.passed());
        let round = left.round;
        let begins = !counts && !left.is_reading && !self.stop.load(Ordering::Relaxed);
        left.is_reading |= begins;
        Ok(LeftNow {
            last,
            is_reading: left.is_reading,
            begins: begins.then_some(Begins { by, round }),
        })
    }

    /// Asks the tool and keeps what it said. Can take half a minute. Blocks.
    pub fn read_left(&self, id: &str, Begins { by, round }: Begins, at: String) {
        let Some(tool) = self.find(id) else {
            return;
        };
        let _reading = Reading(tool);
        let How::Installed(adapter) = &tool.how else {
            return;
        };
        let (counts, read) = (Deadline::after(FRESH), seconds());
        let (began, holds_back) = (Instant::now(), Deadline::after(HOLDS_BACK));
        // A page asks again as soon as it hears that nothing is known, so this has to be an answer too.
        let found = catch_unwind(AssertUnwindSafe(|| adapter.what_is_left(&self.stop)));
        let found = found.unwrap_or_else(|_| {
            let text = format!("Orchard could not read from {} what is left", tool.name);
            Err(WhyNot {
                signed_out: false,
                text,
                passing: true,
            })
        });
        let mut left = lock(&tool.left);
        if left.round == round {
            left.last = Some(Read {
                by,
                began,
                counts,
                holds_back,
                at,
                read,
                found,
            });
        }
    }

    /// When the limit resets that a run on this plan just hit, in Unix seconds, from what its tool shows
    /// about its limits. No run of Codex or Antigravity says it in a form that is certain. Can take a
    /// while. Blocks.
    pub fn when_it_resets(&self, id: &str, at: &str) -> Option<i64> {
        let tool = self.find(id)?;
        if !matches!(tool.how, How::Installed(_)) || tool.by_use.is_some() {
            return None;
        }
        // What was read before this run ended can still show something left.
        lock(&tool.left).forget();
        let read = self.read_now(id, at, None).ok()??;
        read.found.ok()?.resets_after(seconds())
    }

    /// Whether this account has more left than the owner keeps, right before a start by itself. An error says
    /// why nobody knows. It is always read anew: no tool says beforehand if somebody else has signed in since
    /// the last time. Can take a while. Blocks.
    pub fn rest(&self, id: &str, at: &str, keeps: u8) -> Result<RestNow, String> {
        let nobody = || "Its tool gave no answer.".to_owned();
        let read = self.read_now(id, at, Some(Instant::now()));
        let read = read?.ok_or_else(nobody)?;
        Ok(rest_of(
            read.read,
            read.found.map_err(|why| why.text)?,
            keeps,
        ))
    }

    /// Whether what [`Self::rest`] read for a start still lets it through, for whatever the owner keeps by
    /// now. `since` is when that start began to look, because a page can have read it long before. `None` if
    /// the other questions before the start took so long that the reading is older than a minute. Asks nobody.
    pub fn rest_still_there(&self, id: &str, keeps: u8, since: Instant) -> Option<bool> {
        let Some(tool) = self.find(id) else {
            return Some(false);
        };
        if !matches!(tool.how, How::Script { .. }) {
            let left = lock(&tool.left);
            let Some(read) = left.last.as_ref().filter(|read| read.began >= since) else {
                return Some(false);
            };
            if read.counts.passed() {
                return None;
            }
        }
        if fault::fails("the reading is new") {
            return None;
        }
        Some(self.rest_known(id, keeps) == Some(Ok(RestNow::Enough)))
    }

    /// The same from a reading of the last minutes, for the account that is signed in now. `None` if there is
    /// none, or if a limit started again since then. Asks nobody.
    pub fn rest_known(&self, id: &str, keeps: u8) -> Option<Result<RestNow, String>> {
        let tool = self.find(id)?;
        if let How::Script { .. } = tool.how {
            return Some(self.rest(id, "", keeps));
        }
        let by = {
            let known = lock(&tool.answer);
            let definite = known.definite.as_ref()?;
            if definite.why_not.is_some() {
                return None;
            }
            (definite.version.clone(), definite.who.clone())
        };
        let read = lock(&tool.left).last.clone().filter(|read| read.by == by)?;
        match read.found {
            // What passes is over in a minute.
            Err(why) if why.passing => (!read.counts.passed()).then_some(Err(why.text)),
            _ if read.holds_back.passed() => None,
            Err(why) => Some(Err(why.text)),
            Ok(found) if found.limits.iter().any(|one| started_again(one, read.read)) => None,
            Ok(found) => Some(Ok(rest_of(read.read, found, keeps))),
        }
    }

    /// An answer that is no older than a minute and began after `since`. Asks the tool for it if there is none.
    /// `None` if it gives none in time.
    fn read_now(&self, id: &str, at: &str, since: Option<Instant>) -> Result<Option<Read>, String> {
        let until = Instant::now() + SAYS_WHEN;
        while Instant::now() < until {
            let left = self.left_since(id, at, since)?;
            match left.begins {
                Some(begins) => self.read_left(id, begins, at.into()),
                None if left.is_reading => std::thread::sleep(Duration::from_millis(200)),
                None => return Ok(left.last),
            }
        }
        Ok(None)
    }

    /// Ends every reading within some seconds, and begins no other. For the end of the Host.
    pub fn stop_reading(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Prints a token for this account, if it is paid by use.
    pub fn token(&self, id: &str) -> Option<&[String]> {
        Some(&self.find(id)?.by_use.as_ref()?.token)
    }

    /// Whether this Orchard has a tool for this account.
    pub fn knows(&self, id: &str) -> bool {
        self.find(id).is_some()
    }

    /// The command with which the owner signs in to the tool of this account.
    pub fn sign_in(&self, id: &str) -> Option<&'static str> {
        match &self.find(id)?.how {
            How::Installed(adapter) => adapter.kind().sign_in(),
            _ => None,
        }
    }

    /// `task`, `phase` and what the owner answered last there choose the stand-in's script. `asked` is
    /// the model that the owner chose, which one in a demo then says that it is.
    pub fn adapter(
        &self,
        id: &str,
        task: &str,
        phase: &str,
        answer: Option<&str>,
        asked: Option<&str>,
    ) -> Option<Arc<dyn Adapter>> {
        match &self.find(id)?.how {
            How::Installed(adapter) => Some(adapter.clone()),
            How::Missing { .. } | How::Refused(_) => None,
            How::Script {
                program,
                scripts,
                says,
            } => {
                let (task, phase) = (show::slug(task, 60), show::slug(phase, 60));
                let answered = answer.map(|answer| show::slug(answer, 60));
                let answered = answered.map(|answer| format!("{task}.{phase}.{answer}.txt"));
                let names = [format!("{task}.{phase}.txt"), format!("{phase}.txt")];
                let script = answered
                    .iter()
                    .chain(&names)
                    .map(|name| scripts.join(name))
                    .find(|script| script.is_file())
                    .unwrap_or_else(|| scripts.join("default.txt"));
                Some(Arc::new(StandIn {
                    program: program.clone(),
                    args: vec!["stand-in".into()],
                    script,
                    model: played(says.as_ref().map_or(&[], |s| &s.models), asked),
                }))
            }
        }
    }

    /// What the Host itself allows. The store adds what the owner decided, and the stricter of
    /// the two holds.
    pub fn policy(&self, account: &AccountView) -> RoutePolicy {
        self.policy_for(account, None)
    }

    pub(super) fn policy_for(&self, account: &AccountView, seen: Option<&str>) -> RoutePolicy {
        RoutePolicy {
            route: match self.by_use(&account.id) {
                Some(_) => account.kind.route_by_use(),
                None => account.kind.route(),
            },
            source_allowed: true,
            provider_allowed: match seen {
                None => self.why_not(&account.id).is_none(),
                Some(_) => self.can_try(&account.id, seen).is_ok(),
            },
            data_allowed: true,
            grant_active: true,
            budget: Spending::NoLimit,
            balanced: true,
        }
    }

    /// Every real tool runs as the owner, so it has to count as able to use the owner's logins. A
    /// script does not, whatever its name.
    pub fn reach(&self, account: &AccountView) -> Reach {
        match self.find(&account.id).map(|tool| &tool.how) {
            Some(How::Script { .. }) => Reach::HostOnly,
            _ => Reach::OwnLogins,
        }
    }

    pub fn show(&self, account: &AccountView, all: &[AccountView]) -> Account {
        let (problem, warning) = self.readiness(&account.id, false);
        let limit = account
            .limit
            .as_ref()
            .filter(|_| problem.is_none() && warning.is_none());
        let why = problem
            .or_else(|| {
                warning.as_ref().map(|one| match &account.limit {
                    Some(limit) => format!("{} {}", one.why, limit.said),
                    None => one.why.into(),
                })
            })
            .or_else(|| limit.map(|limit| limit.said.clone()));
        let tool = self.find(&account.id);
        let kind = show::plan(account.kind);
        let by_use = account.by_use.as_ref();
        let by_use = by_use.filter(|_| self.by_use(&account.id).is_some());
        Account {
            id: account.id.clone(),
            name: account.name.clone(),
            kind,
            available: why.is_none(),
            reach: tool.map_or("", |tool| &tool.reach).into(),
            extra_access: tool.and_then(Tool::extra_access),
            command_warning: warning.map(|one| one.mark),
            pays: tool.map_or("", |tool| &tool.pays).into(),
            billed: billed(&account.id, kind, tool.is_some_and(Tool::is_on_its_plan)),
            budget: show::budget(account.budget),
            starts: if account.balanced && (kind != AccountKind::Claude || by_use.is_some()) {
                Starts::Balanced
            } else {
                Starts::Ask
            },
            at_limit: tool.map(|_| limits::choice(account, all)),
            keeps: tool.map(|_| limits::keeps(account)),
            why,
            asking: self.asking(&account.id).then_some(true),
            kept: tool.and_then(|tool| lock(&tool.answer).kept()),
            waiting_at_limit: None,
            reports_limits: tool.and_then(|tool| match &tool.how {
                How::Script {
                    scripts,
                    says: None,
                    ..
                } if scripts.join("left").is_file() => Some(true),
                _ => None,
            }),
            limit: limit.map(|limit| UsageLimit {
                until: limit.until.clone(),
                guessed: limit.guessed,
            }),
            cannot: if account.plugin.is_some() {
                // Its kind says who paid. A run waiting for the owner has no tool to tell.
                let why = "Orchard cannot send words to an agent that a plugin started.";
                Cannot {
                    steer: Some(why.into()),
                    interrupt: Some(why.into()),
                }
            } else {
                cannot(kind, tool.map(|tool| &tool.how))
            },
            plugin: account.plugin.clone(),
            // Orchard looks for a program and at its own folder only when it starts.
            needs_restart: tool
                .is_some_and(|tool| matches!(tool.how, How::Missing { .. } | How::Refused(_)))
                .then_some(true),
            by_use: by_use.map(|known| PaidByUse {
                mark: known.mark.clone(),
                number: known.number,
            }),
            signed_in: self.who(&account.id),
            runs_as: (!account.kind.says_who() && self.who(&account.id).is_none())
                .then(|| runs_as(&account.name)),
        }
    }
}

/// An ID says for good that an account is paid by use, also when its settings cannot be read or are gone.
fn billed(id: &str, kind: AccountKind, is_on_its_plan: bool) -> Billed {
    match kind {
        _ if id.starts_with(BY_USE) => Billed::ByUse,
        AccountKind::StandIn => Billed::Nobody,
        _ if is_on_its_plan => Billed::Plan,
        _ => Billed::Unknown,
    }
}

/// What holds for each run on such an account. Where the tool can hear, each run says it itself, see
/// `Run.hears`.
fn cannot(kind: AccountKind, how: Option<&How>) -> Cannot {
    let steer = match how {
        Some(How::Installed(adapter)) => adapter.why_deaf(),
        // What cannot be used now has a reason of its own.
        Some(How::Script { .. } | How::Missing { .. } | How::Refused(_)) | None => None,
    };
    let goes_on = match how {
        Some(How::Installed(adapter)) => adapter.goes_on(),
        Some(How::Script { .. }) => true,
        // It cannot be used now, and that has a reason of its own.
        Some(How::Missing { .. } | How::Refused(_)) | None => kind != AccountKind::Antigravity,
    };
    let interrupt = "Orchard cannot let this tool go on in the same thread yet. You can stop the \
                     agent and then write.";
    Cannot {
        steer: steer.map(sentence),
        interrupt: (!goes_on).then(|| interrupt.into()),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a tool said just now.
struct Found {
    commands: Option<Warning>,
    version: Option<String>,
    why_not: Option<WhyNot>,
    who: Option<String>,
}

impl Known {
    fn after(self, found: Found, asked: Instant, at: &str) -> Self {
        let asked = Some(asked);
        match found.why_not {
            Some(why) if why.passing => Self {
                definite: self
                    .definite
                    .filter(|known| known.why_not.is_none() && known.commands.is_none()),
                miss: Some(Miss {
                    why: why.text,
                    in_a_row: self.miss.map_or(1, |miss| miss.in_a_row + 1),
                }),
                asked,
            },
            why_not => Self {
                definite: Some(Definite {
                    commands: found.commands,
                    why_not: why_not.map(|why| sentence(&why.text)),
                    at: at.into(),
                    version: found.version,
                    who: found.who,
                }),
                miss: None,
                asked,
            },
        }
    }

    fn kept(&self) -> Option<KeptAnswer> {
        let (definite, miss) = (self.definite.as_ref()?, self.miss.as_ref()?);
        Some(KeptAnswer {
            at: definite.at.clone(),
            why: sentence(&miss.why),
        })
    }

    /// What the page shows of it. The time of an answer that still holds is not news.
    fn shown(&self) -> impl PartialEq + use<> {
        let definite = self.definite.as_ref();
        (
            definite.map(|known| {
                (
                    known.why_not.clone(),
                    known.who.clone(),
                    known.commands.clone(),
                )
            }),
            self.miss.as_ref().map(|miss| miss.why.clone()),
        )
    }
}

impl Tool {
    fn extra_access(&self) -> Option<String> {
        // An unfit account keeps its route for identification only. Never show its settings.
        if self.reach.is_empty() || matches!(self.how, How::Script { .. }) {
            return None;
        }
        if self.kind == Plan::Antigravity {
            return Some("Commands can use the shared temporary folder.".into());
        }
        let bill = self.by_use.as_ref()?;
        if !OnlyGateway::EXISTS {
            return Some("Orchard cannot limit connections to this gateway.".into());
        }
        match &bill.route {
            Some(Route::Proxy { server, .. }) => Some(format!(
                "Your proxy {server} decides where the gateway leads."
            )),
            _ => None,
        }
    }

    fn by_use(account: &ByUse, how: How) -> Self {
        let address = account.for_runs().address;
        let models = account.models.join(", ");
        // What the sandbox of the tool does is the same as on a plan.
        let (kind, reach) = match account.program {
            Program::Claude => (Plan::Claude, CLAUDE),
            Program::Codex => (Plan::Codex, CODEX),
        };
        let name = account.program.name();
        let sandbox = reach
            .split(&format!("{name} itself"))
            .next()
            .unwrap_or(reach);
        Self {
            id: account.id(),
            name: account.name.clone(),
            kind,
            reach: format!(
                "{sandbox}{name} itself runs as you and sends what it reads to {address}. It gets \
                 a token of this account and not your sign-in. {}",
                held(account)
            ),
            pays: format!(
                "By use, whoever gets the bill of {address}. Orchard does not count it. Models: \
                 {models}. The first one does the work if you choose none."
            ),
            how,
            by_use: Some(Bill {
                token: account.command.clone(),
                mark: hash(&account.for_runs().id),
                server: account.server(),
                route: account.route(),
            }),
            named: account.models.clone(),
            asking: Mutex::default(),
            observation: Default::default(),
            answer: Mutex::default(),
            listed: Mutex::default(),
            left: Mutex::default(),
        }
    }

    /// One whose settings are known but do not fit. A password can stand in any of them, so it shows
    /// none. Its mark stays, because what the owner allowed counts again with the same settings.
    fn unfit(account: &ByUse, how: How) -> Self {
        Self {
            reach: String::new(),
            pays: String::new(),
            named: vec![],
            ..Self::by_use(account, how)
        }
    }

    /// One of which Orchard knows only that it is there.
    fn unread(id: &str, name: &str, program: Program, how: How) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind: match program {
                Program::Claude => Plan::Claude,
                Program::Codex => Plan::Codex,
            },
            reach: String::new(),
            pays: String::new(),
            how,
            by_use: None,
            named: vec![],
            asking: Mutex::default(),
            observation: Default::default(),
            answer: Mutex::default(),
            listed: Mutex::default(),
            left: Mutex::default(),
        }
    }

    fn stand_in(program: &Path, scripts: &Path) -> Self {
        Self {
            id: STAND_IN.into(),
            name: "Stand-in".into(),
            kind: Plan::StandIn,
            reach: "Only the folder that Orchard gives it, for a task a copy of the project. It \
                    follows a script and asks no model."
                .into(),
            pays: "Nobody. It costs nothing.".into(),
            by_use: None,
            named: vec![],
            how: How::Script {
                program: program.into(),
                scripts: scripts.into(),
                says: None,
            },
            asking: Mutex::default(),
            observation: Default::default(),
            answer: Mutex::default(),
            listed: Mutex::default(),
            left: Mutex::default(),
        }
    }

    /// Whether the last definite answer was that it can be used. Without `by_use` that means on the plan of whoever is
    /// signed in: signed out, with a key or through a gateway it cannot be. A demo plays its plan.
    fn is_on_its_plan(&self) -> bool {
        let known = lock(&self.answer);
        let said_yes = |known: &Definite| known.why_not.is_none();
        matches!(self.how, How::Script { .. }) || known.definite.as_ref().is_some_and(said_yes)
    }

    /// `called` is when somebody wanted to know it now.
    fn is_asked(&self, when: Ask, called: Option<Instant>) -> bool {
        if matches!(self.how, How::Script { .. }) {
            return false;
        }
        let known = lock(&self.answer);
        let Some(asked) = known.asked else {
            return true;
        };
        match when {
            Ask::Often => asked.elapsed() >= FRESH,
            Ask::Waiting => asked.elapsed() >= fault::limit("waiting for sign-in", FRESH),
            Ask::Due => known.miss.as_ref().is_some_and(|miss| {
                let wait = AGAIN[miss.in_a_row.min(AGAIN.len()) - 1];
                asked.elapsed() >= wait
            }),
            Ask::Now => called.is_none_or(|called| asked < called),
        }
    }

    fn ask(&self, when: Ask, at: &str, holder: Option<&Holder>) -> Observation {
        let called = Instant::now();
        let _asking = if when == Ask::Now {
            lock(&self.asking)
        } else {
            match self.asking.try_lock() {
                Ok(asking) => asking,
                Err(TryLockError::Poisoned(asking)) => asking.into_inner(),
                Err(TryLockError::WouldBlock) => return (false, None),
            }
        };
        if !self.is_asked(when, Some(called)) {
            return (false, None);
        }
        let began = Instant::now();
        let (mut version, mut who) = (None, None);
        let mut commands = None;
        let why_not = match &self.how {
            How::Installed(adapter) => {
                let found = adapter.available();
                version = found.version;
                who = found.who.map(|who| hash(&who));
                let held = || self.by_use.as_ref()?.why_not(holder);
                found.why_not.or_else(held).or_else(|| {
                    // A cheap local check with each readiness answer, including Ask again and
                    // the last check before launch. No result outlives its tool or this Host.
                    let why = match adapter.commands() {
                        CommandCheck::Ready => return None,
                        CommandCheck::Missing(name) => return Some(WhyNot {
                            signed_out: false,
                            passing: false,
                            text: format!("Claude Code needs {name} to run commands. Install it and ask again"),
                        }),
                        CommandCheck::Refused => "Claude Code can't run commands on this computer. Choose another tool.",
                        CommandCheck::Unknown => "Orchard couldn't tell whether Claude Code can run commands on this computer. Ask again or choose another tool.",
                    };
                    commands = Some(Warning::new(&self.id, version.as_deref(), why));
                    None
                })
            }
            How::Missing { program, path } => Some(WhyNot {
                signed_out: false,
                text: not_found(&self.name, program, path),
                passing: false,
            }),
            How::Refused(why) => Some(WhyNot {
                signed_out: false,
                text: why.clone(),
                passing: false,
            }),
            How::Script { .. } => None,
        };
        let mut known = lock(&self.answer);
        // Whoever signs in next can be somebody else.
        if why_not.as_ref().is_some_and(|why| !why.passing) {
            lock(&self.left).forget();
        }
        let was = known.shown();
        let sign_in = match &why_not {
            None => Some(orchard_store::SignIn::In(who.clone())),
            Some(why) if why.signed_out => Some(orchard_store::SignIn::Out),
            Some(why) if why.passing => Some(orchard_store::SignIn::Uncertain),
            _ => None,
        };
        let found = Found {
            commands,
            version,
            why_not,
            who,
        };
        *known = std::mem::take(&mut *known).after(found, began, at);
        (known.shown() != was, sign_in)
    }

    fn named(&self) -> Vec<OfferedModel> {
        // Orchard itself asks for the first one if the owner chooses none.
        let named = self.named.iter().enumerate().map(|(i, name)| OfferedModel {
            name: name.clone(),
            title: None,
            stands_for: None,
            efforts: None,
            is_default: (i == 0).then_some(true),
        });
        named.collect()
    }

    /// Whose list it would be: the version, and who is signed in.
    fn by(&self) -> Option<(Option<String>, Option<String>)> {
        let known = lock(&self.answer).definite.clone()?;
        Some((known.version, known.who))
    }

    /// `counts` says whether a list that is still right for this sign-in is new enough.
    fn models(&self, counts: impl Fn(&Listed) -> bool) -> Option<Vec<OfferedModel>> {
        let How::Installed(adapter) = &self.how else {
            return None;
        };
        let mut listed = lock(&self.listed);
        // Before the question, so that a list never counts for somebody who signs in meanwhile.
        let by = self.by()?;
        if !(listed.as_ref()).is_some_and(|listed| listed.counts(&by) && counts(listed)) {
            let asked = Instant::now();
            *listed = Some(Listed {
                by,
                asked,
                models: adapter.models(),
                owner_asked: false,
            });
        }
        let listed = listed.as_ref()?;
        listed.models.as_ref().map(|_| listed.shown())
    }
}

/// What a tool said about a limit, next to what the owner keeps of it.
#[derive(Debug, PartialEq, Eq)]
pub enum RestNow {
    Enough,
    /// This one has the least left.
    Below(LeftOf),
    Unknown,
}

/// `read` is when the tool said it, in Unix seconds. If one of the limits started again since, the reading says
/// nothing any more: that one can have been the one that decides.
fn rest_of(read: i64, found: orchard_runner::WhatIsLeft, keeps: u8) -> RestNow {
    let mut limits = found.limits;
    if limits.iter().any(|one| started_again(one, read)) {
        return RestNow::Unknown;
    }
    let left: Vec<_> = limits.iter().map(|one| one.left).collect();
    // Also if the tool forbids the use for a reason that none of these shows.
    match limit::rest(keeps, &left, found.more) {
        Rest::Enough => RestNow::Enough,
        Rest::Below(place) => RestNow::Below(limits.swap_remove(place)),
        Rest::Unknown => RestNow::Unknown,
    }
}

/// What was left of it when the tool said that says nothing any more.
fn started_again(one: &LeftOf, read: i64) -> bool {
    one.resets.is_some_and(|at| at > read && at <= seconds())
}

/// Whatever the file `left` beside the scripts of a stand-in says: the percent, and in how many seconds that
/// limit starts again.
fn played_left(scripts: &Path) -> Option<orchard_runner::WhatIsLeft> {
    let text = std::fs::read_to_string(scripts.join("left")).ok()?;
    if text.trim_start().starts_with('[') {
        return orchard_runner::WhatIsLeft::reported(serde_json::from_str(&text).ok()?);
    }
    let mut numbers = text.split_whitespace();
    let left = numbers.next()?.parse().ok()?;
    let resets = numbers.next().and_then(|after| after.parse::<i64>().ok());
    let limit = LeftOf {
        of: None,
        group: 0,
        name: "Weekly".into(),
        left,
        used_up: left == 0,
        lasts: None,
        resets: resets.map(|after| seconds() + after),
    };
    Some(orchard_runner::WhatIsLeft::percentages(vec![limit]))
}

/// The full name of the default, in the list of a tool.
fn full_default(models: &[OfferedModel]) -> Option<String> {
    let one = models.iter().find(|one| one.is_default == Some(true))?;
    Some(one.stands_for.as_ref().unwrap_or(&one.name).clone())
}

/// What a real one of this name would answer with.
fn played(models: &[OfferedModel], asked: Option<&str>) -> Option<String> {
    let Some(asked) = asked else {
        return full_default(models);
    };
    let listed = models.iter().find(|one| one.name == asked);
    let full = listed.and_then(|one| one.stands_for.clone());
    Some(full.unwrap_or_else(|| asked.into()))
}

/// Both in seconds since 1970. What was used until `read` is compared with the time until then, not
/// until now.
pub fn pace_at(limit: &orchard_runner::LeftOf, read: i64, now: i64) -> Option<Pace> {
    let limit = pace::Limit {
        left: limit.left,
        lasts: limit.lasts.map(|minutes| i64::from(minutes) * 60),
        resets: limit.resets,
    };
    pace::pace(limit, read, now)
}

/// Since 1970, as a tool says when a limit starts again.
fn seconds() -> i64 {
    now() / 1000
}

/// What such an account says in a demo about who pays, what is left and which models it has.
fn in_a_demo(kind: Plan) -> (&'static str, Says) {
    let limit = |of: Option<&str>, name: &str, left, hours: i64| orchard_runner::LeftOf {
        of: of.map(Into::into),
        group: 0,
        name: name.into(),
        left,
        used_up: left == 0,
        lasts: Some(if name == "Weekly" {
            7 * 24 * 60
        } else {
            5 * 60
        }),
        resets: Some(seconds() + hours * 3600),
    };
    let model =
        |name: &str, title: &str, stands_for: Option<&str>, efforts: &[&str]| OfferedModel {
            name: name.into(),
            title: Some(title.into()),
            stands_for: stands_for.map(Into::into),
            efforts: Some(efforts.iter().map(|one| (*one).into()).collect()),
            is_default: None,
        };
    const EFFORTS: &[&str] = &["low", "medium", "high", "xhigh"];
    let (pays, limits, mut models) = match kind {
        Plan::Claude => (
            "Claude Max plan",
            vec![],
            vec![
                model("opus", "Opus 5.6", Some("claude-opus-5-6"), EFFORTS),
                model("sonnet", "Sonnet 5.6", Some("claude-sonnet-5-6"), EFFORTS),
                model("haiku", "Haiku 5.5", Some("claude-haiku-5-5"), &[]),
            ],
        ),
        Plan::Codex | Plan::StandIn => (
            "ChatGPT Pro plan",
            vec![limit(None, "5 hours", 71, 2), limit(None, "Weekly", 6, 60)],
            vec![
                model("gpt-6.2-sol", "GPT-6.2 Sol", None, EFFORTS),
                model("gpt-6-luna", "GPT-6 Luna", None, &EFFORTS[..3]),
            ],
        ),
        Plan::Antigravity => (
            "Extra credits stay off.",
            vec![
                limit(Some("Gemini Models"), "Five hours", 100, 5),
                limit(Some("Gemini Models"), "Weekly", 83, 120),
            ],
            vec![
                model(
                    "gemini-4-hydrogen-high",
                    "Gemini 4 Hydrogen (High)",
                    None,
                    &[],
                ),
                model(
                    "gemini-4-hydrogen-low",
                    "Gemini 4 Hydrogen (Low)",
                    None,
                    &[],
                ),
            ],
        ),
    };
    models[0].is_default = Some(true);
    let left = orchard_runner::WhatIsLeft::percentages(limits);
    (pays, Says { left, models })
}

fn in_temporary(data: &Path, temporary: &Path) -> String {
    format!(
        "Orchard keeps its data in {}. That is in the temporary folder {}, and workers may write to \
         such folders. One that could write into Orchard's own folder could sign in as you. Start \
         Orchard with --data and a folder somewhere else.",
        data.display(),
        temporary.display()
    )
}

/// Orchard's `PATH` can be shorter than the one in a terminal, so this names every folder.
fn not_found(name: &str, program: &str, path: &str) -> String {
    let mut folders: Vec<_> = std::env::split_paths(path)
        .map(|folder| folder.display().to_string())
        .filter(|folder| !folder.is_empty())
        .collect();
    let mut seen = HashSet::new();
    folders.retain(|folder| seen.insert(folder.clone()));
    let looked = match folders.is_empty() {
        true => "nowhere, because its PATH is empty".into(),
        false => format!("in {}", folders.join(", ")),
    };
    format!(
        "{name} was not found. Orchard looked for `{program}` {looked}. Install it, or put its \
         folder on the PATH that Orchard starts with. Then start Orchard again."
    )
}

#[cfg(test)]
mod tests {
    use orchard_runner::{Kind, Reach as Where};
    use orchard_store::{AtLimit, Named};

    use super::{
        super::{Options, Orchard, Outside, SPACE, runs::older_store},
        *,
    };
    use crate::RoomTools;

    const AT: &str = "2026-12-23T10:03:00.000Z";

    #[test]
    fn the_demo_does_not_invent_a_balance_for_claude() {
        assert!(in_a_demo(Plan::Claude).1.left.limits.is_empty());
        assert!(!in_a_demo(Plan::Codex).1.left.limits.is_empty());
    }

    fn plain() -> Tools {
        let nowhere = Path::new("/nowhere");
        Tools::new("/nowhere", nowhere, None, nowhere, &All::default())
    }

    #[test]
    fn a_plan_is_named_only_if_the_host_knows_that_it_pays() {
        let work = format!("{BY_USE}0123456789ab");
        for (id, kind, is_on_its_plan, is) in [
            ("codex", AccountKind::Codex, true, Billed::Plan),
            (&*work, AccountKind::Claude, true, Billed::ByUse),
            // Its settings cannot be read, or it was taken away.
            (&*work, AccountKind::Claude, false, Billed::ByUse),
            ("else", AccountKind::Codex, false, Billed::Unknown),
            (STAND_IN, AccountKind::StandIn, false, Billed::Nobody),
        ] {
            assert_eq!(billed(id, kind, is_on_its_plan), is, "{id}");
        }

        let (tools, tool) = told();
        let on_a_plan = || tools.known[0].is_on_its_plan();
        assert!(!on_a_plan(), "nobody asked it yet");
        let answers = [
            ("It is slow", true, false),
            ("", false, true),
            ("It is slow", true, true),
            ("Codex is not signed in with ChatGPT", false, false),
            ("It is slow", true, false),
        ];
        for (text, passing, is) in answers {
            says(&tool, text, passing);
            if text.is_empty() {
                *lock(&tool.says) = None;
            }
            tools.ask("codex", Ask::Now, AT);
            assert_eq!(on_a_plan(), is, "{text}");
        }
        // One that is not installed.
        let plain = plain();
        assert!(plain.known.iter().all(|tool| !tool.is_on_its_plan()));
    }

    #[test]
    fn an_amount_cannot_promise_the_reserve() {
        let scripts = tempfile::tempdir().unwrap();
        for text in [
            r#"[{"key":"one","used":0,"unit":"%","total":100}]"#,
            r#"[{"key":"one"}]"#,
            "[]",
        ] {
            std::fs::write(scripts.path().join("left"), text).unwrap();
            let answer = played_left(scripts.path()).unwrap();
            assert!(matches!(rest_of(seconds(), answer, 10), RestNow::Unknown));
        }
        let rows: Vec<_> = (0..35)
            .map(|key| serde_json::json!({"key":key.to_string(),"used":key}))
            .collect();
        std::fs::write(
            scripts.path().join("left"),
            serde_json::to_vec(&rows).unwrap(),
        )
        .unwrap();
        let many = played_left(scripts.path()).unwrap();
        assert_eq!(many.rows.len(), 35);
        assert!(matches!(rest_of(seconds(), many, 10), RestNow::Unknown));
        std::fs::write(scripts.path().join("left"), "[{").unwrap();
        assert!(played_left(scripts.path()).is_none());
    }

    #[test]
    fn the_stand_in_exists_only_when_asked_for() {
        let ids = |tools: &Tools| tools.all().map(|t| t.id.to_owned()).collect::<Vec<_>>();
        let plain = plain();
        assert_eq!(ids(&plain), ["codex", "antigravity", "claude"]);
        assert!(plain.why_not(STAND_IN).is_some());
        let demo = Tools::new(
            "/nowhere",
            Path::new("/nowhere"),
            Some((Path::new("/orchard"), Path::new("/s"))),
            Path::new("/orchard"),
            &All::default(),
        );
        assert_eq!(demo.why_not(STAND_IN), None);
        // An ID that begins like this is always an account that is paid by use.
        assert!(demo.all().all(|tool| !tool.id.starts_with(BY_USE)));
        let demo = Tools::of_demo(Path::new("/orchard"), Path::new("/s"));
        assert_eq!(ids(&demo), ["codex", "antigravity", "claude"]);
        assert!(demo.why_not(STAND_IN).is_some());
    }

    /// They have the names of real ones, so nothing else may tell a run that it is one.
    #[test]
    fn behind_every_account_of_a_demo_is_a_script_and_never_a_tool() {
        let path = std::env::var("PATH").unwrap();
        let scripts = tempfile::tempdir().unwrap();
        let demo = Tools::of_demo(Path::new("/orchard"), scripts.path());
        let real = Tools::new(
            &path,
            Path::new("/nowhere"),
            None,
            Path::new("/orchard"),
            &All::default(),
        );
        for tool in &demo.known {
            assert!(matches!(tool.how, How::Script { .. }), "{}", tool.id);
            let account = AccountView {
                id: tool.id.clone(),
                name: tool.name.clone(),
                kind: tool.kind,
                budget: Spending::NoLimit,
                balanced: false,
                by_use: None,
                plugin: None,
                limit: None,
                at_limit: None,
                keeps: None,
            };
            assert_eq!(demo.show(&account, &[]).extra_access, None);
            assert_eq!(
                real.show(&account, &[]).extra_access.is_some(),
                tool.kind == Plan::Antigravity
            );
            assert_eq!(demo.reach(&account), Reach::HostOnly);
            assert_eq!(real.reach(&account), Reach::OwnLogins);
            assert_eq!(demo.who(&tool.id), Some(tool.id.clone()));
            assert_eq!(demo.sign_in(&tool.id), None);
            assert!(!demo.ask(&tool.id, Ask::Often, AT), "nobody is asked");
            assert!(demo.models(&tool.id).models.len() > 1);
            assert!(demo.default_model(&tool.id).is_some(), "it names a model");
            let left = demo.left(&tool.id, AT).unwrap().last.unwrap();
            let soon = left.read..left.read + 7 * 24 * 3600;
            let limits = left.found.unwrap().limits;
            assert_eq!(limits.is_empty(), tool.kind == Plan::Claude, "{}", tool.id);
            let known = |one: &orchard_runner::LeftOf| {
                one.lasts.is_some() && soon.contains(&one.resets.unwrap())
            };
            assert!(limits.iter().all(known), "{limits:?}");
        }
        assert!(demo.to_ask(Ask::Often).is_empty());
    }

    #[test]
    fn only_a_claude_plan_is_never_balanced() {
        let tools = plain();
        let balanced = tools.all().filter(|tool| tool.itself).map(|tool| tool.id);
        assert_eq!(balanced.collect::<Vec<_>>(), ["codex", "antigravity"]);
    }

    #[test]
    fn an_account_at_its_limit_is_not_available_and_says_until_when() {
        let said = "Usage limit reached.";
        let shown = |tools: &Tools, id: &str| {
            let account = AccountView {
                id: id.into(),
                name: id.into(),
                kind: Plan::StandIn,
                budget: Spending::NoLimit,
                balanced: false,
                by_use: None,
                plugin: None,
                limit: Some(AtLimit {
                    said: said.into(),
                    until: "2026-12-27T09:30:00Z".into(),
                    until_at: 1_798_363_800,
                    guessed: true,
                }),
                at_limit: None,
                keeps: None,
            };
            tools.show(&account, &[])
        };
        let limited = shown(
            &Tools::of_demo(Path::new("/orchard"), Path::new("/s")),
            "codex",
        );
        assert!(!limited.available);
        assert_eq!(limited.why.unwrap(), said);
        let limit = limited.limit.unwrap();
        assert_eq!(
            (&*limit.until, limit.guessed),
            ("2026-12-27T09:30:00Z", true)
        );
        // Trying anyway cannot help against this, so nothing offers it.
        let tools = plain();
        assert!(tools.ask("codex", Ask::Often, AT));
        let missing = shown(&tools, "codex");
        assert!(missing.why.unwrap().contains("was not found"));
        assert_eq!(missing.limit, None);
        assert_eq!(
            (missing.needs_restart, limited.needs_restart),
            (Some(true), None)
        );
    }

    #[test]
    fn a_tool_that_is_missing_says_so_once_it_was_asked() {
        let tools = plain();
        assert!(tools.why_not("codex").unwrap().contains("still asking"));
        assert!(tools.asking("codex") && !tools.asking("nobody"));
        assert!(tools.ask("codex", Ask::Often, AT));
        assert!(!tools.ask("codex", Ask::Often, AT), "a moment ago");
        assert!(!tools.asking("codex"));
        let why = tools.why_not("codex").unwrap();
        assert!(why.contains("looked for `codex` in /nowhere. "), "{why}");
        let why = not_found("Codex", "codex", "/a:/b::/a");
        assert!(why.contains("in /a, /b. "), "{why}");
        assert!(not_found("Codex", "codex", "").contains("PATH is empty"));
    }

    #[test]
    fn no_real_tool_starts_while_the_data_is_in_a_temporary_folder() {
        let open = tempfile::tempdir().unwrap();
        // A name is enough: such a tool is not even asked.
        std::fs::write(open.path().join("agy"), "").unwrap();
        let path = open.path().to_str().unwrap();
        let script = Some((Path::new("/orchard"), Path::new("/scripts")));
        let tools = Tools::new(
            path,
            open.path(),
            script,
            Path::new("/orchard"),
            &All::default(),
        );
        assert!(tools.ask("antigravity", Ask::Often, AT));
        let why = tools.why_not("antigravity").unwrap();
        assert!(why.contains(path), "{why}");
        assert!(why.ends_with("a folder somewhere else."), "{why}");
        assert_eq!(tools.why_not_start("antigravity"), Some(why));
        assert!(tools.adapter("antigravity", "t", "p", None, None).is_none());
        assert_eq!(tools.why_not(STAND_IN), None, "it only follows a script");
        let tools = Tools::new(
            path,
            Path::new("/nowhere"),
            script,
            Path::new("/orchard"),
            &All::default(),
        );
        assert!(tools.adapter("antigravity", "t", "p", None, None).is_some());
    }

    /// Says what it is told to, and counts how many ask at a time.
    #[derive(Default)]
    struct Told {
        commands: Mutex<CommandCheck>,
        says: Mutex<Option<WhyNot>>,
        asked: Mutex<(usize, usize)>,
        takes: Mutex<Duration>,
        version: Mutex<Option<String>>,
        who: Mutex<Option<String>>,
        offers: Mutex<Option<Vec<orchard_runner::Model>>>,
        listed: Mutex<usize>,
        left: Mutex<Option<Result<orchard_runner::WhatIsLeft, WhyNot>>>,
        read: Mutex<usize>,
        panics: AtomicBool,
    }

    impl Adapter for Told {
        fn kind(&self) -> orchard_runner::Kind {
            orchard_runner::Kind::Codex
        }
        fn commands(&self) -> CommandCheck {
            *lock(&self.commands)
        }
        fn available(&self) -> orchard_runner::Availability {
            lock(&self.asked).0 += 1;
            let alone = lock(&self.asked).1 == 0;
            assert!(alone, "two asked it at a time");
            lock(&self.asked).1 += 1;
            let takes = *lock(&self.takes);
            std::thread::sleep(takes.max(Duration::from_millis(50)));
            lock(&self.asked).1 -= 1;
            orchard_runner::Availability {
                version: lock(&self.version).clone(),
                why_not: lock(&self.says).clone(),
                who: lock(&self.who).clone(),
            }
        }
        fn models(&self) -> Option<Vec<orchard_runner::Model>> {
            *lock(&self.listed) += 1;
            lock(&self.offers).clone()
        }
        fn what_is_left(&self, _: &AtomicBool) -> Result<orchard_runner::WhatIsLeft, WhyNot> {
            *lock(&self.read) += 1;
            assert!(!self.panics.load(Ordering::Relaxed), "a mistake of ours");
            lock(&self.left).clone().expect("nobody may ask it")
        }
        fn prepare(
            &self,
            _: &orchard_runner::Assignment,
        ) -> orchard_runner::Result<orchard_runner::Launch> {
            unreachable!()
        }
        fn reader(&self) -> Box<dyn orchard_runner::Reader> {
            unreachable!()
        }
    }

    fn told() -> (Tools, Arc<Told>) {
        let told = Arc::new(Told::default());
        let mut tools = plain();
        tools.known.truncate(1);
        tools.known[0].how = How::Installed(told.clone());
        (tools, told)
    }

    #[test]
    fn a_command_warning_is_only_for_the_account_version_and_answer_the_owner_saw() {
        let mut tools = plain();
        let told = Arc::new(Told::default());
        let tool = tools
            .known
            .iter_mut()
            .find(|one| one.kind == Plan::Claude)
            .unwrap();
        tool.how = How::Installed(told.clone());
        let account = AccountView {
            id: tool.id.clone(),
            name: tool.name.clone(),
            kind: tool.kind,
            budget: Spending::NoLimit,
            balanced: false,
            by_use: None,
            plugin: None,
            limit: None,
            at_limit: None,
            keeps: None,
        };
        let id = &account.id;
        let ask = |result| {
            *lock(&told.commands) = result;
            tools.ask(id, Ask::Now, AT);
            tools.show(&account, &[])
        };
        for (check, words) in [
            (CommandCheck::Refused, "can't run commands"),
            (CommandCheck::Unknown, "couldn't tell"),
        ] {
            *lock(&told.version) = Some("one".into());
            let shown = ask(check);
            assert!(!shown.available);
            assert!(shown.why.as_ref().unwrap().contains(words));
            assert_eq!(tools.why_not_start(id), shown.why);
            assert!(!tools.policy(&account).provider_allowed);
            let seen = Some(shown.command_warning.as_deref().unwrap());
            tools.can_try(id, seen).unwrap();
            assert!(tools.policy_for(&account, seen).provider_allowed);
            assert!(tools.why_not_start(id).is_some(), "no standing permission");
            assert!(tools.can_try("codex", seen).is_err());
            *lock(&told.version) = Some("two".into());
            ask(check);
            assert_eq!(
                tools.can_try(id, seen).unwrap_err().error,
                Problem::Outdated
            );
            *lock(&told.version) = Some("one".into());
            assert!(
                ask(CommandCheck::Missing("socat"))
                    .command_warning
                    .is_none()
            );
            assert!(
                tools
                    .can_try(id, seen)
                    .unwrap_err()
                    .message
                    .contains("socat")
            );
            says(&told, "No account", false);
            assert!(ask(check).command_warning.is_none());
            assert!(
                tools
                    .can_try(id, seen)
                    .unwrap_err()
                    .message
                    .contains("No account")
            );
            *lock(&told.says) = None;
            assert!(ask(CommandCheck::Ready).available);
            assert_eq!(
                tools.can_try(id, seen).unwrap_err().error,
                Problem::Outdated
            );
            assert_eq!(tools.why_not_start(id), None);
        }
    }

    fn says(told: &Told, text: &str, passing: bool) {
        *lock(&told.says) = Some(WhyNot {
            signed_out: false,
            text: text.into(),
            passing,
        });
    }

    /// As if the last answer was this long ago.
    fn wait(tools: &Tools, time: Duration) {
        let mut known = lock(&tools.known[0].answer);
        known.asked = known.asked.map(|at| at.checked_sub(time).unwrap());
    }

    #[test]
    fn a_good_answer_stays_until_the_tool_says_another_definite_one() {
        let (tools, tool) = told();
        assert!(tools.ask("codex", Ask::Now, AT));
        says(&tool, "It is slow", true);
        assert!(tools.ask("codex", Ask::Now, "later"));
        assert_eq!(tools.why_not("codex"), None);
        let kept = lock(&tools.known[0].answer).kept().unwrap();
        assert_eq!((&*kept.at, &*kept.why), (AT, "It is slow."));
        assert!(!tools.asking("codex"), "the good answer still counts");
        assert!(tools.awaiting_sign_in("codex"));
        let start = tools.why_not_start("codex").unwrap();
        assert_eq!(start, "It is slow. That can pass, so try again.");
        assert!(!tools.ask("codex", Ask::Now, "later"), "the page knows it");

        says(&tool, "It is signed out", false);
        assert!(tools.ask("codex", Ask::Now, "later"));
        assert_eq!(tools.why_not("codex").unwrap(), "It is signed out.");
        assert_eq!(tools.why_not_start("codex").unwrap(), "It is signed out.");
        assert!(!tools.awaiting_sign_in("codex"));
        says(&tool, "It is slow", true);
        assert!(tools.ask("codex", Ask::Now, "later"));
        let why = "It is slow. Orchard asks again by itself.";
        assert_eq!(tools.why_not("codex").unwrap(), why);
        assert!(tools.asking("codex"), "nothing definite counts now");
        assert!(tools.awaiting_sign_in("codex"));
        *lock(&tool.says) = None;
        assert!(tools.ask("codex", Ask::Now, "later"));
        assert_eq!(tools.why_not_start("codex"), None);
        assert!(!tools.awaiting_sign_in("codex"));
        assert_eq!(lock(&tools.known[0].answer).kept(), None);
    }

    fn weekly(left: u8) -> orchard_runner::WhatIsLeft {
        let weekly = orchard_runner::LeftOf {
            of: None,
            group: 0,
            name: "Weekly".into(),
            left,
            used_up: left == 0,
            lasts: None,
            resets: None,
        };
        orchard_runner::WhatIsLeft::percentages(vec![weekly])
    }

    /// As a page does it that asks once more after the event. Gives when the last reading was.
    fn left(tools: &Tools, at: &str) -> Option<String> {
        if let Some(begins) = tools.left("codex", AT).unwrap().begins {
            tools.read_left("codex", begins, at.into());
        }
        Some(tools.left("codex", AT).unwrap().last?.at)
    }

    #[test]
    fn what_is_left_is_read_once_a_minute_and_only_from_a_tool_that_is_ready() {
        let (tools, tool) = told();
        says(&tool, "It is signed out", false);
        tools.ask("codex", Ask::Now, AT);
        let why = tools.left("codex", AT).err();
        assert_eq!(why.unwrap(), "It is signed out.");
        assert_eq!(*lock(&tool.read), 0, "it could open a browser");

        *lock(&tool.says) = None;
        tools.ask("codex", Ask::Now, AT);
        *lock(&tool.left) = Some(Ok(weekly(11)));
        assert_eq!(left(&tools, "first").unwrap(), "first");
        let slow = WhyNot {
            signed_out: false,
            text: "It is slow".into(),
            passing: true,
        };
        *lock(&tool.left) = Some(Err(slow.clone()));
        assert_eq!(left(&tools, "soon").unwrap(), "first");
        assert_eq!(*lock(&tool.read), 1);
        // Also if the computer slept meanwhile.
        let slept = || {
            let mut left = lock(&tools.known[0].left);
            left.last.as_mut().unwrap().counts = Deadline::slept_through();
        };
        slept();
        // An older number is no answer to the newer question.
        assert_eq!(left(&tools, "later").unwrap(), "later");
        let last = tools.left("codex", AT).unwrap().last.unwrap();
        assert_eq!(last.found, Err(slow));
        assert_eq!(left(&tools, "soon").unwrap(), "later", "not over and over");

        slept();
        tools.stop_reading();
        assert!(tools.left("codex", AT).unwrap().begins.is_none());
        assert!(tools.left(STAND_IN, AT).is_err());
        assert!(tools.left("nobody", AT).is_err());
    }

    /// Neither Codex on a plan nor Antigravity says who is signed in.
    #[test]
    fn what_is_left_is_not_of_whoever_was_signed_in_before() {
        let (tools, tool) = told();
        tools.ask("codex", Ask::Now, AT);
        assert_eq!(tools.who("codex"), None);
        *lock(&tool.left) = Some(Ok(weekly(11)));
        left(&tools, "first").unwrap();
        tools.owner_asked("codex");
        let now = tools.left("codex", AT).unwrap();
        assert!(now.last.is_none() && now.is_reading);
        // Still while that one runs, the owner asks once more.
        let second = tools.left("codex", AT).unwrap();
        assert!(second.begins.is_none(), "one at a time");
        tools.owner_asked("codex");
        tools.read_left("codex", now.begins.unwrap(), "too early".into());
        let now = tools.left("codex", AT).unwrap();
        assert!(now.last.is_none() && now.begins.is_some());
        tools.read_left("codex", now.begins.unwrap(), "after it".into());
        assert_eq!(left(&tools, "soon").unwrap(), "after it");

        // If a tool does say it, or has another version, nobody has to ask.
        *lock(&tool.who) = Some("another".into());
        tools.ask("codex", Ask::Now, AT);
        assert_eq!(left(&tools, "another").unwrap(), "another");
    }

    /// Nothing that was read before the run ended counts, also if a page reads it at that moment.
    #[test]
    fn after_a_limit_the_tool_shows_when_it_resets() {
        let (tools, tool) = told();
        assert_eq!(
            tools.when_it_resets("codex", AT),
            None,
            "nobody asked it yet"
        );
        tools.ask("codex", Ask::Now, AT);
        *lock(&tool.left) = Some(Ok(weekly(11)));
        left(&tools, "before it");
        let soon = seconds() + 3600;
        let mut used_up = weekly(0);
        used_up.limits[0].resets = Some(soon);
        *lock(&tool.left) = Some(Ok(used_up));
        assert_eq!(tools.when_it_resets("codex", AT), Some(soon));

        lock(&tools.known[0].left).forget();
        let page = tools.left("codex", AT).unwrap();
        let found = std::thread::scope(|all| {
            let asks = all.spawn(|| tools.when_it_resets("codex", AT));
            while lock(&tools.known[0].left).round < 3 {
                std::thread::yield_now();
            }
            tools.read_left("codex", page.begins.unwrap(), "too early".into());
            asks.join().unwrap()
        });
        assert_eq!(found, Some(soon));
        assert_eq!(*lock(&tool.read), 4);

        *lock(&tool.left) = Some(Ok(weekly(1)));
        assert_eq!(tools.when_it_resets("codex", AT), None);
        tool.panics.store(true, Ordering::Relaxed);
        assert_eq!(tools.when_it_resets("codex", AT), None, "and it asks once");
        assert_eq!(*lock(&tool.read), 6);
        assert_eq!(tools.when_it_resets("nobody", AT), None);
    }

    #[test]
    fn a_start_by_itself_reads_what_is_left_and_guesses_nothing() {
        let (tools, tool) = told();
        assert!(tools.rest("codex", AT, 20).is_err(), "nobody asked it yet");
        assert_eq!(tools.rest_known("codex", 20), None);
        tools.ask("codex", Ask::Now, AT);
        assert_eq!(tools.rest_known("codex", 20), None, "it did not say it yet");
        *lock(&tool.left) = Some(Ok(weekly(20)));
        let start = Instant::now();
        assert_eq!(tools.rest("codex", AT, 20), Ok(RestNow::Enough));
        let still = |keeps, since| tools.rest_still_there("codex", keeps, since);
        assert_eq!(still(20, start), Some(true));
        assert_eq!(still(21, start), Some(false), "the owner keeps more by now");
        let later = Instant::now();
        assert_eq!(
            still(20, later),
            Some(false),
            "it was read for something else"
        );
        // Somebody else can have signed in since, and no tool says so.
        *lock(&tool.left) = Some(Ok(weekly(19)));
        let below = RestNow::Below(weekly(19).limits.remove(0));
        assert_eq!(tools.rest("codex", AT, 20), Ok(below), "never an old one");
        assert_eq!(still(20, start), Some(false));
        let known = || tools.rest_known("codex", 20);
        let change =
            |how: &dyn Fn(&mut Read)| how(lock(&tools.known[0].left).last.as_mut().unwrap());
        let over = || Deadline::after(Duration::ZERO);
        // It holds a start back for longer than a minute, and nobody is asked for that.
        change(&|read| read.counts = over());
        assert!(matches!(known(), Some(Ok(RestNow::Below(_)))));
        change(&|read| read.by = (None, Some("somebody else".into())));
        assert_eq!(known(), None, "it is about another person");
        tools.ask("codex", Ask::Now, AT);
        lock(&tools.known[0].left).forget();
        tools.rest("codex", AT, 20).unwrap();
        change(&|read| read.read -= 30);
        change(&|read| read.found.as_mut().unwrap().limits[0].resets = Some(seconds() - 10));
        assert_eq!(known(), None, "the limit started again");
        change(&|read| read.found = Ok(weekly(19)));
        assert!(known().is_some());
        change(&|read| read.holds_back = over());
        assert_eq!(known(), None, "never an old one");
        lock(&tools.known[0].left).forget();
        let why = WhyNot {
            signed_out: false,
            text: "It took too long".into(),
            passing: true,
        };
        *lock(&tool.left) = Some(Err(why));
        let said = tools.rest("codex", AT, 20);
        assert_eq!(said, Err("It took too long".into()));
        assert_eq!(known(), Some(said));
        change(&|read| read.counts = over());
        assert_eq!(known(), None, "that can have passed");

        // The other questions before a start can take longer than a minute, or the computer slept.
        *lock(&tool.left) = Some(Ok(weekly(90)));
        assert_eq!(tools.rest("codex", AT, 20), Ok(RestNow::Enough));
        change(&|read| read.counts = over());
        assert_eq!(still(20, start), None);

        // One of them started again after the reading, and it can have been the one with the least left.
        let now = seconds();
        let mut two = weekly(90);
        two.limits.extend(weekly(3).limits);
        two.limits[1].resets = Some(now - 10);
        assert_eq!(rest_of(now - 30, two.clone(), 20), RestNow::Unknown);
        assert!(matches!(rest_of(now - 5, two, 20), RestNow::Below(_)));

        // The tool forbids the use, and no share shows why.
        let mut forbidden = weekly(90);
        forbidden.more = true;
        assert_eq!(rest_of(now, forbidden, 20), RestNow::Unknown);
    }

    #[test]
    fn the_pace_is_that_of_the_reading_and_not_of_now() {
        let (tools, tool) = told();
        tools.ask("codex", Ask::Now, AT);
        *lock(&tool.left) = Some(Ok(weekly(11)));
        let before = seconds();
        left(&tools, "first");
        let read = tools.left("codex", AT).unwrap().last.unwrap().read;
        assert!((before..=seconds()).contains(&read));

        // 100 of its 300 minutes are gone, and 39 of a hundred used.
        let limit = orchard_runner::LeftOf {
            left: 61,
            lasts: Some(300),
            resets: Some(read + 200 * 60),
            ..weekly(0).limits[0].clone()
        };
        let is = |read, now| pace_at(&limit, read, now).map(|pace| pace.is);
        let later = read + 9 * 60;
        assert_eq!(is(read, later), Some(pace::Is::Over));
        assert_eq!(
            is(later, later),
            Some(pace::Is::On),
            "the same use, but read later"
        );
        assert_eq!(is(read, read + 10 * 60), None);
    }

    /// Issue 483. The owner signed in again in a terminal and tapped nothing here.
    #[test]
    fn a_tool_that_was_signed_out_meanwhile_brings_back_no_older_number() {
        let (tools, tool) = told();
        tools.ask("codex", Ask::Now, AT);
        *lock(&tool.left) = Some(Ok(weekly(11)));
        assert_eq!(left(&tools, "first").unwrap(), "first");
        // It was only slow, so it is still the same one.
        says(&tool, "It is slow", true);
        tools.ask("codex", Ask::Now, AT);
        assert_eq!(left(&tools, "soon").unwrap(), "first");
        let out_and_in = || {
            says(&tool, "It is signed out", false);
            lock(&tool.says).as_mut().unwrap().signed_out = true;
            assert_eq!(
                tools.observe("codex", Ask::Now, AT),
                (true, Some(orchard_store::SignIn::Out))
            );
            *lock(&tool.says) = None;
            tools.ask("codex", Ask::Now, AT);
        };
        out_and_in();
        let now = tools.left("codex", AT).unwrap();
        assert!(now.last.is_none(), "the number of the first one came back");
        // Also one that was being read when that happened.
        out_and_in();
        tools.read_left("codex", now.begins.unwrap(), "too early".into());
        assert!(tools.left("codex", AT).unwrap().last.is_none());
    }

    /// Issue 483. A page asks once more after each event, so a reading without an answer would go on for ever.
    #[test]
    fn a_reading_that_panics_is_an_answer_and_does_not_begin_again_at_once() {
        let (tools, tool) = told();
        tools.ask("codex", Ask::Now, AT);
        tool.panics.store(true, Ordering::Relaxed);
        for _ in 0..3 {
            assert_eq!(left(&tools, "first").unwrap(), "first");
        }
        assert_eq!(*lock(&tool.read), 1, "over and over");
        let last = tools.left("codex", AT).unwrap().last.unwrap();
        let why = last.found.unwrap_err();
        assert_eq!(why.text, "Orchard could not read from Codex what is left");
        assert!(why.passing);
    }

    /// Nobody asks for it by themselves, because that starts the tool once more.
    #[test]
    fn a_list_of_models_counts_until_the_version_or_the_sign_in_changes() {
        let (tools, tool) = told();
        let times = || *lock(&tool.listed);
        let names = || {
            let found = tools.models("codex");
            let names = found.models.into_iter().map(|model| model.name);
            (names.collect::<Vec<_>>(), found.why)
        };
        assert!(names().1.unwrap().contains("still asking"));
        tools.ask("codex", Ask::Now, AT);
        assert_eq!(times(), 0, "it was only asked whether it is ready");

        let silent = "Codex does not say which models it has.";
        assert_eq!(names(), (vec![], Some(silent.into())));
        assert_eq!((names().1.is_some(), times()), (true, 1));
        let older = |age| {
            let mut listed = lock(&tools.known[0].listed);
            let listed = listed.as_mut().unwrap();
            listed.asked = listed.asked.checked_sub(age).unwrap();
        };
        older(FRESH);
        *lock(&tool.offers) = Some(vec![orchard_runner::Model {
            name: "big".into(),
            title: "Big".into(),
            stands_for: None,
            efforts: vec!["low".into()],
            is_default: true,
        }]);
        for _ in 0..2 {
            assert_eq!(names(), (vec!["big".into()], None));
            assert_eq!(tools.default_model("codex").as_deref(), Some("big"));
            assert_eq!(times(), 2);
        }
        // It does not say who is signed in, so that can have changed unseen.
        older(LISTED);
        assert_eq!((names().0.len(), times()), (1, 3));
        for (changed, now) in [(&tool.who, 4), (&tool.version, 5)] {
            *lock(changed) = Some("another".into());
            tools.ask("codex", Ask::Now, AT);
            assert_eq!((names().0.len(), times()), (1, now));
            older(LISTED);
            assert_eq!((names().0.len(), times()), (1, now));
        }
        says(&tool, "It is signed out", false);
        tools.ask("codex", Ask::Now, AT);
        assert_eq!(names(), (vec![], Some("It is signed out.".into())));
        assert_eq!(times(), 5);
    }

    /// Nobody would see a mistake there, and nobody asks a tool often in the background.
    #[test]
    fn a_start_that_nobody_taps_looks_at_a_new_list_and_waits_long_for_a_model_that_is_gone() {
        let (tools, tool) = told();
        let times = || *lock(&tool.listed);
        let offers = |name: &str| {
            *lock(&tool.offers) = Some(vec![orchard_runner::Model {
                name: name.into(),
                title: name.into(),
                stands_for: None,
                efforts: vec![],
                is_default: false,
            }]);
        };
        let older = |age: Duration| {
            let mut listed = lock(&tools.known[0].listed);
            let listed = listed.as_mut().unwrap();
            listed.asked = listed.asked.checked_sub(age).unwrap();
        };
        let unfit = |offered: &[OfferedModel]| {
            let there = offered.is_empty() || offered.iter().any(|one| one.name == "big");
            (!there).then(|| "gone".to_owned())
        };
        let known = || tools.known_misfit("codex", unfit);
        // Whether it goes, as somebody who starts it would find out.
        let goes = || unfit(&tools.models_for_a_start("codex", unfit).models).is_none();
        *lock(&tool.who) = Some("me".into());
        tools.ask("codex", Ask::Now, AT);
        assert_eq!(known(), None, "nobody asked yet");

        // For the page and for a tap, a list counts as long as this version and sign-in do.
        offers("big");
        assert_eq!(tools.models("codex").models[0].name, "big");
        older(Duration::from_secs(50));
        assert!(goes());
        assert_eq!(times(), 1, "from a moment ago");
        offers("small");
        older(Duration::from_secs(10));
        assert_eq!(tools.models("codex").models[0].name, "big");
        assert_eq!((times(), known()), (1, None));
        assert!(!goes());
        assert_eq!((times(), known()), (2, Some("gone".into())));

        // It is back, and nobody notices for ten minutes.
        offers("big");
        older(MISSED - Duration::from_secs(5));
        assert!(!goes());
        assert_eq!((times(), known()), (2, Some("gone".into())));
        older(Duration::from_secs(5));
        assert_eq!(known(), None);
        assert!(goes());
        assert_eq!(times(), 3);

        // The owner asked the tool, or somebody else is signed in: then at once.
        offers("small");
        tools.owner_asked("codex");
        assert!(!goes());
        offers("big");
        assert_eq!((times(), known()), (4, Some("gone".into())));
        tools.owner_asked("codex");
        assert_eq!((times(), known()), (4, None));
        assert!(goes());
        offers("small");
        older(FRESH);
        assert!(!goes());
        *lock(&tool.who) = Some("somebody else".into());
        tools.ask("codex", Ask::Now, AT);
        assert_eq!((times(), known()), (6, None));

        // One that says nothing decides about the name itself.
        *lock(&tool.offers) = None;
        assert!(goes());
        assert_eq!((times(), known()), (7, None));
    }

    #[test]
    fn nothing_starts_on_an_account_that_cannot_be_held_to_its_place() {
        let why_not = |server: &str, place: Option<Where>, holder| {
            let bill = Bill {
                token: vec![],
                mark: String::new(),
                server: server.into(),
                route: place.map(Route::Direct),
            };
            let why = bill.why_not(holder);
            why.map(|why| (why.text, why.passing))
        };
        let why = why_not("gateway.example:443", None, None).unwrap().0;
        assert!(why.contains("where gateway.example:443 is"), "{why}");
        assert_eq!(why_not("127.0.0.1:80", Some(Where::Outside), None), None);
        // No Linux can do it without the program that hands over the ports.
        let broken = Holder {
            private: std::env::temp_dir(),
            helper: GuardCommand {
                program: "/nowhere/orchard".into(),
                args: vec![],
            },
            port: OnceLock::from(4777),
        };
        for (server, place, says, passes) in [
            (
                "127.0.0.1:4000",
                Where::ThisComputer,
                "to keep its tool to",
                false,
            ),
            ("127.0.0.1:80", Where::ThisComputer, "below 1024", false),
            (
                "localhost:4777",
                Where::ThisComputer,
                "Orchard itself",
                false,
            ),
            (
                "127.0.0.1:4000",
                Where::Outside,
                "Now it leads to a server on this computer",
                false,
            ),
            (
                "169.254.169.254:4000",
                Where::Outside,
                "nothing that a run may reach",
                false,
            ),
            ("nowhere.invalid:443", Where::Outside, "was not found", true),
        ] {
            let (why, passing) = why_not(server, Some(place), Some(&broken)).unwrap();
            assert!(why.contains(says), "{server}: {why}");
            assert_eq!(passing, passes, "{why}");
        }
    }

    /// Why nothing starts there behind this proxy, whose place the owner confirmed as `reach`.
    /// Orchard itself is at 4777.
    fn why_not_behind(proxy: &str, server: &str, reach: Where, is_held: bool) -> String {
        let holder = Holder {
            private: std::env::temp_dir(),
            helper: GuardCommand {
                program: "/nowhere/orchard".into(),
                args: vec![],
            },
            port: OnceLock::from(4777),
        };
        let bill = Bill {
            token: vec![],
            mark: String::new(),
            server: server.into(),
            route: Some(Route::Proxy {
                server: proxy.into(),
                reach,
            }),
        };
        bill.why_not(is_held.then_some(&holder)).unwrap().text
    }

    /// Nobody looks for this name, so it is no reason.
    const BEHIND: &str = "gateway.invalid:443";

    #[test]
    fn nothing_starts_behind_a_proxy_that_cannot_lead_to_the_gateway() {
        let near = "127.0.0.1:4000";
        for (server, proxy, says) in [
            // Only the program that hands over the ports is missing.
            (BEHIND, "127.0.0.1:3128", "to keep its tool to"),
            (BEHIND, "127.0.0.1:80", "to keep its tool to"),
            (BEHIND, "127.0.0.1:4777", "is Orchard itself"),
            (BEHIND, "127.0.0.1:4777", "with another one"),
            (near, "127.0.0.1:3128", "not on the internet"),
            // By a name that only the proxy knows, it could lead there.
            (
                "gateway.invalid:4777",
                "127.0.0.1:3128",
                "the number of Orchard itself, and your proxy is on this computer",
            ),
        ] {
            let why = why_not_behind(proxy, server, Where::ThisComputer, true);
            assert!(why.contains(says), "{server} by {proxy}: {why}");
        }
    }

    #[test]
    fn nothing_starts_behind_a_proxy_that_is_somewhere_else_now() {
        let why = why_not_behind("127.0.0.1:3128", BEHIND, Where::OwnNetwork, true);
        let says = "Now it leads to a server on this computer";
        assert!(why.contains(says), "{why}");
    }

    #[test]
    fn nothing_starts_behind_a_proxy_where_nobody_holds_the_tool() {
        let why = why_not_behind("127.0.0.1:3128", BEHIND, Where::ThisComputer, false);
        assert!(why.ends_with(NOT_HELD), "{why}");
    }

    fn gateway() -> ByUse {
        ByUse {
            name: "Work".into(),
            program: Program::Codex,
            address: Some("https://gateway.example/v1".into()),
            models: vec!["one".into(), "two".into()],
            headers: Default::default(),
            command: vec!["/bin/token".into()],
            place: Some(Where::Outside),
            proxy: None,
        }
    }

    #[test]
    fn only_a_usable_proxy_appears_in_the_warning_at_a_start() {
        let mut account = ByUse {
            place: None,
            proxy: Some(Proxy {
                server: "proxy.example:3128".into(),
                place: Where::OwnNetwork,
            }),
            ..gateway()
        };
        let tool = Tool::by_use(&account, How::Installed(Arc::new(Told::default())));
        let warning = tool.extra_access().unwrap();
        assert!(warning.contains(if OnlyGateway::EXISTS {
            "proxy.example:3128"
        } else {
            "cannot limit connections"
        }));
        account.proxy.as_mut().unwrap().server = "invalid:example@proxy.example:3128".into();
        let refused = Tool::unfit(&account, How::Refused("Invalid proxy".into()));
        assert_eq!(refused.extra_access(), None);
    }

    #[test]
    fn an_account_that_is_paid_by_use_has_the_models_that_the_owner_named() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("codex"), "").unwrap();
        let account = gateway();
        let path = dir.path().to_str().unwrap();
        let mut tools = Tools::new(
            path,
            Path::new("/nowhere"),
            None,
            Path::new("/orchard"),
            &All {
                fit: vec![account],
                unusable: vec![],
            },
        );
        // Whether this computer can hold it is another question.
        tools.holder = None;
        let tool = Arc::new(Told::default());
        let place = tools.known.len() - 1;
        tools.known[place].how = How::Installed(tool.clone());
        let id = tools.known[place].id.clone();
        tools.ask(&id, Ask::Now, AT);
        let found = tools.models(&id);
        assert_eq!(found.why, None);
        let found = found
            .models
            .iter()
            .map(|model| (&*model.name, &model.efforts));
        assert_eq!(found.collect::<Vec<_>>(), [("one", &None), ("two", &None)]);
        let unfit = |offered: &[OfferedModel]| {
            let there = offered.iter().any(|one| one.name == "three");
            (!there).then(|| "gone".to_owned())
        };
        assert_eq!(tools.known_misfit(&id, unfit), Some("gone".into()));
        assert_eq!(*lock(&tool.listed), 0, "nobody has to ask for them");
    }

    #[test]
    fn a_tool_that_said_nothing_definite_is_asked_again_soon_and_then_less_often() {
        let (tools, tool) = told();
        says(&tool, "It is slow", true);
        let mut last = Duration::ZERO;
        tools.ask("codex", Ask::Often, AT);
        for time in [10, 30, 60, 300, 300].map(Duration::from_secs) {
            assert!(time >= last);
            last = time;
            wait(&tools, time - Duration::from_secs(5));
            assert!(tools.to_ask(Ask::Due).is_empty(), "{time:?}");
            wait(&tools, Duration::from_secs(5));
            assert_eq!(tools.to_ask(Ask::Due), ["codex"], "{time:?}");
            tools.ask("codex", Ask::Due, AT);
        }
        for (why, passing) in [(None, false), (Some("It is signed out"), true)] {
            *lock(&tool.says) = why.map(|why: &str| WhyNot {
                signed_out: false,
                text: why.into(),
                passing: !passing,
            });
            tools.ask("codex", Ask::Now, AT);
            wait(&tools, Duration::from_secs(3000));
            assert!(tools.to_ask(Ask::Due).is_empty(), "{why:?} is definite");
        }
    }

    #[test]
    fn nobody_asks_a_tool_twice_at_a_time() {
        let (tools, tool) = told();
        std::thread::scope(|scope| {
            for when in [Ask::Now, Ask::Often, Ask::Now, Ask::Due, Ask::Now] {
                let tools = &tools;
                scope.spawn(move || tools.ask("codex", when, AT));
            }
        });
        // Those that came after the first question began share the second one.
        let times = lock(&tool.asked).0;
        assert!((1..=2).contains(&times), "{times}");
        tools.ask("codex", Ask::Now, AT);
        assert_eq!(lock(&tool.asked).0, times + 1);
    }

    /// The tool looks, then the owner signs in another way, and only then does the tool answer.
    #[test]
    fn an_answer_to_a_question_from_before_is_not_enough() {
        let (tools, tool) = told();
        *lock(&tool.takes) = Duration::from_millis(400);
        std::thread::scope(|scope| {
            scope.spawn(|| tools.ask("codex", Ask::Often, AT));
            while lock(&tool.asked).0 == 0 {
                std::thread::sleep(Duration::from_millis(5));
            }
            let wanted = Instant::now();
            assert!(!tools.ask("codex", Ask::Often, AT), "somebody asks already");
            tools.ask("codex", Ask::Now, AT);
            assert_eq!(lock(&tool.asked).0, 2);
            assert_eq!(tools.why_still_unsure("codex", wanted), None);
        });
    }

    /// An Orchard with that one tool. Pages can listen to it.
    async fn orchard() -> (Orchard, Arc<Told>, Arc<crate::Feed>, tempfile::TempDir) {
        let (dir, (tools, tool)) = (tempfile::tempdir().unwrap(), told());
        let options = Options {
            data: dir.path().into(),
            program: PathBuf::new(),
            packs: vec![],
            bundles: vec![],
            own_pack: PathBuf::new(),
            run_checks: PathBuf::new(),
            own_kinds: PathBuf::new(),
            path: String::new(),
            stand_in: None,
            demo: None,
        };
        let mut orchard = Orchard::open(options).await.unwrap();
        let feed = Arc::<crate::Feed>::default();
        let parts = Arc::get_mut(&mut orchard.0).unwrap();
        parts.tools = tools;
        let (port, key) = (0, crate::HostKey::new());
        let outside = Outside {
            port,
            key,
            feed: feed.clone(),
            tools: RoomTools::none(),
        };
        assert!(parts.outside.set(outside).is_ok());
        (orchard, tool, feed, dir)
    }

    #[tokio::test]
    async fn a_start_needs_an_answer_from_a_moment_ago() {
        let (orchard, tool, _feed, _dir) = orchard().await;
        let start = || orchard.ask_before_start("codex");
        let (tools, times) = (&orchard.tools, || lock(&tool.asked).0);
        for asked in [1, 1] {
            assert!(start().await.is_ok());
            assert_eq!(times(), asked);
        }
        wait(tools, FRESH);
        assert!(start().await.is_ok());
        assert_eq!(times(), 2, "it has to say it again");

        // It still thinks, and the owner may have signed in another way since.
        wait(tools, FRESH);
        *lock(&tool.takes) = Duration::from_millis(1500);
        let refused = start().await.unwrap_err();
        let why = "Codex is too slow at the moment. That can pass, so try again.";
        assert_eq!(refused.message, why);
        assert_eq!(tools.why_not("codex"), None, "the page still shows it");

        *lock(&tool.takes) = Duration::ZERO;
        says(&tool, "It is signed in with a key", false);
        assert!(start().await.is_ok(), "it answered");
        let why = "It is signed in with a key.";
        assert_eq!(tools.why_not_start("codex").unwrap(), why);
    }

    /// Codex does not say it itself, and the next version can have another one.
    #[tokio::test]
    async fn a_run_of_codex_keeps_the_name_of_its_default() {
        let (orchard, tool, _feed, _dir) = orchard().await;
        orchard.tools.ask("codex", Ask::Now, AT);
        *lock(&tool.offers) = Some(vec![orchard_runner::Model {
            name: "big".into(),
            title: "Big".into(),
            stands_for: None,
            efforts: vec![],
            is_default: true,
        }]);
        let database = orchard.places.database();
        let setup = older_store::Host::open(&database);
        let started = setup.await.unwrap();
        let started = started.start(SPACE, "build", orchard_store::Reach::HostOnly);
        let worker = started.await.unwrap().unwrap();
        orchard.note_default(&worker, "codex", Kind::Claude, (None, Some("old".into())));
        orchard.note_default(&worker, "codex", Kind::Codex, (Some("small"), None));
        let begun = orchard.work.receiver_count();
        assert_eq!(begun, 0, "these say it, or were told");
        // One that goes on keeps what it had, whatever the default is by now.
        for (had, kept) in [(None, "big"), (Some("old".to_owned()), "old")] {
            orchard.note_default(&worker, "codex", Kind::Codex, (None, had));
            let heard = tokio::time::timeout(Duration::from_secs(20), orchard.news.notified());
            assert!(heard.await.is_ok());
            let again = Named {
                model: kept.into(),
                answered: false,
            };
            let is_news = orchard.store.name_model(&worker, &again).await.unwrap();
            assert!(!is_news, "{kept} is kept already");
        }

        // Whoever answers again after another one is the last one again.
        let mut news = Vec::new();
        for model in ["opus", "haiku", "opus", "opus", "haiku"] {
            let named = Named {
                model: model.into(),
                answered: true,
            };
            news.push(orchard.store.name_model(&worker, &named).await.unwrap());
        }
        assert_eq!(news, [true, true, true, false, true]);
    }

    #[tokio::test]
    async fn a_page_hears_an_answer_that_nobody_waited_for() {
        let (orchard, tool, feed, _dir) = orchard().await;
        *lock(&tool.takes) = Duration::from_millis(1500);
        let mut news = feed.listen();
        let called = Instant::now();
        orchard.ask_in_time("codex").await;
        assert!(orchard.tools.why_not("codex").is_some(), "it still thinks");
        assert!(!orchard.tools.answered_since("codex", called));
        assert!(!news.has_changed().unwrap());
        let heard = tokio::time::timeout(Duration::from_secs(20), news.changed());
        assert!(heard.await.is_ok());
        assert_eq!(orchard.tools.why_not("codex"), None);
        assert!(orchard.tools.answered_since("codex", called));
    }

    #[tokio::test]
    async fn a_slow_tool_does_not_keep_orchard_from_stopping() {
        let (orchard, tool, _feed, _dir) = orchard().await;
        *lock(&tool.takes) = Duration::from_secs(5);
        orchard.ask_tools(Ask::Often);
        while lock(&tool.asked).1 == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let began = Instant::now();
        assert!(orchard.close(Duration::from_secs(20)).await);
        assert!(began.elapsed() < Duration::from_secs(3));
    }
}
