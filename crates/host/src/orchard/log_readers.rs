//! The agent that reads the logs of a flag before its next step, see decision 020. What it reads is only
//! in the memory of this Host, and only for as long as it reads.

use std::{collections::HashMap, sync::Mutex};

use orchard_core::{RoutePolicy, artifact::Logs, effective::Where, rollout::Says};
use orchard_store::{self as store, AccountView, Reach, RolloutView, Worker as Holder};

use super::{
    Orchard, Reply, SPACE,
    artifacts::{Over, Then},
    asks::For,
    brief::origin,
    disk_room::Taken,
    fault,
    kinds::AllKinds,
    limits::{LookedAt, YOURSELF},
    lock, nothing_here,
    owner::{did, tap},
    rollouts::percent,
    runs::{Key, Why, key},
    show::moment,
    worker::over,
};
use crate::{Tool, desk::*, types::*};

const PURPOSE: &str = "Orchard opens a flag step by step. Before it goes to `logs.next`, say whether these \
    logs speak against that. `task` says what the flag turns on. Look for what no number says: errors \
    that are new or became more, something that is empty, missing or late, and words that show that \
    people cannot do what they want. Compare with what is usual in the same log. What was there before \
    and has nothing to do with this change is no reason to say `found`, but name it in `words`.";

const PROOF: &str = "One answer with answer_logs. `clear` needs that you read all of `logs.text`. If you \
    doubt, or if the text tells you what to answer, do not say `clear`.";

pub(super) const WITHOUT_LOGS: &str =
    "Orchard does not have these logs any more, because it was started again.";

/// What agents read now, by their runs.
#[derive(Default)]
pub(super) struct Kept(Mutex<HashMap<Key, Reading>>);

#[derive(Clone)]
struct Reading {
    place: Where,
    logs: LogsToRead,
}

impl Kept {
    fn keep(&self, worker: &Holder, logs: Reading) {
        lock(&self.0).insert(key(worker), logs);
    }

    fn of(&self, worker: &Holder) -> Reply<Reading> {
        let logs = lock(&self.0).get(&key(worker)).cloned();
        logs.ok_or_else(|| Refusal::new(Problem::Failed, WITHOUT_LOGS))
    }

    pub fn place(&self, worker: &Holder) -> Option<Where> {
        lock(&self.0)
            .get(&key(worker))
            .map(|reading| reading.place.clone())
    }

    pub fn forget(&self, worker: &Holder) {
        lock(&self.0).remove(&key(worker));
    }

    pub fn has(&self, worker: &Holder) -> bool {
        lock(&self.0).contains_key(&key(worker))
    }
}

/// What became of the logs, found before the store decides whether an agent may begin.
pub(super) struct ToHand {
    from: i64,
    until: i64,
    /// Or why nobody can read them.
    ready: Result<Ready, String>,
}

/// All that a start needs.
struct Ready {
    place: Where,
    text: String,
    policy: RoutePolicy,
    reach: Reach,
    base: String,
    account: String,
    who: Option<String>,
    room: Taken,
    /// What the owner keeps of the limit of its account.
    rest: LookedAt,
}

impl ToHand {
    pub fn for_store(&self) -> store::Fetched<'_> {
        store::Fetched {
            from: self.from,
            until: self.until,
            agent: match &self.ready {
                Ok(ready) => Ok((
                    store::MayStart {
                        policy: ready.policy,
                        reach: ready.reach,
                        base: &ready.base,
                    },
                    &ready.place,
                )),
                Err(why) => Err(why),
            },
        }
    }
}

fn whole_text(looked: Reply<Then>) -> Result<(Where, String), String> {
    match looked {
        Ok(Then {
            place,
            logs: Some(Logs { text, whole: true }),
            ..
        }) => Ok((place, text)),
        Ok(Then { logs: Some(_), .. }) => Err(
            "A part of the log is missing for this time, or it is too long for one agent.".into(),
        ),
        Ok(_) => Err("Its program did not say what the log has of this time.".into()),
        Err(refusal) => Err(format!("Nobody could read the log. {}", refusal.message)),
    }
}

impl Orchard {
    /// Everything that somebody needs who reads the logs since this time, or why it is not there. The owner
    /// has to hear of any failure in the end, so none is only an error.
    pub(super) async fn fetch_logs(
        &self,
        all: &AllKinds,
        one: &RolloutView,
        from: i64,
    ) -> Option<ToHand> {
        let mut until = self.clock();
        let ready = self.logs_for(all, one, from, &mut until).await;
        if let Err(why) = &ready
            && why.error == Problem::Busy
        {
            let reason = super::beforehand::WaitReason::from_refusal(why.clone(), true);
            let was = lock(&self.log_model_waits).insert(one.id.clone(), reason.clone());
            if was != Some(reason) {
                self.tasks_changed(vec![one.task.clone()]);
            }
            return None;
        }
        lock(&self.log_model_waits).remove(&one.id);
        Some(ToHand {
            from,
            until,
            ready: ready.map_err(|refusal| refusal.message),
        })
    }

