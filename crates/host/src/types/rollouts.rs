//! What the page knows of a flag that opens by its schedule. See `docs/decisions/020-rollout.md`.

use serde::{Deserialize, Serialize};

#[cfg(test)]
use super::page;
use super::{Agent, Asks, Id, KeptForPerson, RequestId};

/// The owner's confirmation when no deployment can answer for the change.
pub const RUNS_EVERYWHERE: &str = "It runs everywhere";

words! {
    /// - `waits`: nobody has it yet, and Orchard waits for the change.
    /// - `opens`: some have it, and the time of its step runs.
    /// - `stands`: some have it, and the time of its step does not run.
    /// - `asks`: it stands still until the owner answered `Rollout.asks`.
    /// - `off`: Orchard turns it off, or tries that again.
    /// - `replaced`: another design was approved.
    /// - `left`: the owner moves the flag now.
    /// - `over`: its task was dropped, or an older Orchard came back. If `can` has `leave` then, somebody can
    ///   have the flag, nobody watches it, and the owner did not say how it goes on.
    enum RolloutState { Waits, Opens, Stands, Asks, Off, Done, Replaced, Left, Over, }
    enum StepIs { Over, Now, Next, }
    /// `between` is not good, and not as bad as its limit.
    enum NumberIs { Good, Between, Crossed, Unknown, }
    /// - `go_on`: after a pause.
    /// - `yes`: to `Rollout.asks`.
    /// - `leave`: Orchard does nothing with this flag any more, and it stays as it is.
    enum RolloutDoes { Pause, GoOn, Yes, Off, Leave, }
    /// What the owner wants with a flag that everyone has.
    /// - `take_out`: an agent takes it out of the code.
    /// - `is_live`: the change without the flag runs everywhere where people use it.
    /// - `delete`: at its source, for good.
    enum EndDoes { TakeOut, Keep, IsLive, Delete, }
    /// Whether the change without the flag runs at a place. `taken_back` ran there once.
    enum PlaceIs { Runs, NotYet, TakenBack, Unknown, }
    /// What an agent said of the logs of a step. `reads`: it reads them now.
    enum LogsWere { Reads, Clear, Found, CannotTell, }
}

