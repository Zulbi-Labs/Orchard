//! Looks at things outside through the programs of their artifact types, and shows what came of it. Orchard
//! looks by itself while a task needs it, and at once when the page or an agent asks.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    env,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use orchard_core::{
    Disposition,
    artifact::{
        self, Contained, Contains, Drafted, GAP, GONE, Logs, Measurement, Of, Type, Value, Values,
        shown,
    },
    moment::moment_of,
    request::State,
};
use orchard_packs::{
    self as packs, Ask, Find, Follow, Kind as OfPacks, MOST_ASKED, MOST_CHANGES, MOST_FOLLOWED,
    Seen, Tone as ToneOfKind,
};
use orchard_runner::Held;
use orchard_store::{
    self as store, About, ArtifactNewsView, ArtifactView, EntryView, Kept, LinkView, LinkedBy,
    NewLink, NewsWaitView, ToLook,
};
use tokio::{runtime::Handle, sync::OwnedMutexGuard};

use super::{
    Orchard, Reply, SPACE,
    acting::{actions_here, asked_state},
    blocking, fault,
    kinds::{AllKinds, Known, actions, field_type, how, how_of, scalar, shown_fields},
    lock, nothing_here,
    owner::{Did, did, fits, needs_words, outdated, tap},
    runs::now,
    show::moment,
    who_may::{read_all, read_all_agents},
};
use crate::{by_use::Token, types::*};

mod diff;
use diff::OpenDiffs;

const LONGEST_ID: usize = 500;
const LONGEST_NAME: usize = 1_000;
/// As in the contract for artifact types.
const LONGEST_PLACE: usize = 300;
const LONGEST_ROLE: usize = 300;

/// Why Orchard looks at something that the owner did not ask about.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum LookAs {
    /// Nobody looked for a while. Whoever looks before its turn comes has done it.
    Due,
    /// The owner changed what counts there. Another look can have begun with what counted before.
    Different,
}

/// What the Host itself knows about its looks. All of it may be forgotten.
#[derive(Default)]
pub(super) struct Looks {
    /// One look or action at one artifact at a time.
    turns: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// The artifact types that are asked by themselves right now.
    busy: Mutex<BTreeSet<String>>,
    /// Why an artifact type could read nothing the last time.
    why: Mutex<BTreeMap<String, String>>,
    diffs: Mutex<OpenDiffs>,
    stop: Arc<AtomicBool>,
}

impl Looks {
    pub fn why(&self, kind: &str) -> Option<String> {
        lock(&self.why).get(kind).cloned()
    }

    /// Ends every program of an artifact type that runs.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub async fn turn(&self, artifact: &str) -> OwnedMutexGuard<()> {
        let turn = {
            let mut turns = lock(&self.turns);
            turns.retain(|_, turn| Arc::strong_count(turn) > 1);
            turns.entry(artifact.into()).or_default().clone()
        };
        turn.lock_owned().await
    }
}

/// Of which time a look also wants the number or the log.
#[derive(Clone, Copy, Default)]
pub(super) struct Over {
    pub number: Option<(i64, i64)>,
    pub logs: Option<(i64, i64)>,
}

/// What it was, and nothing of it is kept with the look.
#[derive(Default)]
pub(super) struct Then {
    pub place: orchard_core::effective::Where,
    pub number: Option<Measurement>,
    pub logs: Option<Logs>,
}

/// One artifact of a look, with the parts that somebody wants to know about.
struct Parts {
    exact_account: bool,
    id: String,
    /// What its program is told where it is.
    settings: Values,
    /// The last one that was read.
    version: String,
    /// Of what was asked for, each at the version from then.
    asked: Vec<Follow>,
    /// Each at the version that is there, and whether it only reports about a request.
    present: Vec<(String, bool)>,
    /// Changes that tasks merged, if its artifact type can tell whether it contains them.
    contains: Vec<String>,
    /// The time that somebody wants to know something of.
    over: Over,
    /// What the checks that failed said goes back to an agent, and nobody read it yet.
    why_failed: bool,
}

impl Parts {
    fn at(&self, version: &str) -> packs::ToLook {
        let mut follow: Vec<Follow> = vec![];
        let present = self.present.iter().map(|(name, own)| Follow {
            name: name.clone(),
            version: version.into(),
            own: *own,
        });
        let present = present.filter(|_| !version.is_empty());
        for one in self.asked.iter().cloned().chain(present) {
            let mut there = follow.iter_mut();
            match there.find(|there| there.name == one.name && there.version == one.version) {
                Some(there) => there.own |= one.own,
                None => follow.push(one),
            }
        }
        // Nobody knows the others then, so nothing rests on them.
        follow.truncate(MOST_FOLLOWED);
        packs::ToLook {
            exact_account: self.exact_account,
            id: self.id.clone(),
            settings: self.settings.clone(),
            follow,
            contains: self.contains.clone(),
            measure: self.over.number,
            logs: self.over.logs,
            diff: None,
            why_failed: self.why_failed,
        }
    }
}

/// A place may have more changes to prove than one question allows. Only join answers
/// about the very same deployment. A change or a missing answer cannot allow deletion.
fn in_batches(
    mut all: Vec<packs::ToLook>,
    mut read: impl FnMut(&[packs::ToLook]) -> Reply<(BTreeMap<String, Seen>, Option<String>)>,
) -> Reply<(BTreeMap<String, Seen>, Option<String>)> {
    let mut more = vec![];
    for (index, one) in all.iter_mut().enumerate() {
        if one.contains.len() > MOST_CHANGES {
            more.push((index, one.contains.split_off(MOST_CHANGES)));
        }
    }
    let (mut seen, why) = read(&all)?;
    for (index, rest) in more {
        let one = &mut all[index];
        let Some(first @ Seen::Reading(_)) = seen.get_mut(&one.id) else {
            continue;
        };
        for batch in rest.chunks(MOST_CHANGES) {
            one.contains = batch.to_vec();
            let next = read(std::slice::from_ref(one))?.0.remove(&one.id);
            if let Some(denied @ Seen::Denied(..)) = next {
                *first = denied;
                break;
            }
            if let (Seen::Reading(a), Some(Seen::Reading(b))) = (&mut *first, next)
                && a.place == b.place
                && a.reading == b.reading
                && !a.reading.version.is_empty()
                && let (Some(before), Some(after)) = (&mut a.contains, b.contains)
            {
                before.extend(after);
            } else {
                *first = Seen::Unknown(
                    "The place could not confirm all the changes in one version.".into(),
                    None,
                );
                break;
            }
        }
    }
    Ok((seen, why))
}

/// What its program says about each of these, and why if it could read nothing.
fn look_at_all(
    kind: &OfPacks,
    ask: Ask<'_>,
    all: &[packs::ToLook],
    store: &store::Store,
    ids: &BTreeMap<String, (String, i64)>,
) -> Reply<(BTreeMap<String, Seen>, Option<String>)> {
    // Even the first single answer after a failed batch can be overtaken by a lift
    // while the next program runs. Keep its hold before asking anything else.
    let look = |some: &[packs::ToLook]| -> Reply<_> {
        let mut recorded = Ok(());
        let answer = kind.look_and_note(ask, some, |theirs, reading| {
            if let Some((id, look)) = ids.get(theirs) {
                let observation = store::Observation::Reading(*look, reading, kind.merge.as_ref());
                let result =
                    Handle::current().block_on(store.observe_merge(SPACE, id, observation));
                if let Err(why) = result {
                    recorded = Err(why);
                }
            }
        });
        recorded?;
        Ok(answer)
    };
    let together = look(all)?;
    let Err(problem) = together else {
        return Ok((together.unwrap_or_default(), None));
    };
    let why = problem.why.to_string();
    let failed = |why: &str| Seen::Unknown(why.into(), None);
    if let [one] = all {
        return Ok(([(one.id.clone(), failed(&why))].into(), Some(why)));
    }
    // One of them can be the reason, and the others are fine.
    let mut each = BTreeMap::new();
    let mut last = None;
    for one in all {
        let alone = if ask.stop.load(Ordering::Relaxed) {
            Err(why.clone())
        } else {
            let alone = look(std::slice::from_ref(one))?;
            alone.map_err(|problem| problem.why.to_string())
        };
        match alone {
            Ok(seen) => each.extend(seen),
            Err(why) => {
                each.insert(one.id.clone(), failed(&why));
                last = Some(why);
            }
        }
    }
    let all_failed = each.values().all(|seen| matches!(seen, Seen::Unknown(..)));
    Ok((each, last.filter(|_| all_failed)))
}

/// What an artifact type's program finds in its environment, and nothing else. With the two folders its `gh` has
/// the same sign-in as the one that Orchard pushes with.
fn environment(path: &str, token: Option<&str>) -> Vec<(String, String)> {
    let own = |name: &str| env::var(name).ok().map(|value| (name.to_owned(), value));
    let mut all = vec![("PATH".to_owned(), path.to_owned())];
    let names = ["HOME", "TMPDIR", "LANG", "XDG_CONFIG_HOME", "GH_CONFIG_DIR"];
    all.extend(names.into_iter().filter_map(own));
    all.extend(token.map(|token| ("ORCHARD_TOKEN".into(), token.into())));
    all
}

/// Whether an artifact type has its token from `gh`. Of another program nobody knows whose token it prints.
pub(super) fn is_of_gh(command: &[String]) -> bool {
    let program = command.first().map(Path::new);
    program.and_then(Path::file_name) == Some("gh".as_ref())
}

/// Whether this command prints the token for this host. Its program takes it for that of the host that
/// the command names, and would send it there.
fn is_for(command: &[String], host: &str) -> bool {
    let mut words = command.iter().map(|word| &**word);
    let names = words.position(|word| word.starts_with("--hostname") || word == "-h");
    let named = names.and_then(|at| match command[at].split_once('=') {
        Some((_, host)) => Some(host),
        None => command.get(at + 1).map(|host| &**host),
    });
    is_of_gh(command) && named.unwrap_or("github.com") == host
}

pub(super) fn merge_words(artifact: &ArtifactView, says: &str) -> String {
    let at = artifact.link.as_deref().unwrap_or(&artifact.theirs);
    let name = at
        .strip_prefix("https://github.com/")
        .unwrap_or(at)
        .replace("/pull/", "#");
    format!("{name} — {says}")
}

