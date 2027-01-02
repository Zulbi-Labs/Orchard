//! Whether the agent of a run goes on in its own conversation, and what goes when that is over. The
//! rule is in [`orchard_core::same_agent`], and the store decides by it once for each run.

use std::{path::PathBuf, sync::Arc, time::Duration};

use orchard_core::same_agent::{Agent, Why};
use orchard_runner::{Adapter, Conversation, Ended, Ending as Exit, Failure, Person as Said};
use orchard_store::{AccountView, Conversation as Kept, Now, WhoGoesOn, Worker};

use tokio::{sync::watch, time::Instant};

use super::{Orchard, Reply, SPACE, blocking, fault, runner, runs::Why as Told};
use crate::{
    secret::{hash, random},
    types::{Problem, Refusal},
};

/// How long a step waits until the run before is over. That one can talk for half a minute after its
/// result and needs a moment to end, and then Orchard puts its last edits aside.
const LAST_RUN: Duration = Duration::from_secs(60);
const LOOK_AGAIN: Duration = Duration::from_millis(200);

/// What one start of an agent has to know about it.
#[derive(Clone, Debug)]
pub(super) struct Talk {
    /// What the store decided.
    pub agent: Agent,
    /// `None` if its tool keeps nothing.
    pub kept: Option<Conversation>,
    /// It goes on with it.
    pub goes_on: bool,
    /// Its agent worked on this step there before. Otherwise it knows the task from an earlier step.
    pub began_step: bool,
    /// Its agent surely has its whole assignment there, so its brief tells only what is new.
    pub has_brief: bool,
    /// The model that it had. The tool does not take the same one by itself.
    pub model: Option<String>,
    /// Who was signed in when this was decided, as a hash.
    person: Option<String>,
}

/// Whether whoever it was decided for is still signed in.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Person {
    Same,
    Another,
    /// The tool did not say it this time.
    Unknown,
}

/// A UUID of version 4.
fn new_id() -> String {
    let hex = random::<16>();
    format!(
        "{}-{}-4{}-a{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[13..16],
        &hex[17..20],
        &hex[20..]
    )
}

fn is_to_end(told: &watch::Receiver<Option<Told>>) -> bool {
    told.borrow().is_some()
}

impl Orchard {
    /// The tool may know the model of a retained conversation even when it
    /// never named one in an answer. Use the same lookup before handoff.
    pub(super) async fn recorded_model(&self, phase: &str, account: &str) -> Reply<Option<String>> {
        let next = Worker {
            space: super::SPACE.into(),
            phase: phase.into(),
            generation: i64::MAX,
        };
        let Some(last) = self
            .store
            .last_conversation(&next)
            .await?
            .filter(|last| last.account == account)
        else {
            return Ok(None);
        };
        let Some(adapter) = self.tools.adapter(account, "", "", None, None) else {
            return Ok(None);
        };
        self.tool_model(adapter, &last).await
    }

    async fn tool_model(&self, adapter: Arc<dyn Adapter>, last: &Kept) -> Reply<Option<String>> {
        let last = self.as_kept(last, true);
        blocking(move || adapter.model_of(&last)).await
    }

    /// Decides it for this run, right before its agent gets ready. `who` is what the tool said about
    /// itself. `None` if the run is over.
    pub(super) async fn who_goes_on(
        &self,
        worker: &Worker,
        account: &str,
        who: Option<&String>,
        adapter: &Arc<dyn Adapter>,
        told: &mut watch::Receiver<Option<Told>>,
    ) -> Reply<Option<Talk>> {
        // A tool that keeps its conversation would write the log down.
        let keeps = adapter.goes_on() && !self.reads_logs.has(worker);
        let person = match keeps {
            true => self.person(account, who, adapter).await?,
            false => None,
        };
        if let Some(person) = &person {
            let separate = who.is_none_or(|id| hash(id) != *person);
            self.store.runs_known_as(worker, person, separate).await?;
        }
        let last = self.store.last_conversation(worker).await?;
        let last = last.filter(|last| keeps && last.account == account);
        if last.is_some() {
            self.until_last_is_over(worker, told).await?;
        }
        let had = match last {
            // Asking a tool can take as long as closing Orchard may.
            Some(last) if !is_to_end(told) => {
                let model = self.tool_model(adapter.clone(), &last).await?;
                fault::point("model looked up");
                model
            }
            _ => None,
        };
        let now = Now {
            keeps,
            person: person.as_deref(),
            had: had.as_deref(),
            lists_models: matches!(
                adapter.kind(),
                orchard_runner::Kind::Codex | orchard_runner::Kind::Claude
            ),
        };
        let decided = self.store.decide_agent(worker, now, || is_to_end(told));
        let Some(decided) = decided.await? else {
            return Ok(None);
        };
        let talk = self.talk(worker, adapter, decided, person).await?;
        Ok(Some(talk))
    }