sent! {
    /// What a design says about one flag that Orchard may not move yet.
    struct RolloutPlan {
        /// As the design names it, or the title of what is linked.
        flag: String,
        steps: Vec<RolloutStep>,
        /// What Orchard does after the owner's yes. `Approval.rollouts` sends it back.
        says: String,
        /// What has to be done first. Orchard gets no right for this flag as long as there is something.
        missing: Vec<String>,
        clean_up: String,
        ;
        /// Stands for what the artifact type of the flag does for it. It is there once nothing is missing, and
        /// `ReadPlan` sends it back.
        shown: String,
        /// Stands for the last right for this flag in the task: how it ended, the pause, the newest step,
        /// who has the flag and whether it has to be off. Without it there was none. `ReadPlan` sends it
        /// back.
        before: String,
        /// What else has to happen after it is off, if that is not enough.
        not_enough: String,
        /// The one of `Task.rollouts` that nobody watches now, and that this yes lets Orchard move again.
        again: Id,
        /// Set if an agent reads a log before each further step, once that log is linked.
        /// `ReadPlan.reader` says which agent.
        logs: PlanLogs,
    }

    struct PlanLogs {
        artifact_id: Id,
        title: String,
        /// Each account, also one that cannot do it.
        agents: Vec<LogAgent>,
    }

    struct LogAgent {
        account_id: Id,
        /// The owner lets its provider of models have the words of this log, see `LetLogsGo`.
        gets_them: bool,
        ;
        /// Why it cannot read them, whatever the owner lets it have.
        why_not: String,
    }

    struct RolloutPlans {
        plans: Vec<RolloutPlan>,
        ;
        /// Why Orchard cannot read the schedule. The design cannot be approved like this.
        wrong: String,
    }

    struct RolloutStep {
        /// Such as "10%".
        share: String,
        /// Such as "2 days".
        lasts: String,
        ;
        is: StepIs,
    }

    /// One flag that Orchard moves, or moved last.
    struct Rollout {
        id: Id,
        artifact_id: Id,
        flag: String,
        state: RolloutState,
        steps: Vec<RolloutStep>,
        /// Why it is where it is, in Orchard's words.
        now: String,
        numbers: Vec<RolloutNumber>,
        /// The newest one first.
        moves: Vec<RolloutMove>,
        clean_up: String,
        /// What the owner agreed to.
        says: String,
        by: String,
        at: String,
        paused: bool,
        /// Stands for this pause, the newest step, who has the flag and whether it has to be off.
        /// `MoveRollout.shown` sends it back.
        shown: String,
        /// What the owner can do with it now.
        can: Vec<RolloutDoes>,
        ;
        /// Who gets it by the last look, such as "10%". Without it nobody can say that now.
        share: String,
        /// Who had it before it was turned off, as long as it is off since.
        was: String,
        /// Since when `now` is so.
        since: String,
        /// A deployment could not be confirmed, also after the last step.
        place_warning: String,
        /// When the place last answered, if it ever did.
        place_read_at: String,
        /// When Orchard does what `now` ends with.
        next_at: String,
        asks: RolloutAsks,
        not_enough: String,
        /// How the flag goes away again. Without it the design keeps it, or its task was done before
        /// Orchard looked after that.
        end: FlagEnd,
        /// Each step needs the owner's tap. A crossed limit turns it off without one.
        kept: KeptForPerson,
        logs: RolloutLogs,
    }

    /// The agent that reads a log before each further step.
    struct RolloutLogs {
        artifact_id: Id,
        title: String,
        account_id: Id,
        /// How many agents started for it, and how many may.
        used: i64,
        most: i64,
        gets_them: bool,
        /// The newest one first.
        readings: Vec<LogReading>,
        ;
        sign_in_notice: String,
        asks: Asks,
    }

    struct LogReading {
        /// Who had the flag, such as "10%".
        share: String,
        says: LogsWere,
        at: String,
        ;
        /// Those of the agent, who read what strangers wrote. Or why there was no answer.
        words: String,
    }

    /// The way of a flag from everyone having it to nobody asking for it.
    struct FlagEnd {
        /// The two last points of its bar.
        out_of_code: StepIs,
        deleted: StepIs,
        /// Why it is where it is, in Orchard's words.
        now: String,
        /// It waits for the owner.
        asks: bool,
        /// Something is wrong that does not pass by itself.
        wrong: bool,
        /// The owner keeps the flag.
        kept: bool,
        /// Nothing is left to do.
        over: bool,
        /// What the owner can do with it now.
        can: Vec<EndDoes>,
        /// Stands for everything that taking out, confirming live or deleting rests on.
        shown: String,
        /// The flag and its uses, for keeping it.
        keep_shown: String,
        /// Where the change without the flag has to run, once it is merged.
        places: Vec<EndPlace>,
        ;
        /// Until when the design leaves it there.
        until: String,
        /// When it was over.
        at: String,
        /// What an agent is told that takes it out. It is there if the owner can do that now.
        tells: String,
        /// Whether somebody still reads it. It is there once the change is merged.
        reads: String,
        /// The first files of the newest base branch that have its name. Without it nobody could look.
        names: Vec<String>,
        /// It is there if the owner can delete the flag now.
        delete: DeleteFlag,
    }

    struct EndPlace {
        artifact_id: Id,
        title: String,
        is: PlaceIs,
        /// What its source says, or why nobody knows it.
        says: String,
    }

    /// What deleting does, in the words of its artifact type.
    struct DeleteFlag {
        title: String,
        changes: String,
        protects: String,
        ;
        risk: String,
    }

    struct RolloutAsks {
        /// `MoveRollout.asks` sends it back.
        id: String,
        ;
        /// What the tap with a yes says. Without it only the owner can bring it back, at the flag itself.
        yes: String,
    }

    struct RolloutNumber {
        artifact_id: Id,
        title: String,
        /// Such as "good up to 0.1, off from 0.2".
        limits: String,
        ;
        /// Without it nobody has the flag, so nothing is measured.
        is: NumberIs,
        /// The worst one that was read last, and how much was measured for it.
        value: String,
    }

    struct RolloutMove {
        action_id: Id,
        /// Such as "10% → 50%".
        says: String,
        at: String,
        /// Orchard saw it at the flag.
        seen: bool,
        ;
        /// What came of it if nobody saw it, or why it was turned off.
        why: String,
    }
}

received! {
    /// One flag of a design, as the owner read it before the yes: `RolloutPlan.says`, `.shown` and
    /// `.before`.
    struct ReadPlan {
        says: String,
        shown: String,
        before: Option<String>,
        /// Who reads the logs, if the plan has `logs`.
        reader: Option<Agent>,
    }

    /// Whether the provider of models of this account gets the words of this log. The yes counts for every
    /// flag of the project until it is taken back, and an agent that reads it now is stopped with that.
    struct LetLogsGo {
        request_id: RequestId,
        artifact_id: Id,
        account_id: Id,
        yes: bool,
    }

    /// For a design that is approved already. `Approval.rollouts` does it with the approval.
    struct LetMove {
        request_id: RequestId,
        /// Both of the approval on screen. It has to be the one of the newest version.
        publication: i64,
        revision: i64,
        /// Each flag of the design, in that order.
        rollouts: Vec<ReadPlan>,
    }

    /// One tap for exactly this flag as it was on screen.
    struct EndFlag {
        request_id: RequestId,
        does: EndDoes,
        /// `FlagEnd.keepShown` for keeping it, otherwise `FlagEnd.shown`.
        shown: String,
        /// Why the flag stays, for `keep` only.
        why: Option<String>,
    }

    struct MoveRollout {
        request_id: RequestId,
        does: RolloutDoes,
        /// `Rollout.asks.id` on screen, for a yes.
        asks: Option<String>,
        /// `Rollout.shown`, for each but `pause` and `off`, which count from an old page as well.
        shown: Option<String>,
    }
}

#[cfg(test)]
pub(super) fn written(cfg: &ts_rs::Config) -> Vec<page::Declared> {
    [words(cfg), sent(cfg), received(cfg)].concat()
}