#[derive(Default)]
struct ReviewThreads {
    threads: Option<Vec<ReviewConversation>>,
    count: Option<usize>,
    unread: Option<bool>,
}

impl Orchard {
    /// Runs one question of an artifact type, with a token of its own if it wants one. Without a token it runs all
    /// the same, because the artifact type knows best what works without it, such as another server. Nothing of
    /// it runs without a yes that counts now, and nobody asks for a token for it.
    pub(super) async fn ask_kind<T: Send + 'static>(
        &self,
        known: &Arc<Known>,
        ask: impl FnOnce(&OfPacks, Ask<'_>) -> T + Send + 'static,
    ) -> Result<T, String> {
        self.ask_kind_with(known, None, ask).await
    }

    /// The same with the one token that Orchard holds for a place. Nothing else is asked for another one
    /// then, and `gh` answers its program with this one too.
    pub(super) async fn ask_kind_with<T: Send + 'static>(
        &self,
        known: &Arc<Known>,
        held: Option<(&str, &Held)>,
        ask: impl FnOnce(&OfPacks, Ask<'_>) -> T + Send + 'static,
    ) -> Result<T, String> {
        fault::point("kind asked");
        let agreed = self.still_agreed(known).await;
        agreed.map_err(|why| format!("It could not start: {why}."))?;
        let kind = known.kind.clone();
        let token = match (&kind.token, held) {
            (None, _) => None,
            (Some(command), Some((host, held))) => {
                is_for(command, host).then(|| Token::new(&held.token))
            }
            (Some(command), None) => match self.tokens.fresh(command).await {
                Ok(token) => Some(token),
                Err(why) => {
                    eprintln!("The artifact type {} got no token. {why}", kind.name);
                    None
                }
            },
        };
        let mut env = environment(&self.options.path, token.as_ref().map(|one| one.text()));
        env.extend(held.map(|(_, held)| (held.name.to_owned(), held.token.clone())));
        let stop = self.artifacts.stop.clone();
        let (orchard, known, host) = (self.clone(), known.clone(), Handle::current());
        let asked = blocking(move || {
            let may_start = || host.block_on(orchard.still_agreed(&known));
            let hide = |text: &str| orchard.tokens.hide(text);
            let ask_it = Ask {
                env: &env,
                stop: &stop,
                may_start: &may_start,
                hide: &hide,
            };
            ask(&kind, ask_it)
        });
        asked.await.map_err(|refusal| refusal.message)
    }

    /// Looks at these at once and keeps what came of it. All are of this artifact type, and at most as many as
    /// one question can be about. The numbers of the looks are for those that it looked at, because a
    /// source can have asked for a pause while this one stood in line.
    async fn look_at(
        &self,
        known: &Arc<Known>,
        mut all: Vec<ToLook>,
        why: LookAs,
    ) -> Reply<Vec<i64>> {
        // In one order, so that two looks never wait for each other.
        all.sort_by(|a, b| a.id.cmp(&b.id));
        let mut turns = Vec::new();
        for one in &all {
            turns.push(self.artifacts.turn(&one.id).await);
        }
        if why == LookAs::Due {
            let mut still = Vec::new();
            for one in all {
                let now = self.store.artifact(SPACE, &one.id).await?;
                if now.is_some_and(|now| now.artifact.asked_at == one.asked_at) {
                    still.push(one);
                }
            }
            all = still;
        }
        Ok(self
            .look_in_turn(known, all, Over::default(), None)
            .await?
            .0)
    }

    /// The same for whoever has the turn of each. With a time, it also says how the number or the log of the
    /// last one was in it.
    async fn look_in_turn(
        &self,
        known: &Arc<Known>,
        all: Vec<ToLook>,
        over: Over,
        flag: Option<&str>,
    ) -> Reply<(Vec<i64>, Then)> {
        let over = Over {
            number: over.number.filter(|_| known.kind.measures),
            logs: over.logs.filter(|_| known.kind.logs),
        };
        let mut begun = Vec::new();
        for one in all {
            if let Some(look) = self.store.begin_look(SPACE, &one.id, now()).await? {
                begun.push((one, look));
            }
        }
        if begun.is_empty() {
            return Ok((vec![], Then::default()));
        }
        let looks: Vec<_> = begun.iter().map(|(_, look)| *look).collect();
        // Each with what its program needs to know where it is.
        let (mut views, mut parts) = (Vec::new(), Vec::new());
        for (one, _) in &begun {
            let there = self.store.artifact(SPACE, &one.id).await?;
            let whole = there.ok_or_else(|| nothing_here("artifact"))?;
            let there = whole.artifact;
            let exact_account = whole.review_entries.is_some() || there.access_denied;
            let mut of = self.parts_of(known, &there, flag, exact_account).await?;
            of.over = over;
            parts.push(of);
            views.push(there);
        }
        let first = parts.iter().map(|one| one.at(&one.version)).collect();
        let (mut seen, mut why) = self.see(known, &views, &looks, first).await?;
        // Where it is and which version is there is known only now. Other values count at another
        // place, and a part belongs to one version.
        let (mut anew, mut again) = (BTreeSet::new(), Vec::new());
        for (there, before) in views.iter().zip(&parts) {
            let Some(Seen::Reading(look)) = seen.get(&there.theirs) else {
                continue;
            };
            let mut now = there.clone();
            now.place = there.place.after(look.place.as_deref());
            let mut now = self
                .parts_of(known, &now, flag, before.exact_account)
                .await?;
            now.over = over;
            let version = &look.reading.version;
            if now.settings != before.settings {
                anew.insert(there.theirs.clone());
            } else if now.at(version).follow == before.at(&before.version).follow {
                continue;
            }
            again.push(now.at(version));
        }
        if !again.is_empty() {
            fault::point("looks again for parts");
            let (again, why_again) = self.see(known, &views, &looks, again).await?;
            for (id, again) in again {
                let first = seen.remove(&id);
                let counts = of_two(first, again, anew.contains(&id));
                seen.insert(id, counts);
            }
            why = why.or(why_again.filter(|_| !anew.is_empty()));
        }
        match &why {
            Some(why) => lock(&self.artifacts.why).insert(known.kind.name.clone(), why.clone()),
            None => lock(&self.artifacts.why).remove(&known.kind.name),
        };
        // Whoever stops Orchard says nothing about what is outside, and what is known is an old look.
        if self.is_closing() {
            let why = "Orchard is stopping, so nobody looked.";
            return Err(Refusal::new(Problem::Blocked, why));
        }
        let (mut different, mut then) = (Vec::new(), Then::default());
        for ((one, look), there) in begun.into_iter().zip(views) {
            let missing = || {
                let why = why.clone();
                Seen::Unknown(why.unwrap_or_else(|| "Nobody looked at it.".into()), None)
            };
            let mut said = seen.remove(&one.theirs).unwrap_or_else(missing);
            let from_look = match &mut said {
                Seen::Reading(look) => Then {
                    place: there.place.after(look.place.as_deref()),
                    number: look.measured,
                    logs: look.logs.take(),
                },
                _ => Then::default(),
            };
            let said = match &said {
                Seen::Reading(look) => store::Seen::Reading(look),
                Seen::Denied(why, until) => {
                    store::Seen::Denied(why, until.as_deref().and_then(moment_of))
                }
                Seen::Unknown(why, until) => {
                    let until = until.as_deref().and_then(moment_of);
                    store::Seen::Unknown(why, until)
                }
                Seen::Gone(why) => store::Seen::Gone(why),
            };
            let of_kind = known.of_kind(&there);
            let kept = (self.store).keep_look(SPACE, &one.id, look, &of_kind, said, now());
            let kept = kept.await?;
            // An older answer says nothing about the time that somebody asked for either.
            if kept != Kept::Older {
                then = from_look;
                if of_kind.share.is_some()
                    || matches!(said,store::Seen::Reading(read) if read.contains.is_some())
                {
                    self.maybe_free.notify_one();
                }
            }
            // The first reading of one is no change of it.
            if matches!(kept, Kept::Kept { reading, .. } if there.reading > 0 && reading != there.reading)
            {
                different.push(one.id);
            }
        }
        self.changed();
        if !different.is_empty() {
            self.follow_soon(different);
        }
        Ok((looks, then))
    }

    /// What a look has to say and to ask besides the artifact itself.
    async fn parts_of(
        &self,
        known: &Known,
        there: &ArtifactView,
        flag: Option<&str>,
        exact_account: bool,
    ) -> Reply<Parts> {
        let mut all = Parts {
            exact_account,
            id: there.theirs.clone(),
            settings: known.settings_in(known.place(there)),
            version: there.version.clone(),
            asked: vec![],
            present: vec![],
            contains: vec![],
            over: Over::default(),
            why_failed: known.kind.checks.is_some()
                && self.store.asks_why(SPACE, &there.id).await?,
        };
        if known.kind.contains {
            if flag.is_none() {
                for change in self.store.changes_for(SPACE, &there.id).await? {
                    if !all.contains.contains(&change.version) {
                        all.contains.push(change.version);
                    }
                    if all.contains.len() == MOST_CHANGES {
                        break;
                    }
                }
            }
            for commit in self.store.changes_at_end(SPACE, &there.id, flag).await? {
                if !all.contains.contains(&commit) {
                    all.contains.push(commit);
                }
            }
        }
        if known.kind.parts.is_none() {
            return Ok(all);
        }
        for asked in self.store.to_follow(SPACE, &there.id).await? {
            let store::ComesLater { later, holds } = &asked.outcome;
            all.asked.extend(later.parts().map(|name| Follow {
                name: name.clone(),
                version: asked.version.clone(),
                own: *holds && later.is_own(name),
            }));
        }
        let of_kind = known.of_kind(there);
        for store::ComesLater { later, holds } in
            (of_kind.acts.values()).filter_map(|act| act.later.as_ref())
        {
            let parts = later.parts();
            all.present
                .extend(parts.map(|name| (name.clone(), *holds && later.is_own(name))));
        }
        let rules = self.store.rules_here(SPACE, &there.id, &of_kind, now());
        for here in rules.await? {
            let conditions = here.rule.choice.conditions.into_iter();
            all.present
                .extend(conditions.filter_map(|condition| match condition.of {
                    Of::Part(name) => Some((name, false)),
                    Of::Field(_) => None,
                }));
        }
        Ok(all)
    }