    /// The next step can begin right after the owner accepted a result, and its agent may still say its last
    /// words then. Two must never talk in one conversation, so this waits, but not for ever: later a new
    /// agent begins. Nor does it wait once this run is to end.
    async fn until_last_is_over(
        &self,
        worker: &Worker,
        told: &mut watch::Receiver<Option<Told>>,
    ) -> Reply<()> {
        let until = Instant::now() + fault::limit("last run", LAST_RUN);
        while !self.store.last_is_over(worker).await? && Instant::now() < until {
            tokio::select! {
                () = tokio::time::sleep(LOOK_AGAIN) => {}
                _ = told.wait_for(Option::is_some) => break,
            }
        }
        Ok(())
    }

    /// The same run with a new agent, if its tool could not go on and did nothing. `None` if that is not
    /// certain, or another try would fail in the same way.
    pub(super) async fn new_agent_instead(
        &self,
        worker: &Worker,
        adapter: &Arc<dyn Adapter>,
        (talk, ended): (&Talk, &Ended),
        told: &watch::Receiver<Option<Told>>,
    ) -> Reply<Option<Talk>> {
        // A limit, a sign-in, a connection or a change of settings has nothing to do with the conversation.
        let because_of_it = matches!(
            &ended.ending,
            Exit::Failed {
                failure: Failure::Unknown,
                ..
            }
        );
        let certain = ended.did_nothing && ended.stopped.confirmed;
        if !talk.goes_on || !because_of_it || !certain || self.live.has_called(worker) {
            return Ok(None);
        }
        let now = Now {
            keeps: true,
            person: talk.person.as_deref(),
            had: None,
            lists_models: false,
        };
        self.anew(worker, adapter, (Why::Stuck, now), told).await
    }

    /// The same for one that did not start, because nobody can say any more who is signed in.
    pub(super) async fn new_agent_for_nobody_known(
        &self,
        worker: &Worker,
        adapter: &Arc<dyn Adapter>,
        told: &watch::Receiver<Option<Told>>,
    ) -> Reply<Option<Talk>> {
        let now = Now {
            keeps: true,
            person: None,
            had: None,
            lists_models: false,
        };
        self.anew(worker, adapter, (Why::UnknownPerson, now), told)
            .await
    }