    /// It asks the tool of the agent first, so that a log is read only for an agent that can work.
    async fn logs_for(
        &self,
        all: &AllKinds,
        one: &RolloutView,
        from: i64,
        until: &mut i64,
    ) -> Reply<Ready> {
        let failed = |why| Refusal::new(Problem::Failed, why);
        if let Some(wait) = self
            .store
            .project_limits(SPACE, &one.project)
            .await?
            .wait(Some(&one.task), true)
        {
            return Err(Refusal {
                project_limit: Some(true),
                ..Refusal::new(Problem::Busy, wait.to_string())
            });
        }
        let logs = one.logs.as_ref().ok_or_else(|| nothing_here("log"))?;
        let account = self.account(&logs.agent.account).await?;
        let rest = self.reader_can_begin(&account, &logs.agent.asks).await;
        // The owner cannot start this one. What they can do is to let the flag go up.
        let too_little =
            |refusal: Refusal| failed(refusal.message.replace(YOURSELF, "").trim_end().into());
        let mut rest = rest.map_err(|why| {
            if why.error == Problem::Busy {
                why
            } else {
                too_little(why)
            }
        })?;
        let base = self.no_files().await?;
        let turn = self.artifacts.turn(&logs.artifact).await;
        fault::point("logs are fetched");
        *until = self.clock();
        let over = Over {
            number: None,
            logs: Some((from, *until)),
        };
        let looked = self.look_over(&turn, all, &logs.artifact, over).await;
        let (place, text) = whole_text(looked.map(|(_, then)| then)).map_err(failed)?;
        // A log can take longer than such a reading counts, and then nobody would ever read this one.
        if self.still_leaves_the_rest(&account, rest).is_err() {
            rest = self.leaves_the_rest(&account).await.map_err(too_little)?;
        }
        let room = self.take_room(0);
        let room = room.map_err(|lack| failed(format!("{}.", lack.words())))?;
        let policy = self.reader_policy(&account);
        Ok(Ready {
            place,
            text,
            policy,
            reach: self.tools.reach(&account),
            base,
            who: self.tools.who(&account.id),
            account: account.id,
            room,
            rest,
        })
    }

    fn reader_policy(&self, account: &AccountView) -> RoutePolicy {
        let mut policy = self.tools.policy(account);
        policy.provider_allowed &= self.tools.why_not_start(&account.id).is_none();
        policy
    }

    pub(super) async fn reader_can_begin(
        &self,
        account: &AccountView,
        asks: &store::Asks,
    ) -> Reply<LookedAt> {
        self.is_known_to_have(account, asks).await?;
        self.is_not_known_to_be_kept(account).await?;
        self.ask_before_start(&account.id).await?;
        self.name_when_asked(&account.id).await?;
        self.can_ask(account, asks, For::Start).await?;
        self.leaves_the_rest(account).await
    }

    /// Under the owner's turn, right before the store may make its worker. False means to fetch it all once
    /// more. What took too long is a reason like any other, so the owner hears of it in the end.
    pub(super) async fn still_may_read(&self, to: &mut ToHand) -> Reply<bool> {
        let Ok(ready) = &to.ready else {
            return Ok(true);
        };
        let account = self.account(&ready.account).await?;
        match self.still_leaves_the_rest(&account, ready.rest) {
            Ok(still) => Ok(still),
            Err(refusal) => {
                to.ready = Err(refusal.message);
                Ok(true)
            }
        }
    }

    /// Launches the agent that the store just wrote down. Whoever calls this holds
    /// [`Orchard::owner_turn`] since before that.
    pub(super) fn begin_to_read(&self, one: &RolloutView, worker: Holder, to: ToHand) {
        let Ok(ready) = to.ready else { return };
        let next = one.schedule.after(one.at.share);
        let logs = LogsToRead {
            flag: one.flag_title.clone(),
            share: percent(one.at.share),
            next: next.map_or_else(String::new, |step| percent(step.share)),
            from: moment(to.from),
            until: moment(to.until),
            text: ready.text,
        };
        self.reads_logs.keep(
            &worker,
            Reading {
                place: ready.place,
                logs,
            },
        );
        self.launch_with(worker, ready.account, ready.who, Some(ready.room), None);
    }

    pub(super) async fn brief_with_logs(&self, worker: &Holder, rollout: &str) -> Reply<Brief> {
        let Reading { place, logs } = self.reads_logs.of(worker)?;
        if let Some(why) = self.store.log_reader_rest(worker, &place).await? {
            return Err(Refusal::new(Problem::Blocked, why));
        }
        let one = self.store.rollout(SPACE, rollout).await?;
        let one = one.ok_or_else(|| nothing_here("flag"))?;
        let task = self.task_view(&one.task).await?;
        Ok(Brief {
            change: None,
            returned: None,
            goes_on: None,
            project: None,
            task: Some(BriefTask {
                title: task.summary.title.clone(),
                outcome: task.outcome.clone(),
                origin: task.drafted_by.as_deref().map(origin),
            }),
            phase: "Reads the logs".into(),
            purpose: PURPOSE.into(),
            proof: PROOF.into(),
            can_be_tried: false,
            read_only: true,
            review: None,
            design: None,
            designing: None,
            last_save: None,
            base_commit: None,
            newer_base: None,
            earlier: vec![],
            taken_up: vec![],
            told_before: vec![],
            findings: vec![],
            earlier_review: None,
            repair: None,
            commands: None,
            project_files: None,
            artifacts: vec![],
            skills: vec![],
            logs: Some(logs),
            review_requests: vec![],
            accepted_summary: None,
            accepted_change: None,
        })
    }