    /// Asks the program about these, and answers with why it could read none.
    async fn see(
        &self,
        known: &Arc<Known>,
        views: &[ArtifactView],
        looks: &[i64],
        all: Vec<packs::ToLook>,
    ) -> Reply<(BTreeMap<String, Seen>, Option<String>)> {
        let ids = views
            .iter()
            .zip(looks)
            .map(|(v, look)| (v.theirs.clone(), (v.id.clone(), *look)))
            .collect();
        let orchard = self.clone();
        let asked = self.ask_kind(known, move |kind, ask| {
            in_batches(all, |batch| {
                look_at_all(kind, ask, batch, &orchard.store, &ids)
            })
        });
        match asked.await {
            Ok(asked) => asked,
            Err(why) => Ok((BTreeMap::new(), Some(why))),
        }
    }

    /// Looks at one now, and answers once that is kept.
    pub(super) async fn look_now(&self, all: &AllKinds, id: &str) -> Reply<()> {
        let turn = self.artifacts.turn(id).await;
        self.look_with(&turn, all, id).await?;
        Ok(())
    }

    /// The same for whoever goes on with the turn of this one, and which look it was.
    pub(super) async fn look_with(
        &self,
        turn: &OwnedMutexGuard<()>,
        all: &AllKinds,
        id: &str,
    ) -> Reply<i64> {
        Ok(self.look_over(turn, all, id, Over::default()).await?.0)
    }

    /// The same, and how its number or its log was in this time.
    pub(super) async fn look_over(
        &self,
        turn: &OwnedMutexGuard<()>,
        all: &AllKinds,
        id: &str,
        over: Over,
    ) -> Reply<(i64, Then)> {
        self.look_one(turn, all, id, over, None).await
    }

    pub(super) async fn look_one(
        &self,
        _turn: &OwnedMutexGuard<()>,
        all: &AllKinds,
        id: &str,
        over: Over,
        flag: Option<&str>,
    ) -> Reply<(i64, Then)> {
        let there = self.store.artifact(SPACE, id).await?;
        let there = there.ok_or_else(|| nothing_here("artifact"))?.artifact;
        let known = all.usable(&there.kind)?;
        let one = ToLook {
            id: there.id,
            kind: there.kind,
            theirs: there.theirs,
            version: there.version,
            needs_look: false,
            failed_since: None,
            asked_at: there.asked_at,
            not_before: there.not_before,
        };
        let (looks, then) = self.look_in_turn(known, vec![one], over, flag).await?;
        if let Some(look) = looks.first() {
            return Ok((*look, then));
        }
        let there = self.store.artifact(SPACE, id).await?;
        let there = there.ok_or_else(|| nothing_here("artifact"))?.artifact;
        let why = format!(
            "Its source asked to be left alone until {}. Its program said: “{}”",
            moment(there.not_before.unwrap_or_else(now)),
            there.why.unwrap_or_default()
        );
        Err(Refusal::new(Problem::Blocked, why))
    }

    /// Looks at everything that is due, and ends the waits that are over.
    pub(super) async fn look_outside(&self) -> Reply<()> {
        let linked = self.store.to_look(SPACE, now()).await?;
        let waits = self.store.news_waits(SPACE, None).await?;
        if linked.is_empty() && waits.iter().all(|wait| wait.ended.is_some()) {
            return Ok(());
        }
        let all = self.all_kinds().await?;
        let usable = all.worth_waiting_for();
        if !(self.store.end_waits(SPACE, &usable, &now).await?).is_empty() {
            self.changed();
            self.maybe_free.notify_one();
        }
        let now = now();
        // What was asked for wants a look at its deadline, and right before it is asked for again.
        let next = self.store.next_of_requests(SPACE).await?;
        let next: BTreeMap<_, _> = next.into_iter().filter(|(_, at)| *at <= now).collect();
        let mut due: BTreeMap<String, Vec<ToLook>> = BTreeMap::new();
        for one in linked {
            let known = all.named(&one.kind).filter(|known| known.may_run());
            let is_due = known.is_some_and(|known| {
                let every = i64::try_from(known.kind.every.as_millis()).unwrap_or(i64::MAX);
                one.due(every, now, next.get(&one.id).copied())
            });
            if is_due {
                due.entry(one.kind.clone()).or_default().push(one);
            }
        }
        // Side by side, so that one slow source holds up no other.
        for known in all.known {
            let name = known.kind.name.clone();
            let Some(due) = due.remove(&name) else {
                continue;
            };
            if !lock(&self.artifacts.busy).insert(name.clone()) {
                continue;
            }
            self.spawn(|orchard| async move {
                fault::point("looks are due");
                orchard.look_and_act(&known, &due, LookAs::Due).await;
                lock(&orchard.artifacts.busy).remove(&name);
            });
        }
        Ok(())
    }

    /// Looks at these of one artifact type, and does what the owner's rules want by themselves then.
    pub(super) async fn look_and_act(&self, known: &Arc<Known>, due: &[ToLook], why: LookAs) {
        for some in due.chunks(MOST_ASKED) {
            if self.is_closing() {
                return;
            }
            if let Err(refusal) = self.look_at(known, some.to_vec(), why).await {
                let name = &known.kind.name;
                eprintln!("A look at {name} was not kept: {}", refusal.message);
            }
            let ids: Vec<_> = some.iter().map(|one| one.id.clone()).collect();
            self.act_by_rules(&ids).await;
        }
    }

    /// Asks every artifact type that may know this text. The others are said with their reason.
    pub(super) async fn find(&self, all: &AllKinds, text: &str) -> Reply<Found> {
        let text = text.trim();
        if text.is_empty() || text.len() > LONGEST_NAME || text.contains('\n') {
            let why = "Paste one address or path, with at most 1000 characters.";
            return Err(Refusal::new(Problem::Invalid, why));
        }
        let mut found = Found {
            found: vec![],
            problems: vec![],
            hints: vec![],
        };
        for known in all.known.iter().filter(|known| known.kind.may_know(text)) {
            if let Some(why) = known.why_not() {
                found.problems.push(why);
                continue;
            }
            let asked = text.to_owned();
            let said = self.ask_kind(known, move |kind, ask| kind.find(ask, &asked));
            let failed = |why: &str| format!("{} could not find it. {why}", known.kind.title);
            match said.await {
                Ok(Ok(Find::Found(named))) => {
                    let there = self.store.artifacts(SPACE).await?.into_iter();
                    let mut there =
                        there.filter(|one| one.kind == known.kind.name && one.theirs == named.id);
                    let artifact_id = there.next().map(|one| one.id);
                    drop(there);
                    found.found.push(FoundArtifact {
                        kind_id: known.kind.name.clone(),
                        theirs: named.id,
                        title: named.title,
                        link: named.link,
                        place: named.place,
                        artifact_id,
                    });
                }
                Ok(Ok(Find::NotMine(why))) => {
                    let title = &known.kind.title;
                    found.hints.push(format!("{title}: {why}"));
                }
                Ok(Ok(Find::Failed(why))) => found.problems.push(failed(&why)),
                Ok(Err(problem)) => found.problems.push(failed(&problem.why.to_string())),
                Err(why) => found.problems.push(failed(&why)),
            }
        }
        if !found.found.is_empty() {
            found.hints.clear();
        }
        Ok(found)
    }

    pub(super) async fn link(&self, owner: &str, new: LinkArtifact) -> Reply<Artifact> {
        fault::point("link asked");
        // Everything that decides what acts is read while nothing else of the owner can be saved.
        let turn = self.owner_turn.lock().await;
        let all = self.all_kinds().await?;
        let known = all.usable(&new.kind_id)?;
        let wants = wants(known, &new.wants)?;
        fits_role(&new.role)?;
        if new.theirs.trim().is_empty() || new.theirs.len() > LONGEST_ID {
            return Err(nothing_here("artifact"));
        }
        let place = new.place.as_deref();
        let is_one = |place: &str| {
            let count = place.chars().count();
            let fits = !place.trim().is_empty() && count <= LONGEST_PLACE;
            known.kind.place.is_some() && fits && !place.contains(char::is_control)
        };
        if !place.is_none_or(is_one) {
            return Err(nothing_here("place"));
        }
        let tap = tap(owner, &new.request_id);
        let mut named = None;
        if !self.store.was_made(tap).await? {
            let (then, at) = self
                .rules_once_linked(known, (&new.theirs, place), &new.task_id)
                .await?;
            read_link(
                &then,
                new.by_itself.as_deref(),
                new.lead.as_deref(),
                new.worker.as_deref(),
                new.ends_yes,
            )?;
            named = at;
        }
        let link = NewLink {
            kind: &new.kind_id,
            theirs: &new.theirs,
            place: named.as_deref(),
            // Its first reading says what it is called.
            title: &new.theirs,
            link: None,
            task: &new.task_id,
            about: About {
                role: new.role.trim(),
                wants: &wants,
                phase: new.phase_id.as_deref(),
            },
        };
        fault::point("link compared");
        let linked = self.store.link_artifact(tap, link, now()).await?;
        drop(turn);
        let artifact = match did(linked)? {
            Did::Now(ids) => ids.artifact,
            Did::Before(link) => self.artifact_of(&link).await?,
        };
        self.changed();
        fault::point("linked");
        self.read_first(&all, &artifact).await?;
        self.rules_soon(&artifact);
        self.show_artifact(&all, &artifact).await
    }

    /// Reads one that nobody read yet. If that fails, the artifact itself says why.
    pub(super) async fn read_first(&self, all: &AllKinds, artifact: &str) -> Reply<()> {
        // Only with its turn, because the look that comes by itself can be first.
        let turn = self.artifacts.turn(artifact).await;
        let there = self.store.artifact(SPACE, artifact).await?;
        if there.is_some_and(|there| there.artifact.read_at.is_none()) {
            self.look_with(&turn, all, artifact).await?;
        }
        Ok(())
    }

    async fn artifact_of(&self, link: &str) -> Reply<String> {
        let all = self.store.artifacts(SPACE).await?;
        let mut all = all.into_iter();
        let found = all.find(|one| one.links.iter().any(|there| there.id == link));
        Ok(found.ok_or_else(|| nothing_here("link"))?.id)
    }