    async fn anew(
        &self,
        worker: &Worker,
        adapter: &Arc<dyn Adapter>,
        (why, now): (Why, Now<'_>),
        told: &watch::Receiver<Option<Told>>,
    ) -> Reply<Option<Talk>> {
        let decided = self.store.begin_anew(worker, why, now, || is_to_end(told));
        let Some(decided) = decided.await? else {
            return Ok(None);
        };
        let person = now.person.map(Into::into);
        Ok(Some(self.talk(worker, adapter, decided, person).await?))
    }

    async fn talk(
        &self,
        worker: &Worker,
        adapter: &Arc<dyn Adapter>,
        decided: WhoGoesOn,
        person: Option<String>,
    ) -> Reply<Talk> {
        let goes_on = decided.agent == Agent::Same;
        let model = decided.conversation.as_ref();
        let has_brief = goes_on && model.is_some_and(|one| one.has_brief);
        let model = model.and_then(|one| one.model.clone());
        let began_step = match goes_on {
            true => (self.store.known(worker).await?).is_some_and(|known| known.began_step),
            false => false,
        };
        let mut kept = (decided.conversation.as_ref()).map(|one| self.as_kept(one, goes_on));
        if let Some(new) = kept.as_mut().filter(|_| !goes_on && adapter.takes_an_id()) {
            // Known before the agent starts, so nothing of it is ever kept without a name.
            let id = new_id();
            self.store.name_conversation(worker, &id).await?;
            new.id = Some(id);
        }
        Ok(Talk {
            agent: decided.agent,
            kept,
            goes_on,
            began_step,
            has_brief,
            model: model.filter(|_| goes_on),
            person,
        })
    }

    fn as_kept(&self, one: &Kept, goes_on: bool) -> Conversation {
        Conversation {
            id: one.session.clone(),
            goes_on,
            home: self.places.conversation(&began(one)),
        }
    }

    /// One that nobody knew then cannot be another one now, and nobody goes on with that conversation.
    pub(super) async fn is_still_there(
        &self,
        account: &str,
        talk: &Talk,
        who: Option<&String>,
        adapter: &Arc<dyn Adapter>,
    ) -> Reply<Person> {
        if talk.kept.is_none() || talk.person.is_none() {
            return Ok(Person::Same);
        }
        Ok(match self.person(account, who, adapter).await? {
            None => Person::Unknown,
            now if now == talk.person => Person::Same,
            Some(_) => Person::Another,
        })
    }

    /// Who is signed in to the tool of this account, asked at this moment, as a hash. `None` if it is one
    /// that never says it. Takes long, so call it before any lock.
    pub(super) async fn signed_in_now(&self, account: &AccountView) -> Reply<Option<String>> {
        let who = self.tools.who(&account.id);
        let adapter = self.tools.adapter(&account.id, "", "", None, None);
        let said = match adapter {
            Some(adapter) => blocking(move || adapter.person()).await?,
            None => Said::Unknown,
        };
        self.remember_name(&account.id, who.as_ref(), &said).await?;
        let has_mark = account.by_use.is_some() || account.kind.says_who();
        known_as(who.as_ref(), said, has_mark).ok_or_else(|| {
            let why = format!(
                "{} does not say who is signed in there at the moment. That can pass.",
                account.name
            );
            Refusal::new(Problem::Blocked, why)
        })
    }

    pub(super) async fn name_when_asked(&self, account: &str) -> Reply<Option<String>> {
        let Some(adapter) = self.tools.adapter(account, "", "", None, None) else {
            return Ok(None);
        };
        let who = self.tools.who(account);
        let said = blocking(move || adapter.person()).await?;
        self.remember_name(account, who.as_ref(), &said).await
    }

    async fn remember_name(
        &self,
        account: &str,
        who: Option<&String>,
        said: &Said,
    ) -> Reply<Option<String>> {
        let Said::Is(more) = said else {
            return Ok(None);
        };
        let now = Some(named(who, more));
        if self
            .store
            .observed_name(super::SPACE, account, now.as_deref())
            .await?
        {
            self.everything_changed();
        }
        Ok(now)
    }

    pub(super) async fn check_named_sign_in(
        &self,
        worker: &Worker,
        account: &str,
        allowed: Option<&str>,
    ) -> Reply<()> {
        if allowed.is_some() {
            self.name_when_asked(account).await?;
        }
        if let Some(change) = self.store.sign_in_change(worker).await? {
            return Err(Refusal::new(
                Problem::Blocked,
                super::check_sign_in(&change),
            ));
        }
        Ok(())
    }

    /// As a hash. `None` if nobody says it.
    async fn person(
        &self,
        account: &str,
        who: Option<&String>,
        adapter: &Arc<dyn Adapter>,
    ) -> Reply<Option<String>> {
        let adapter = adapter.clone();
        let said = blocking(move || adapter.person()).await?;
        self.remember_name(account, who, &said).await?;
        Ok(as_hash(who, said))
    }

    pub(super) async fn watch_conversations(self) {
        let mut closing = self.closing.subscribe();
        loop {
            tokio::select! {
                () = self.forget_soon.notified() => {}
                _ = closing.wait_for(|closing| *closing) => return,
            }
            self.forget_conversations().await;
        }
    }

    /// Whatever tools and Orchard kept of conversations that nobody goes on with. What cannot go now is
    /// tried again.
    async fn forget_conversations(&self) {
        let finished = match self.store.finished_conversations(SPACE).await {
            Ok(finished) => finished,
            Err(error) => return eprintln!("Finished conversations are not known: {error}"),
        };
        fault::point("conversations checked");
        for one in finished {
            if self.is_closing() {
                return;
            }
            let gone = async {
                self.forget_one(&one).await?;
                Ok::<_, crate::types::Refusal>(self.store.conversation_gone(&one).await?)
            };
            if let Err(why) = gone.await {
                eprintln!(
                    "The conversation of run {} is still kept: {}",
                    super::places::run_name(&began(&one)),
                    why.message
                );
            }
        }
    }

    /// Everything that is kept of one that is over.
    pub(super) async fn forget_one(&self, one: &Kept) -> Reply<()> {
        let first = began(one);
        let (kept, folder) = (self.as_kept(one, false), self.places.work(&first));
        self.places.only_inside(&kept.home)?;
        // Without its tool, such as after an update that moved it, this has to wait. An account that is
        // paid by use has all of it in Orchard's folder.
        let by_use = self.tools.by_use(&one.account).is_some() || !self.tools.knows(&one.account);
        let adapter = self.tools.adapter(&one.account, "", "", None, None);
        if adapter.is_none() && !by_use {
            let why = self.tools.why_not(&one.account);
            return Err(crate::types::Refusal::new(
                crate::types::Problem::Blocked,
                why.unwrap_or_else(|| "Its tool is not there.".into()),
            ));
        }
        runner(move || {
            if let Some(adapter) = adapter {
                adapter.forget(&kept, &folder)?;
            }
            remove(kept.home)
        })
        .await
    }
}

fn named(who: Option<&String>, more: &str) -> String {
    hash(&format!("{who:?} {more}"))
}

fn as_hash(who: Option<&String>, said: Said) -> Option<String> {
    match said {
        Said::Unknown => None,
        Said::NoMore => who.map(|who| hash(who)),
        Said::Is(more) => Some(named(who, &more)),
    }
}

/// `Some(None)` for a tool that never says it, and `None` if nobody can tell now. An account that `has_mark`
/// has one as soon as its tool answered.
fn known_as(who: Option<&String>, said: Said, has_mark: bool) -> Option<Option<String>> {
    match said {
        Said::Unknown => None,
        Said::NoMore if has_mark && who.is_none() => None,
        said => Some(as_hash(who, said)),
    }
}

fn remove(home: PathBuf) -> orchard_runner::Result<()> {
    match std::fs::symlink_metadata(&home) {
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => orchard_runner::remove(&home),
    }
}

/// The run with which it began.
fn began(one: &Kept) -> Worker {
    Worker {
        space: one.space.clone(),
        phase: one.phase.clone(),
        generation: one.began,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Otherwise a Host that has just started would take that for another person.
    #[test]
    fn a_missing_answer_is_not_the_same_as_a_tool_that_never_says_it() {
        let mark = "mark".to_owned();
        assert_eq!(known_as(None, Said::NoMore, false), Some(None));
        assert_eq!(known_as(None, Said::NoMore, true), None);
        assert!(known_as(Some(&mark), Said::NoMore, true).unwrap().is_some());
        for has_mark in [true, false] {
            assert_eq!(known_as(Some(&mark), Said::Unknown, has_mark), None);
            let said = known_as(None, Said::Is("anna".into()), has_mark).unwrap();
            assert_eq!(said, as_hash(None, Said::Is("anna".into())));
            assert_ne!(said, as_hash(None, Said::Is("ben".into())));
        }
    }

    #[test]
    fn a_new_conversation_gets_an_id_that_tools_take() {
        let (one, other) = (new_id(), new_id());
        assert!(orchard_runner::is_an_id(&one), "{one}");
        assert_ne!(one, other);
    }
}