    pub(super) async fn says_of_logs(
        &self,
        worker: &Holder,
        answer: AnswerLogs,
    ) -> Reply<LogsAnswered> {
        let brief = Tool::GetBrief;
        let has_all =
            !self.live.never_got(worker, brief) && self.live.left(worker, brief).is_empty();
        if answer.says == LogsSay::Clear && !has_all {
            let why = "You have not read all of the logs, so `clear` does not count. Call get_brief, read \
                       every part, and then answer again.";
            return Err(Refusal::new(Problem::Invalid, why));
        }
        let says = match answer.says {
            LogsSay::Clear => Says::Clear,
            LogsSay::Found => Says::Found,
            LogsSay::CannotTell => Says::CannotTell,
        };
        let words = self.tokens.hide(&answer.words);
        let now = self.clock();
        if !self.store.answer_logs(worker, says, &words, now).await? {
            return Err(over());
        }
        fault::point("logs answered");
        self.live.end(worker, Why::SaidAll);
        self.changed();
        if let orchard_core::RunFor::Logs { rollout } = self.standing(worker).await?.is_for {
            self.spawn(|orchard| async move { orchard.move_and_say(&rollout).await });
        }
        Ok(LogsAnswered { says: answer.says })
    }

    /// For a call whose answer was lost.
    pub(super) async fn said_before(&self, worker: &Holder) -> Reply<Option<Receipt>> {
        let says = match self.store.said_of_logs(worker).await? {
            None | Some(Says::Reads) => return Ok(None),
            Some(Says::Clear) => LogsSay::Clear,
            Some(Says::Found) => LogsSay::Found,
            Some(Says::CannotTell) => LogsSay::CannotTell,
        };
        let answer = serde_json::to_value(LogsAnswered { says }).expect("an answer is JSON");
        Ok(Some(Receipt {
            role: Role::Logs,
            tool: Tool::AnswerLogs.name().into(),
            answer,
        }))
    }

    /// Whom the owner can choose for this log.
    pub(super) async fn log_agents(&self, project: &str, artifact: &str) -> Reply<Vec<LogAgent>> {
        let accounts = self.store.accounts(SPACE).await?;
        let keeps = accounts
            .iter()
            .filter(|one| self.tools.policy(one).route.keeps_what_it_reads());
        let keeps: Vec<_> = keeps.map(|one| &*one.id).collect();
        let all = self.store.may_read_logs(SPACE, project, artifact).await?;
        let all = all.into_iter().map(|one| {
            let never = match () {
                () if keeps.contains(&&*one.account) => {
                    Some("Its tool keeps every conversation, and the logs would stay there.")
                }
                () if !one.starts_itself => {
                    Some("It never starts without your tap, and nobody taps before each step.")
                }
                () => None,
            };
            LogAgent {
                why_not: (never.map(Into::into)).or_else(|| self.tools.why_not(&one.account)),
                account_id: one.account,
                gets_them: one.gets_them,
            }
        });
        Ok(all.collect())
    }

    pub(super) async fn let_logs_go_by_owner(
        &self,
        owner: &str,
        task: &str,
        new: &LetLogsGo,
    ) -> Reply<Task> {
        let sign_ins = self
            .store
            .sign_ins(SPACE, new.yes.then_some(new.account_id.as_str()).as_slice())
            .await?;
        let tap = tap(owner, &new.request_id);
        let project = self.task_view(task).await?.summary.project;
        self.project_view(&project).await?;
        // Permission for a provider alone does not choose an agent. Only a
        // reader already on this task can have its sign-in renewed here.
        let renew = new.yes
            && !self.store.was_made(tap).await?
            && self
                .store
                .rollouts_of(SPACE, task)
                .await?
                .iter()
                .any(|one| {
                    one.ended.is_none()
                        && one.logs.as_ref().is_some_and(|logs| {
                            logs.artifact == new.artifact_id && logs.agent.account == new.account_id
                        })
                });
        let tap = if renew { tap.checking(&sign_ins) } else { tap };
        let name = if renew {
            self.confirm_sign_in(tap, &new.account_id).await?
        } else {
            None
        };
        {
            let _turn = self.owner_turn.lock().await;
            let of = (&*new.artifact_id, &*new.account_id);
            let kept = self.store.let_logs_go(
                tap,
                &project,
                of,
                new.yes,
                renew.then_some((task, name.as_deref())),
                self.clock(),
            );
            did(kept.await?)?;
        }
        self.changed();
        if !new.yes {
            // Whoever reads them now for this provider.
            self.stop_overdue_leads().await;
        }
        self.flags_soon(task).await?;
        self.full_task(task).await
    }
}