    pub(super) async fn set_link(
        &self,
        owner: &str,
        link: &str,
        new: ChangeLink,
    ) -> Reply<Artifact> {
        fault::point("link asked");
        let turn = self.owner_turn.lock().await;
        let artifact = self.artifact_of(link).await?;
        let all = self.all_kinds().await?;
        let there = self.store.artifact(SPACE, &artifact).await?;
        let there = there.ok_or_else(|| nothing_here("artifact"))?.artifact;
        let known = (all.named(&there.kind)).ok_or_else(|| nothing_here("artifact type"))?;
        let wants = wants(known, &new.wants)?;
        fits_role(&new.role)?;
        let about = About {
            role: new.role.trim(),
            wants: &wants,
            phase: new.phase_id.as_deref(),
        };
        let tap = tap(owner, &new.request_id);
        let here = there.links.iter().find(|one| one.id == link);
        if let Some(here) = here.filter(|one| !one.confirmed)
            && !self.store.was_made(tap).await?
        {
            let then = self
                .link_rules(known, Some(&there), &here.task, known.places(&there.place))
                .await?;
            read_link(
                &then,
                new.by_itself.as_deref(),
                new.lead.as_deref(),
                new.worker.as_deref(),
                new.ends_yes,
            )?;
        }
        did((self.store.change_link(tap, link, new.number, about)).await?)?;
        drop(turn);
        self.changed();
        self.rules_soon(&artifact);
        self.show_artifact(&all, &artifact).await
    }

    pub(super) async fn allow_at_link(
        &self,
        owner: &str,
        link: &str,
        set: SetTaskAccess,
    ) -> Reply<Artifact> {
        let turn = self.owner_turn.lock().await;
        let id = self.artifact_of(link).await?;
        let all = self.all_kinds().await?;
        let there = self
            .store
            .artifact(SPACE, &id)
            .await?
            .ok_or_else(|| nothing_here("artifact"))?
            .artifact;
        let known = all
            .named(&there.kind)
            .filter(|known| known.may_run())
            .ok_or_else(|| nothing_here("artifact type"))?;
        let wanted = store::AccessChange {
            link: link.into(),
            number: set.number,
            shown: set.shown,
            action: set.action,
            allow: set.allow,
        };
        let change = self
            .store
            .set_access(
                tap(owner, &set.request_id),
                &wanted,
                &known.of_kind(&there),
                now(),
            )
            .await?;
        let changed = did(change)?;
        drop(turn);
        if matches!(changed, Did::Now(_)) {
            self.changed();
            self.rules_soon(&id);
        }
        self.show_artifact(&all, &id).await
    }

    pub(super) async fn end_link(&self, owner: &str, link: &str, un: Unlink) -> Reply<Artifact> {
        let turn = self.owner_turn.lock().await;
        let tap = tap(owner, &un.request_id);
        if !self.store.was_made(tap).await? {
            let artifact = self.artifact_of(link).await?;
            let there = self
                .store
                .artifact(SPACE, &artifact)
                .await?
                .ok_or_else(|| nothing_here("artifact"))?;
            let here = there
                .artifact
                .links
                .iter()
                .find(|one| one.id == link)
                .ok_or_else(|| nothing_here("link"))?;
            let ends = self
                .store
                .link_ends_yes(SPACE, &artifact, &here.task, false)
                .await?;
            read_warning(un.ends_yes, ends)?;
        }
        let artifact = match did(self.store.unlink(tap, link, un.number, now()).await?)? {
            Did::Now(ids) => ids.artifact,
            Did::Before(link) => self.store.artifact_of_link(SPACE, &link).await?,
        };
        drop(turn);
        self.changed();
        self.rules_soon(&artifact);
        self.show_artifact(&self.all_kinds().await?, &artifact)
            .await
    }

    pub(super) async fn handle(
        &self,
        owner: &str,
        link: &str,
        handle: HandleNews,
    ) -> Reply<Artifact> {
        let artifact = self.artifact_of(link).await?;
        let tap = tap(owner, &handle.request_id);
        did((self.store.handle_news(tap, link, &handle.news, handle.send)).await?)?;
        self.changed();
        self.show_artifact(&self.all_kinds().await?, &artifact)
            .await
    }

    pub(super) async fn show_artifacts(&self) -> Reply<Vec<ArtifactSummary>> {
        let all = self.all_kinds().await?;
        let there = self.store.artifacts(SPACE).await?;
        Ok(there.iter().map(|one| summary(&all, one)).collect())
    }

    pub(super) async fn show_artifact(&self, all: &AllKinds, id: &str) -> Reply<Artifact> {
        let whole = self.store.artifact(SPACE, id).await?;
        let whole = whole.ok_or_else(|| nothing_here("artifact"))?;
        let known = all.named(&whole.artifact.kind);
        let version = &whole.artifact.version;
        let there = &whole.artifact;
        let mut summary = summary(all, there);
        let mut by_itself = None;
        if !there.access_denied
            && let (Some(known), Some(place)) = (known, there.place.waits_at())
        {
            let then = self.acts_once_there(known, there, place).await?;
            by_itself = Some(then).filter(|then| !then.is_empty());
        }
        // The owner's yes to such a link is what lets their rules act.
        if let Some(known) = known {
            for link in summary.links.iter_mut().filter(|link| !link.confirmed) {
                let then = self
                    .link_rules(
                        known,
                        Some(there),
                        &link.task_id,
                        known.places(&there.place),
                    )
                    .await?;
                link.confirm_ends_yes = then.ends_yes;
                link.by_itself = Some(then.by_itself).filter(|all| !all.is_empty());
                link.lead = Some(then.lead).filter(|all| !all.is_empty());
                link.worker = Some(then.worker).filter(|all| !all.is_empty());
            }
        }
        if there.draft.given {
            for link in &mut summary.links {
                link.unlink_ends_yes = self
                    .store
                    .link_ends_yes(SPACE, id, &link.task_id, false)
                    .await?
                    .then_some(true);
            }
        }
        if let Some(known) = known.filter(|known| known.may_run()) {
            let kind = known.of_kind(there);
            for link in &mut summary.links {
                let access = self
                    .store
                    .link_access(SPACE, id, &link.task_id, &kind)
                    .await?;
                link.access = access.map(|one| TaskAccess {
                    shown: one.shown,
                    comment: one.comment,
                    change: one.change,
                });
            }
        }
        let (rules, auto_merge) = self.rules_at(known, there).await?;
        let (hold, stops, place) = self.merge_hold(all, there, auto_merge).await?;
        Ok(Artifact {
            details: summary.review_files.as_ref().and(there.details.clone()),
            review_entries: summary.review_files.as_ref().and(whole.review_entries),
            summary,
            entries: (whole.entries.iter())
                .map(|one| entry(known, version, one))
                .collect(),
            more: whole.artifact.more,
            news: (whole.news.iter())
                .map(|one| news(known, there, one))
                .collect(),
            can: known.map_or_else(Vec::new, |known| {
                let of_kind = known.of_kind(there);
                let mut all = known.actions_at(there);
                for one in &mut all {
                    if stops.is_some() && known.merges((&known.kind.name, &of_kind), one) {
                        one.rests = one.rests.take().or_else(|| stops.clone());
                    }
                }
                actions(known, all)
            }),
            merge_offer: self
                .merge_offer(known, there, stops.as_deref(), place)
                .await?,
            hold,
            actions: actions_here(known, there, &whole.actions),
            after_draft: match known {
                Some(known) => self.after_draft(known, there, &rules).await?,
                None => None,
            },
            rules,
            kind_fields: known.map_or_else(Vec::new, |known| shown_fields(known.fields_at(there))),
            place_before: there.place.before.clone().filter(|_| !there.access_denied),
            contains: self.contained(known, there).await?,
            by_itself,
            data: whole.artifact.data.clone(),
            data_links: data_links(&whole.artifact.data),
            panel: known
                .filter(|_| !there.access_denied)
                .and_then(|known| self.panel_at(known)),
            began_again_at: whole.artifact.began_again.map(moment),
            rules_rest: self.rules_rest(store::RestsAt::Artifact(id)).await?,
            kept: (self.store.kept_at_artifact(SPACE, id).await?.iter())
                .map(super::needs_person::kept)
                .collect(),
        })
    }

    /// What the owner's yes to it lets happen, if that yes is still to come. After a draft only if a rule
    /// waits for it, so nobody is asked about one that nothing can happen to.
    async fn after_draft(
        &self,
        known: &Arc<Known>,
        there: &ArtifactView,
        rules: &[RuleHere],
    ) -> Reply<Option<AfterDraft>> {
        if !known.can_name_actions(there) {
            return Ok(None);
        }
        let still = match known.drafted(there) {
            Drafted::Still => true,
            Drafted::Unapproved => false,
            Drafted::No | Drafted::Unknown | Drafted::Untold => return Ok(None),
        };
        let waits = |rule: &RuleHere| {
            let action = known.action_at(there, &rule.action);
            action.is_some_and(|action| known.impossible(there, &action).is_none())
        };
        if !still && !rules.iter().any(waits) {
            return Ok(None);
        }
        let by_itself = self.acts_after_draft(known, there, Some(rules)).await?;
        if !still && by_itself.is_empty() {
            return Ok(None);
        }
        Ok(Some(AfterDraft {
            still,
            again: there.draft.again,
            before_update: (!still && self.store.draft_before_update(SPACE, &there.id).await?)
                .then_some(true),
            by_itself,
        }))
    }

    /// Whether it contains what the tasks merged that it is linked to.
    pub(super) async fn contained(
        &self,
        known: Option<&Arc<Known>>,
        there: &ArtifactView,
    ) -> Reply<Vec<ChangeThere>> {
        if !known.is_some_and(|known| known.kind.contains) {
            return Ok(vec![]);
        }
        let changes = self.store.changes_for(SPACE, &there.id).await?;
        let answers = there.contains.as_deref().unwrap_or_default();
        let all = changes.into_iter().map(|change| {
            let mut answers = answers.iter();
            let answer = answers.find(|one| one.version == change.version);
            let not_asked = || {
                let why = "Orchard has not asked about it yet.";
                Contained::cannot_tell(&change.version, why)
            };
            let answer = answer.cloned().unwrap_or_else(not_asked);
            ChangeThere {
                task_id: change.task,
                version: answer.version,
                is: match answer.is {
                    Contains::Yes => ContainsIt::Yes,
                    Contains::No => ContainsIt::No,
                    Contains::CannotTell => ContainsIt::CannotTell,
                },
                says: answer.says,
                link: answer.link,
            }
        });
        Ok(all.collect())
    }

    async fn merge_on(
        &self,
        id: &str,
        all: &AllKinds,
        artifact: &ArtifactView,
        accepting: Option<&str>,
    ) -> Reply<Option<(String, AcceptanceEffect)>> {
        if let Some(known) = all.named(&artifact.kind)
            && known.kind.icon.as_deref() == Some("pull_request")
            && super::show::is_open_for(id, artifact)
            && let Some(merge) = self.merging(known, artifact, accepting).await?
        {
            let effect = AcceptanceEffect {
                fact: AcceptanceFact {
                    // Progress is independent of the tap. A rule freed by this acceptance
                    // belongs to the facts the owner must have seen.
                    kind: AcceptanceKind::Merge,
                    target: format!("{}@{}", artifact.id, artifact.version),
                    later: merge.later,
                    then: merge
                        .rule
                        .iter()
                        .filter(|_| merge.on_acceptance)
                        .map(|rule| rule.fact.clone())
                        .collect(),
                },
                rules: merge.rule.and_then(|one| one.rule).map(|rule| vec![rule]),
                says: merge_words(artifact, &merge.says),
            };
            return Ok(Some((merge.says, effect)));
        }
        Ok(None)
    }

    pub(super) async fn linked_merges(
        &self,
        view: &store::OneChange,
        result: &str,
    ) -> Reply<Vec<AcceptanceEffect>> {
        let id = &view.summary.id;
        let mut linked = self
            .store
            .news_on_page_except(SPACE, id, false, super::show::QUIET)
            .await?;
        if linked.is_empty() {
            return Ok(vec![]);
        }
        if view.line.name.is_some() || view.of > 1 {
            let ids: Vec<_> = linked
                .iter()
                .map(|one| one.link.artifact.as_str())
                .collect();
            let lines = self.store.linked_changes(SPACE, &ids).await?;
            linked.retain(|one| {
                lines
                    .get(&one.link.artifact)
                    .is_some_and(|set| set.contains(&view.line.id))
            });
        }
        let all = self.all_kinds().await?;
        let there = self.store.artifacts(SPACE).await?;
        let mut merges = vec![];
        for one in linked {
            if let Some(artifact) = there.iter().find(|a| a.id == one.link.artifact)
                && let Some((_, effect)) = self.merge_on(id, &all, artifact, Some(result)).await?
            {
                merges.push(effect);
            }
        }
        merges.sort_by(|a, b| a.fact.target.cmp(&b.fact.target));
        Ok(merges)
    }

    async fn review_conversations(
        &self,
        task: &str,
        open: bool,
        held: &[ArtifactNewsView],
        artifact: &ArtifactView,
        known: Option<&Arc<Known>>,
    ) -> Reply<ReviewThreads> {
        #[derive(serde::Deserialize)]
        struct Panel {
            conversations: Vec<Thread>,
            #[serde(default)]
            cut: Vec<String>,
            sums: Option<Sums>,
        }
        #[derive(serde::Deserialize)]
        struct Sums {
            conversations: Counts,
        }
        #[derive(serde::Deserialize)]
        struct Counts {
            open: u32,
            resolved: u32,
        }
        #[derive(serde::Deserialize)]
        struct Thread {
            id: String,
            resolved: bool,
            outdated: bool,
            partial: bool,
            comments: Vec<String>,
            file: Option<String>,
            line: Option<u32>,
        }

        // Entries left in the store can include hidden comments. Only IDs in this reading count.
        let mut shown = ReviewThreads {
            unread: Some(true),
            ..Default::default()
        };
        if artifact
            .details
            .as_deref()
            .and_then(|d| serde_json::from_str::<serde_json::Value>(d).ok())
            .is_some_and(|d| d["parts"]["discussion"]["status"] == "denied")
        {
            return Ok(shown);
        }
        let Ok(panel) = serde_json::from_str::<Panel>(&artifact.data) else {
            return Ok(shown);
        };
        let cut = panel.cut.iter().any(|part| part == "conversations");
        let length = panel.conversations.len();
        let total = panel.sums.and_then(|sums| {
            let counts = sums.conversations;
            counts.open.checked_add(counts.resolved).map(|n| n as usize)
        });
        // GitHub can hide the entire field. Its reader's empty list then proves nothing.
        let hidden = artifact.kind == "orchard/pull-request"
            && !artifact.fields.contains_key("open_conversations");
        if !hidden {
            shown.count = total
                .filter(|n| *n >= length && (!cut || *n > length))
                .or_else(|| (!cut && total.is_none()).then_some(length));
        }
        if artifact.gone || artifact.why.is_some() {
            return Ok(shown);
        }
        let Some(whole) = self.store.artifact(SPACE, &artifact.id).await? else {
            return Ok(shown);
        };
        if whole.artifact.reading != artifact.reading
            || whole.artifact.why.is_some()
            || whole.artifact.gone
        {
            return Ok(shown);
        }
        shown.unread = shown.count.is_none().then_some(true);
        let mut entries: HashMap<_, _> = whole
            .entries
            .iter()
            .filter(|one| one.sort == "line_comment")
            .map(|one| (&*one.id, one))
            .collect();
        let mut seen = BTreeSet::new();
        let notes = self.store.review_notes(SPACE, task, &artifact.id).await?;
        let mut conversations = vec![];
        for thread in panel.conversations {
            if thread.id.is_empty() || !seen.insert(thread.id.clone()) {
                continue;
            }
            let comments: Vec<_> = thread
                .comments
                .iter()
                .filter_map(|id| entries.remove(&**id))
                .map(|one| entry(known, &artifact.version, one))
                .collect();
            let note = notes.iter().find(|one| one.thread == thread.id);
            let needs = open && !thread.resolved;
            // The receipt answers one comment. Another question on the same line can still be open.
            let last = thread.comments.last();
            let current = note.filter(|one| {
                last.is_some_and(|id| id == &one.entry || Some(id) == one.answer.as_ref())
            });
            let place = thread.file.map(|file| match thread.line {
                Some(line) => format!("{file}:{line}"),
                None => file,
            });
            conversations.push(ReviewConversation {
                place,
                assessment: current.and_then(|one| one.words.clone()),
                needs_owner: note
                    .filter(|one| needs && held.iter().any(|item| item.id == one.seq))
                    .and_then(|one| one.reason.clone()),
                answered: current.filter(|one| one.answer.is_some()).map(|_| true),
                id: thread.id,
                resolved: thread.resolved,
                outdated: thread.outdated,
                partial: thread.partial
                    || comments.is_empty()
                    || comments.len() != thread.comments.len(),
                comments,
            });
        }
        shown.threads = (!conversations.is_empty()).then_some(conversations);
        Ok(shown)
    }

    /// What is linked to a task, and what its phases wait for.
    pub(super) async fn with_artifacts(
        &self,
        mut task: Task,
        grants: &mut super::needs_person::Grants,
    ) -> Reply<Task> {
        let changes = task.changes.iter_mut().flatten().map(|one| &mut one.facts);
        for facts in changes.chain([&mut task.change]) {
            if let Some(sent) = &mut facts.pull_request
                && sent.stands == Some(Stands::Open)
                && sent.artifact_id.is_none()
                && let Some(address) = &sent.address
            {
                sent.not_linked = !self.all_kinds().await?.that_know(address).is_empty();
            }
        }
        let id = &task.summary.id;
        let history = self.store.unlinked_merges(SPACE, id).await?;
        task.merge_history = (!history.is_empty()).then_some(history);
        let over = matches!(task.summary.stage, TaskStage::Done | TaskStage::Dropped);
        let linked = self
            .store
            .news_on_page_except(SPACE, id, over, super::show::QUIET)
            .await?;
        let waits = self.store.waits_on_page(SPACE, id).await?;
        if linked.is_empty() && waits.is_empty() {
            return Ok(task);
        }
        let all = self.all_kinds().await?;
        let there = self.store.artifacts(SPACE).await?;
        let there: BTreeMap<_, _> = there.iter().map(|one| (&*one.id, one)).collect();
        for one in linked {
            let Some(artifact) = there.get(&*one.link.artifact) else {
                continue;
            };
            let known = all.named(&artifact.kind);
            let all_of = |all: &[ArtifactNewsView]| -> Vec<ArtifactNews> {
                let all = all.iter();
                all.map(|one| news(known, artifact, one)).collect()
            };
            let kind = known.filter(|k| k.may_run()).map(|k| k.of_kind(artifact));
            if one.link.confirmed && task.design.publication.is_some() {
                let rules = self
                    .store
                    .approval_rules(SPACE, artifact, kind.as_ref(), now())
                    .await?;
                grants.linked(id, artifact, kind.as_ref(), &rules);
            }
            let proposal = if let Some(kind) = kind {
                self.store
                    .proposed_access(SPACE, &artifact.id, id, &kind)
                    .await?
                    .map(|one| TaskAccess {
                        shown: one.shown,
                        comment: one.comment,
                        change: one.change,
                    })
            } else {
                None
            };
            if !over
                && (task.changes.is_some()
                    || task.change.merging.is_none()
                    || task
                        .change
                        .pull_request
                        .as_ref()
                        .and_then(|sent| sent.artifact_id.as_ref())
                        == Some(&artifact.id))
                && let Some((says, _)) = self.merge_on(id, &all, artifact, None).await?
            {
                if let Some(all) = &mut task.changes {
                    let linked = self.store.linked_changes(SPACE, &[&artifact.id]).await?;
                    for one in all.iter_mut().filter(|one| {
                        linked
                            .get(&artifact.id)
                            .is_some_and(|lines| lines.contains(&one.id))
                    }) {
                        one.facts.merging = Some(says.clone());
                    }
                } else {
                    task.change.merging = Some(says);
                }
            }
            let sent = task
                .changes
                .iter()
                .flatten()
                .map(|one| &one.facts)
                .chain([&task.change])
                .filter_map(|facts| facts.pull_request.as_ref())
                .any(|sent| sent.artifact_id.as_ref() == Some(&artifact.id));
            let reviews = if sent && one.link.confirmed {
                self.review_conversations(
                    id,
                    !over
                        && artifact.fields.get("state")
                            == Some(&orchard_core::artifact::Value::Text("open".into())),
                    &one.held,
                    artifact,
                    known,
                )
                .await?
            } else {
                ReviewThreads::default()
            };
            task.artifacts.push(TaskArtifact {
                conversations: reviews.threads,
                conversation_count: reviews.count,
                conversations_unread: reviews.unread,
                proposal,
                link_id: one.link.id.clone(),
                artifact: summary(&all, artifact),
                held: all_of(&one.held),
                waiting: all_of(&one.waiting),
                asks_again: one.asks_again,
            });
        }
        if waits.is_empty() {
            return Ok(task);
        }
        let titles = |id: &str| {
            there
                .get(id)
                .map_or_else(|| id.into(), |one| one.title.clone())
        };
        for (wait, permission) in waits {
            let phase = task.phase_details.iter_mut();
            let Some(phase) = phase.into_iter().find(|phase| phase.id == wait.phase) else {
                continue;
            };
            let stuck = lock(&self.stuck).get(&wait.phase).cloned();
            let stuck = stuck.map(|(_, why)| why);
            let came = came(&wait, &task.artifacts);
            phase.waits_for = Some(shown_wait(&wait, titles, came, permission, stuck));
        }
        Ok(task)
    }
}

/// The news that a phase waited for, as far as nobody dealt with it.
fn came(wait: &NewsWaitView, linked: &[TaskArtifact]) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for one in linked {
        let on = wait.on.iter().find(|on| on.artifact == one.artifact.id);
        for news in one.held.iter().chain(&one.waiting) {
            if on.is_some_and(|on| on.events.contains(&news.event)) {
                let said = format!("“{}” at “{}”", news.says, one.artifact.title);
                if !all.contains(&said) {
                    all.push(said);
                }
            }
        }
    }
    all
}

const LOOK_AND_CONTINUE: &str =
    "No agent starts by itself for it now. Look at the news, and continue the phase.";

/// Dispatch can add a more precise reason later. Its silence is no permission to start.
fn shown_wait(
    wait: &NewsWaitView,
    title: impl Fn(&str) -> String,
    came: Vec<String>,
    permission: Option<Disposition>,
    stuck: Option<String>,
) -> PhaseWait {
    let on = wait.on.iter().map(|one| WaitsOn {
        artifact_id: one.artifact.clone(),
        title: title(&one.artifact),
        events: one.events.clone(),
    });
    let ended = wait.ended.map(|_| {
        let why = wait.why.clone();
        why.unwrap_or_else(|| match came.is_empty() {
            true => "What it waited for has happened.".into(),
            false => format!("What it waited for has happened: {}.", came.join(", ")),
        })
    });
    let needs_tap = wait
        .check_account
        .as_ref()
        .map(super::check_sign_in)
        .or_else(|| {
            ended
                .as_ref()
                .and_then(|_| match (wait.why.is_some(), permission) {
                    (false, Some(Disposition::EligibleForDispatch)) => stuck,
                    (false, Some(_)) => stuck.or_else(|| Some(LOOK_AND_CONTINUE.into())),
                    (false, None) => Some(LOOK_AND_CONTINUE.into()),
                    (true, _) if came.is_empty() => {
                        Some("Continue the phase if it should go on without that.".into())
                    }
                    (true, _) => Some(LOOK_AND_CONTINUE.into()),
                })
        });
    PhaseWait {
        on: on.collect(),
        since: moment(wait.since),
        until: moment(wait.until),
        ends_at: wait.ends_at.map(moment),
        ended,
        needs_tap,
    }
}

pub(super) fn wants(
    known: &Known,
    wanted: &[Wanted],
) -> Reply<Vec<(String, orchard_core::artifact::How)>> {
    for one in wanted {
        let is_theirs = || known.events().iter().any(|there| there.name == one.event);
        if ![GONE, GAP].contains(&&*one.event) && !is_theirs() {
            let why = format!(
                "The artifact type {} has no event {}.",
                known.kind.title, one.event
            );
            return Err(Refusal::new(Problem::Invalid, why));
        }
    }
    let wanted = wanted.iter();
    Ok(wanted
        .map(|one| (one.event.clone(), how_of(one.how)))
        .collect())
}

fn fits_role(role: &str) -> Reply<()> {
    needs_words("What it is for the task", role)?;
    fits("What it is for the task", role, LONGEST_ROLE)
}

#[derive(Default)]
struct ReviewEvidence {
    counts: Option<ReviewCounts>,
    skipped: bool,
}

fn review_evidence(details: &str, version: &str, github: bool) -> Option<ReviewEvidence> {
    use serde_json::Value as Json;
    let details = serde_json::from_str::<Json>(details).ok()?;
    let complete = |name: &str| {
        let part = &details["parts"][name];
        (part["status"] == "complete")
            .then(|| part["items"].as_array())
            .flatten()
    };
    let mut counts = ReviewCounts::default();
    let mut skipped = false;
    if let Some(checks) = complete("checks")
        && checks
            .iter()
            .all(|check| check["version"].is_string() && check["result"] != "unknown")
    {
        for check in checks {
            if check["version"] != version && check["testMerge"] != true {
                continue;
            }
            let count = match check["result"].as_str() {
                Some("failed") => &mut counts.failed,
                Some("stopped") => &mut counts.stopped,
                Some("waiting") => &mut counts.waiting,
                Some("running") => &mut counts.running,
                Some("passed") => &mut counts.passed,
                Some("skipped") => {
                    skipped = true;
                    continue;
                }
                _ => continue,
            };
            *count.get_or_insert(0) += 1;
        }
    }
    // History is unordered. Only the source can mark an eligible current position.
    let positions = || {
        let mut people = BTreeMap::new();
        for vote in complete("votes")? {
            if vote["counts"] == "no" || vote["vote"] == "commented" {
                continue;
            }
            // GitHub keeps the current objection in force across pushes.
            let standing = github && vote["vote"] == "opposed";
            if !standing && vote["version"].as_str()? != version {
                continue;
            }
            let word = vote["vote"].as_str()?;
            if vote["counts"] != "yes" || !matches!(word, "approved" | "opposed") {
                return None;
            }
            let key = (vote["voterType"].as_str(), vote["voter"].as_str()?);
            if let Some(other) = people.insert(key, word)
                && other != word
            {
                return None;
            }
        }
        Some(people)
    };
    if let Some(people) = positions() {
        for word in people.into_values() {
            let count = if word == "approved" {
                &mut counts.approved
            } else {
                &mut counts.opposed
            };
            *count.get_or_insert(0) += 1;
        }
    }
    Some(ReviewEvidence {
        counts: (counts != ReviewCounts::default()).then_some(counts),
        skipped,
    })
}

impl ReviewEvidence {
    fn checks_passed(&self, overall: Option<&Value>) -> bool {
        let Some(Value::Text(value)) = overall else {
            return false;
        };
        let counts = self.counts.as_ref();
        if counts.is_some_and(|c| {
            c.failed.is_some() || c.running.is_some() || c.waiting.is_some() || c.stopped.is_some()
        }) {
            return false;
        }
        let passed = counts.is_some_and(|c| c.passed.is_some());
        match value.as_str() {
            "passed" => passed,
            "passed_some_skipped" => passed || self.skipped,
            _ => false,
        }
    }
}

pub(super) fn summary(all: &AllKinds, view: &ArtifactView) -> ArtifactSummary {
    let known = all.named(&view.kind);
    let state = if view.gone {
        ArtifactState::Gone
    } else if view.why.is_some() {
        ArtifactState::Unknown
    } else if view.reading == 0 {
        ArtifactState::New
    } else {
        ArtifactState::Known
    };
    let some = |text: &str| (!text.is_empty()).then(|| text.to_owned());
    let review = known.filter(|k| {
        !view.access_denied
            && k.may_run()
            && k.kind.supports.is_some()
            && k.digest == view.digest
            && !view.gone
    });
    let github = view.kind == "orchard/pull-request";
    let evidence = review
        .filter(|_| view.why.is_none() && view.reading > 0)
        .and(view.details.as_deref())
        .and_then(|details| review_evidence(details, &view.version, github))
        .unwrap_or_default();
    let mut progress = known
        .filter(|_| !view.access_denied)
        .map_or_else(Vec::new, |known| steps(&known.kind, view));
    if review.is_some() && github {
        let checks = view.fields.get("checks");
        let none = matches!(checks, Some(Value::Text(value)) if value == "none");
        for step in &mut progress {
            if step.shows.as_deref() == Some("checks") {
                step.reached &= none || evidence.checks_passed(checks);
            }
        }
    }
    ArtifactSummary {
        access_denied: view.access_denied.then_some(true),
        review_files: review.map(|k| k.digest.clone()),
        review_counts: evidence.counts,
        id: view.id.clone(),
        kind_id: view.kind.clone(),
        theirs: view.theirs.clone(),
        kind: known.map_or_else(|| view.kind.clone(), |known| known.kind.title.clone()),
        title: view.title.clone(),
        state,
        reading: view.reading,
        fields: if view.access_denied {
            vec![]
        } else {
            fields(known, view)
        },
        steps: progress,
        links: view.links.iter().map(link).collect(),
        asks: view.asks,
        unseen: view.unseen,
        icon: known.and_then(|known| known.kind.icon.clone()),
        link: view.link.clone(),
        place: view.place.place.clone().filter(|_| !view.access_denied),
        version: some(&view.version),
        acts_as: view.acts_as.clone(),
        read_at: view.read_at.map(moment),
        why: view.why.clone(),
        why_since: view.why_since.map(moment),
    }
}

fn steps(kind: &orchard_packs::Kind, view: &ArtifactView) -> Vec<ArtifactStep> {
    if view.reading == 0 {
        return vec![];
    }
    let all = kind.steps_at(&view.fields);
    all.map(|(one, reached)| ArtifactStep {
        title: one.title.clone(),
        reached,
        shows: one.shows.clone(),
    })
    .collect()
}

// An artifact type chooses the shape of its panel data. Keep that text intact and only
// offer whole values, never object keys or an address taken from prose.
fn data_links(data: &str) -> Option<Vec<String>> {
    use serde_json::Value as Json;
    fn collect(value: Json, links: &mut BTreeSet<String>) {
        match value {
            Json::String(text) if packs::is_kind_link(&text) => {
                links.insert(text);
            }
            Json::Array(values) => values.into_iter().for_each(|v| collect(v, links)),
            Json::Object(values) => values.into_values().for_each(|v| collect(v, links)),
            _ => {}
        }
    }
    let mut links = BTreeSet::new();
    collect(serde_json::from_str(data).ok()?, &mut links);
    (!links.is_empty()).then(|| links.into_iter().collect())
}

/// In the order of the artifact type. Without it, by the names that were read last.
fn fields(known: Option<&Arc<Known>>, view: &ArtifactView) -> Vec<ArtifactField> {
    if let Some(known) = known {
        let titled = known.fields_at(view);
        let all = titled.iter().map(|one| {
            let value = view.fields.get(&one.field.name);
            let (tone, value_title) = match value {
                Some(Value::Text(text)) => {
                    let at = (one.field.name.clone(), text.clone());
                    let tone = known.kind.tones.get(&at).copied().map(tone);
                    (tone, one.value_titles.get(text).cloned())
                }
                _ => (None, None),
            };
            ArtifactField {
                name: one.field.name.clone(),
                title: one.title.clone(),
                of: field_type(one.field.of),
                value: value.map(scalar),
                value_title,
                tone,
            }
        });
        return all.collect();
    }
    let all = view.fields.iter().map(|(name, value)| ArtifactField {
        name: name.clone(),
        title: name.clone(),
        of: field_type(match value {
            Value::YesNo(_) => Type::YesNo,
            Value::Number(_) => Type::Number,
            Value::Text(_) => Type::Text,
        }),
        value: Some(scalar(value)),
        value_title: None,
        tone: None,
    });
    all.collect()
}

fn tone(tone: ToneOfKind) -> Tone {
    match tone {
        ToneOfKind::Good => Tone::Good,
        ToneOfKind::Warn => Tone::Warn,
        ToneOfKind::Bad => Tone::Bad,
    }
}

fn read_link(
    now: &WouldAct,
    by_itself: Option<&[ActsThen]>,
    lead: Option<&[ActsThen]>,
    worker: Option<&[ActsThen]>,
    ends_yes: Option<bool>,
) -> Reply<()> {
    read_all(by_itself, &now.by_itself)?;
    read_all_agents((lead, &now.lead), (worker, &now.worker))?;
    read_warning(ends_yes, now.ends_yes.unwrap_or_default())
}

fn read_warning(shown: Option<bool>, ends_yes: bool) -> Reply<()> {
    if shown.unwrap_or_default() != ends_yes {
        return Err(outdated("What happens to your approval has changed."));
    }
    Ok(())
}

fn link(view: &LinkView) -> ArtifactLink {
    ArtifactLink {
        lead: None,
        worker: None,
        confirm_ends_yes: None,
        unlink_ends_yes: None,
        id: view.id.clone(),
        task_id: view.task.clone(),
        role: view.role.clone(),
        wants: (view.wants.iter())
            .map(|(event, of)| Wanted {
                event: event.clone(),
                how: how(*of),
            })
            .collect(),
        by: match view.by {
            LinkedBy::Owner => ActionBy::Owner,
            LinkedBy::Agent => ActionBy::Agent,
            LinkedBy::Lead => ActionBy::Lead,
        },
        confirmed: view.confirmed,
        number: view.number,
        phase_id: view.phase.clone(),
        by_itself: None,
        access: None,
        made_by: view.made_by.as_ref().map(|from| MadeBy {
            artifact_id: from.artifact.clone(),
            artifact: from.of.clone(),
            action: from.action.clone(),
        }),
    }
}

/// `version` is the present one of the artifact.
pub(super) fn entry(known: Option<&Arc<Known>>, version: &str, view: &EntryView) -> ArtifactEntry {
    let sorts = known.into_iter().flat_map(|known| &known.kind.entries);
    let mut sorts = sorts.filter(|(name, _)| *name == view.sort);
    ArtifactEntry {
        id: view.id.clone(),
        sort: sorts
            .next()
            .map_or_else(|| view.sort.clone(), |(_, title)| title.clone()),
        text: view.text.clone(),
        edited: view.edited,
        ours: view.ours,
        by: view.by.clone(),
        review_requested: known
            .filter(|k| {
                k.may_run() && k.kind.events.iter().any(|e| {
                    e.role.is_some()
                        && matches!(&e.event.when,artifact::When::Entry(sort) if sort==&view.sort)
                })
            })
            .map(|_| true),
        recipient: known.filter(|k| k.may_run()).and(view.recipient.clone()),
        about: known
            .filter(|k| k.kind.supports.is_some())
            .and(view.about.clone()),
        by_id: view.by_id.clone(),
        at: view.at.clone(),
        link: view.link.clone(),
        older_version: view.about.clone().filter(|about| about != version),
        place: view.place.clone(),
        reply_to: view.reply_to.clone(),
    }
}

pub(super) fn news(
    known: Option<&Arc<Known>>,
    there: &ArtifactView,
    view: &ArtifactNewsView,
) -> ArtifactNews {
    let titles = known.and_then(|known| {
        let name = &known.kind.field_of_event(&view.event)?.field.name;
        let mut all = known.fields_at(there).into_iter();
        Some(all.find(|one| one.field.name == *name)?.value_titles)
    });
    let said = |value: &Value| match (value, &titles) {
        (Value::Text(_), Some(titles)) => Scalar::Text(shown(value, titles)),
        _ => scalar(value),
    };
    ArtifactNews {
        id: view.id,
        event: view.event.clone(),
        says: view.says.clone(),
        at: moment(view.at),
        reading: view.reading,
        version: (!view.version.is_empty()).then(|| view.version.clone()),
        was: view.was.as_ref().map(said),
        is: view.is.as_ref().map(said),
        entry: view
            .entry
            .as_ref()
            .map(|one| entry(known, &there.version, one)),
        action_id: view.action.as_ref().map(|action| action.id.clone()),
        request: view.request.as_ref().map(|(one, link)| AskedNews {
            action_id: one.action.clone(),
            title: one.title.clone(),
            state: asked_state(State::ALL.into_iter().find(|is| is.name() == one.state)),
            also: one.also.clone(),
            why: one.why.clone(),
            part: one.part.clone(),
            outcome: one.outcome.clone(),
            link: link.clone(),
            asked_for: one.asked_for.clone(),
        }),
    }
}

/// What counts of two answers in one turn. Without a second one the first stands, but not `elsewhere`: then
/// it has the values of another place.
fn of_two(first: Option<Seen>, again: Seen, elsewhere: bool) -> Seen {
    let is_older = match (&first, &again) {
        (Some(Seen::Reading(first)), Seen::Reading(again)) => {
            let known = artifact::Known {
                version: first.reading.version.clone(),
                source_at: first.reading.source_at,
                ..Default::default()
            };
            known.may_be_after(&again.reading)
        }
        _ => false,
    };
    match first {
        Some(first) if !elsewhere && (is_older || matches!(again, Seen::Unknown(..))) => first,
        _ if is_older => Seen::Unknown(store::OLDER.into(), None),
        _ => again,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_counts_include_the_test_merge_only_for_the_displayed_head() {
        use serde_json::{Value as Json, json};
        let case: Json = serde_json::from_str(include_str!(
            "../../../../artifact-types/pull-request/cases/test-merge.json"
        ))
        .unwrap();
        for (i, expected) in [
            json!({"failed":1,"passed":1}),
            json!({"passed":2}),
            Json::Null,
        ]
        .into_iter()
        .enumerate()
        {
            let read = &case["steps"][i]["answers"][0]["reading"];
            let evidence = review_evidence(
                &read["details"].to_string(),
                read["version"].as_str().unwrap(),
                true,
            )
            .unwrap();
            assert_eq!(json!(evidence.counts), expected);
            let overall = read["fields"]["checks"]
                .as_str()
                .map(|s| Value::Text(s.into()));
            assert_eq!(evidence.checks_passed(overall.as_ref()), i == 1);
            assert!(!evidence.checks_passed(None));
        }
        let read = &case["steps"][0]["answers"][0]["reading"];
        let mut details = read["details"].clone();
        let checks = &mut details["parts"]["checks"];
        checks["status"] = json!("partial");
        checks["items"][0]
            .as_object_mut()
            .unwrap()
            .remove("testMerge");
        let evidence = review_evidence(
            &details.to_string(),
            read["version"].as_str().unwrap(),
            true,
        )
        .unwrap();
        assert!(evidence.counts.is_none());
        for state in ["passed", "passed_some_skipped", "none"] {
            assert!(!evidence.checks_passed(Some(&Value::Text(state.into()))));
        }
    }

    #[test]
    fn review_counts_include_unfinished_checks_and_uncertain_objections() {
        use serde_json::{Value as Json, json};
        let case: Json = serde_json::from_str(include_str!(
            "../../../../artifact-types/pull-request/cases/checks.json"
        ))
        .unwrap();
        let read = &case["steps"][0]["answers"][0]["reading"];
        let version = read["version"].as_str().unwrap();
        let mut details = read["details"].clone();
        for state in ["waiting", "stopped"] {
            details["parts"]["checks"]["items"][0]["result"] = json!(state);
            let evidence = review_evidence(&details.to_string(), version, true).unwrap();
            assert!(!evidence.checks_passed(Some(&Value::Text("passed_some_skipped".into()))));
            assert_eq!(json!(evidence.counts), json!({state: 1, "passed": 2}));
        }
        let mut details = json!({"parts":{"votes":{"status":"complete","items":[
            {"voter":"one","version":version,"vote":"approved","counts":"yes"},
            {"voter":"two","version":"old","vote":"opposed","counts":"unknown"}
        ]}}});
        for (eligibility, expected) in [
            ("unknown", Json::Null),
            ("yes", json!({"approved":1,"opposed":1})),
            ("no", json!({"approved":1})),
        ] {
            details["parts"]["votes"]["items"][1]["counts"] = json!(eligibility);
            assert_eq!(
                json!(
                    review_evidence(&details.to_string(), version, true)
                        .unwrap()
                        .counts
                ),
                expected
            );
        }
    }

    #[test]
    fn review_counts_only_summarize_reported_outcomes() {
        use serde_json::json;
        let parts = json!({
            "checks":{"status":"partial","items":[
                {"result":"failed","title":"private job"}, {"result":"running"},
                {"result":"passed"}, {"result":"passed","version":"old"}, {"result":"unknown"}
            ]},
            "votes":{"status":"complete","items":[
                {"voter":"one","vote":"approved"}, {"voter":"one","vote":"opposed"},
                {"voter":"two","vote":"approved"}, {"voter":"two","vote":"commented"},
                {"voter":"three","vote":"approved"}, {"voter":"three","vote":"withdrawn"},
                {"voter":"four","vote":"approved","counts":"no"}, {"vote":"opposed","version":"old"}
            ]}
        });
        let totals = |parts: serde_json::Value| {
            review_evidence(&json!({"parts":parts}).to_string(), "now", false)
                .unwrap()
                .counts
        };
        assert_eq!(totals(parts), None);
        assert_eq!(
            json!(totals(json!({"votes":{"status":"complete","items":[
                {"voter":"one","voterType":"person","version":"now","vote":"approved","counts":"yes"},
                {"voter":"one","voterType":"team","version":"now","vote":"opposed","counts":"yes"}
            ]}}))),
            json!({"approved":1,"opposed":1})
        );
        let mut votes = vec![
            json!({"version":"now","vote":"approved","voter":"one","counts":"yes"}),
            json!({"version":"now","vote":"opposed","voter":"one","counts":"yes"}),
        ];
        for _ in 0..2 {
            assert_eq!(
                totals(json!({"votes":{"status":"complete","items":votes}})),
                None
            );
            votes.reverse();
        }
        assert_eq!(
            totals(
                json!({"checks":{"status":"partial","items":[{"version":"now","result":"passed"}]}})
            ),
            None
        );
        assert_eq!(
            totals(json!({"checks":{"status":"complete","items":[{"result":"passed"}]}})),
            None
        );
        assert_eq!(
            totals(
                json!({"votes":{"status":"complete","items":[{"voter":"one","vote":"approved","counts":"yes"}]}})
            ),
            None
        );
        let reported = json!({
            "checks":{"status":"complete","items":[{"version":"now","result":"passed"},{"version":"now","result":"running"},
                {"version":"trial","testMerge":true,"result":"failed"},{"version":"old","result":"failed"}]},
            "votes":{"status":"complete","items":[{"voter":"one","version":"now","vote":"approved","counts":"yes"},
                {"voter":"two","version":"now","vote":"opposed","counts":"yes"},{"voter":"two","version":"now","vote":"approved","counts":"no"}]}
        });
        assert_eq!(
            json!(totals(reported)),
            json!({"failed":1,"running":1,"passed":1,"opposed":1,"approved":1})
        );
        for status in ["denied", "unknown", "unsupported"] {
            assert_eq!(
                totals(json!({"checks":{"status":status},"votes":{"status":status}})),
                None
            );
        }
        assert_eq!(
            totals(json!({"checks":{"status":"complete","items":[]}})),
            None
        );
        assert_eq!(review_evidence("{}", "now", false).unwrap().counts, None);
        assert_eq!(
            totals(json!({"votes":{"status":"complete","items":[
                {"voter":"one","vote":"opposed","version":"old","counts":"yes"}
            ]}})),
            None
        );
    }

    #[test]
    fn a_waiting_task_names_the_account_to_check() {
        for name in ["Codex", "Antigravity", "Second"] {
            let wait = NewsWaitView {
                phase: "p".into(),
                on: vec![],
                since: 1,
                until: 20,
                ends_at: None,
                ended: Some(10),
                why: None,
                check_account: Some(orchard_store::CheckSignIn::SignedOut(name.into())),
            };
            let shown = shown_wait(&wait, str::to_owned, vec!["A reply".into()], None, None);
            assert_eq!(
                shown.needs_tap,
                Some(format!(
                    "{name} signed out. Check who is signed in and tap Continue."
                ))
            );
        }
    }

    fn look(version: &str, at: i64) -> Seen {
        Seen::Reading(Box::new(artifact::Look {
            title: "New menu".into(),
            link: None,
            place: None,
            acts_as: None,
            reading: artifact::Reading {
                version: version.into(),
                source_at: Some(at),
                ..Default::default()
            },
            signed: vec![],
            data: "null".into(),
            parts: None,
            contains: None,
            measured: None,
            logs: None,
            details: None,
            why_failed: None,
        }))
    }

    #[test]
    fn a_silent_source_keeps_its_own_pace_until_it_answers() {
        let minute = 60_000;
        let mut one = ToLook {
            id: "a".into(),
            kind: "file".into(),
            theirs: "menu".into(),
            version: "1".into(),
            asked_at: Some(0),
            not_before: None,
            failed_since: Some(0),
            needs_look: true,
        };
        for asked in [0, 1, 2, 3, 63, 180, 181] {
            one.asked_at = Some(asked * minute);
            let next = (asked + 1) * minute;
            assert!(!one.due(minute, next - 1, None));
            assert!(one.due(minute, next, None));
        }
        let at = 181 * minute;
        for (until, next) in [
            (at - 30_000, at + minute),
            (at, at + minute),
            (at + 500, at + minute),
            (at + minute, at + minute),
            (200 * minute, 200 * minute),
        ] {
            one.not_before = Some(until);
            assert!(!one.due(minute, next - 1, None));
            assert!(!one.due(minute, next - 1, Some(next - 1)));
            assert!(one.due(minute, next, None));
        }
        one.not_before = None;
        one.failed_since = None;
        assert!(!one.due(minute, 181 * minute, None));
        assert!(one.due(minute, 182 * minute, None));
    }

    #[test]
    fn a_place_must_stay_the_same_between_questions_about_seventeen_commits() {
        for last in [Some("v1"), Some("v2"), None] {
            let place = packs::ToLook {
                id: "production".into(),
                contains: (0..=MOST_CHANGES).map(|n| n.to_string()).collect(),
                ..Default::default()
            };
            let mut sizes = vec![];
            let (mut seen, _) = in_batches(vec![place.clone()], |batch| {
                let [one] = batch else { panic!("one place") };
                sizes.push(one.contains.len());
                let version = if sizes.len() == 1 { Some("v1") } else { last };
                let Some(version) = version else {
                    return Ok((BTreeMap::new(), None));
                };
                let Seen::Reading(mut view) = look(version, 1) else {
                    unreachable!()
                };
                view.contains = Some(
                    one.contains
                        .iter()
                        .map(|id| artifact::Contained::cannot_tell(id, "Test"))
                        .collect(),
                );
                Ok(([(one.id.clone(), Seen::Reading(view))].into(), None))
            })
            .unwrap();
            assert_eq!(sizes, [MOST_CHANGES, 1]);
            match seen.remove(&place.id).unwrap() {
                Seen::Reading(view) if last == Some("v1") => {
                    let commits: Vec<_> = view
                        .contains
                        .unwrap()
                        .into_iter()
                        .map(|answer| answer.version)
                        .collect();
                    assert_eq!(commits, place.contains);
                }
                Seen::Unknown(..) if last != Some("v1") => {}
                _ => panic!("wrong answer after {last:?}"),
            }
        }
    }

    #[test]
    fn every_owner_link_change_waits_for_the_same_turn() {
        let code = include_str!("artifacts.rs");
        for (method, write) in [
            ("link", ".link_artifact("),
            ("set_link", ".change_link("),
            ("end_link", ".unlink("),
        ] {
            let body = code.split_once(&format!("async fn {method}(")).unwrap().1;
            let before = body.split_once(write).unwrap().0;
            assert!(before.contains("self.owner_turn.lock().await"), "{method}");
        }
    }

    #[test]
    fn only_whole_addresses_of_the_kind_are_offered() {
        for part in [
            "checks",
            "reviews",
            "comments",
            "deployments",
            "files",
            "new",
        ] {
            let text = serde_json::json!({
                (part): [{"link": "https://shop.test/1"}, {"url":"http://shop.test/2"},
                    {"link":"https://shop.test/with space"}, {"link":"https://shop.test/café"}],
                "more": [{"nested": ["https://shop.test/1", "see https://shop.test/3", "https://"]}],
                "https://shop.test/key": 1
            });
            assert_eq!(
                data_links(&text.to_string()).unwrap(),
                ["http://shop.test/2", "https://shop.test/1"],
                "{part}"
            );
        }
        assert_eq!(data_links(r#"{"link":"not an address"}"#), None);
    }

    #[test]
    fn of_two_answers_in_one_turn_an_older_one_never_counts() {
        let unknown = || Seen::Unknown("No answer.".into(), None);
        let (old, new) = (|| look("b2", 20), || look("c3", 30));
        for elsewhere in [false, true] {
            assert_eq!(of_two(Some(old()), new(), elsewhere), new());
        }
        assert_eq!(of_two(Some(new()), old(), false), new());
        assert_eq!(of_two(Some(new()), unknown(), false), new());
        // The first one has the values of another place, so it does not count either.
        assert_eq!(of_two(Some(new()), unknown(), true), unknown());
        let neither = Seen::Unknown(store::OLDER.into(), None);
        assert_eq!(of_two(Some(new()), old(), true), neither);
        let gone = || Seen::Gone("It is burnt.".into());
        assert_eq!(of_two(Some(new()), gone(), false), gone());
    }

    #[test]
    fn a_held_token_goes_only_to_the_host_that_the_kind_names() {
        let is = |command: &[&str], host| {
            let command: Vec<_> = command.iter().map(|word| (*word).to_owned()).collect();
            is_for(&command, host)
        };
        let named = ["gh", "auth", "token", "--hostname", "git.example.com"];
        assert!(is(&named, "git.example.com") && !is(&named, "github.com"));
        let named = ["/opt/gh", "auth", "token", "--hostname=git.example.com"];
        assert!(is(&named, "git.example.com") && !is(&named, "github.com"));
        let bare = ["gh", "auth", "token"];
        assert!(is(&bare, "github.com") && !is(&bare, "git.example.com"));
        assert!(!is(&["pass", "github.com"], "github.com") && !is(&[], "github.com"));
    }

    #[test]
    fn a_kind_finds_its_token_and_nothing_else_of_the_host() {
        let names = |token| -> Vec<String> {
            let all = environment("/bin", token).into_iter();
            all.map(|(name, _)| name).collect()
        };
        let own = ["PATH", "HOME", "TMPDIR", "LANG", "ORCHARD_TOKEN"];
        let allowed = [&own[..], &["XDG_CONFIG_HOME", "GH_CONFIG_DIR"]].concat();
        for (token, has) in [(None, false), (Some("made-up"), true)] {
            let names = names(token);
            assert!(names.iter().all(|name| allowed.contains(&&**name)));
            assert_eq!(names.contains(&"ORCHARD_TOKEN".into()), has);
        }
    }
}
