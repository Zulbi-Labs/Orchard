use std::collections::BTreeSet;

use orchard_core::{
    delivery::{DECISION, DESIGN, INTERPRETATION, NOTE},
    phase::Status,
    request_checks::Stands,
    review::{Misfit, Word, may_end},
};
use serde::{Deserialize, Serialize};
use sqlx::{Result, Row, SqliteConnection};

use crate::{
    Store,
    beforehand::add_answer,
    board::{New, settle, tick},
    briefs::{open_reviews, sees_reviewed},
    checks::{CheckState, required_checks},
    commands::{Refusal, Tap, Tapped, Touches},
    draft_rights,
    events::HostEvent,
    findings::{self, FindingAnswer, Sends, With},
    initiatives::open_for,
    interrupts::{Interrupting, give},
    left_out::{OPENED, back_to_earlier, ends},
    pauses::For,
    read::HowToTry,
    request_checks,
    requests::GoesOn,
    reviews::is_of_pull_request,
    runs::{Ending, close_run},
    tasks::tell_design,
    values::{PhaseFacts, json, new_id},
    who_accepts::in_force,
    workers::{Progress, Saving, Worker, ended_with, is_active, save_in},
};

#[derive(Debug, PartialEq, Eq)]
pub enum Finished {
    /// It waits for the owner. The phase is not done.
    Proposed(String),
    /// This worker proposed exactly this before, and its run has ended.
    Already(String),
    /// Nothing was saved or proposed.
    NotSaved(Progress),
    /// The same, because a review has to end with a word that fits, and nothing else may have one.
    Misfit(Misfit),
    /// The same, because only a review can have a list of findings.
    NoList,
    /// The same, because this answer, counted from 0, names no finding that the owner sent to this phase,
    /// or one that another answer names too.
    NoSuchFinding(usize),
    /// The same, because an agent that designs has not written a design yet.
    NoDesign,
}

/// One thing that a review found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub weight: Weight,
    /// The file and the line, in the reviewed commit.
    pub place: Option<(String, Option<u64>)>,
    pub text: String,
    pub evidence: String,
}

/// The heaviest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weight {
    Blocks,
    Matters,
    /// It can stay, also beside the word `clear`.
    Small,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Accept {
        /// The owner saw that a check failed, is missing or still runs.
        despite_checks: bool,
    },
    /// Accept this result but leave publication to an explicit later tap.
    OnlyAccept { despite_checks: bool },
    /// Needs a note, which goes to the phase.
    SendBack,
}

/// A required check with its state and attempt. Several of them come in any order.
pub type CheckShown = (String, CheckState, i64);

/// The owner's decision, with the result that was on screen.
#[derive(Clone, Copy, Debug)]
pub struct Decide<'a> {
    pub result: &'a str,
    pub commit: &'a str,
    pub publication: i64,
    pub checks: &'a [CheckShown],
    /// Evidence for the final question even when the owner decides first.
    pub touched: Option<&'a orchard_core::touched::Touched>,
    pub verdict: Verdict,
    pub note: &'a str,
}

/// Whoever gets the owner's words, as it was on screen. The same words can mean something else to
/// the next worker, so they are for this one only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Receiver<'a> {
    /// The newest worker's, or 0.
    pub generation: i64,
    pub working: bool,
    /// The result that nobody decided yet, if the phase has one. The words make it outdated.
    pub outdates: Option<&'a str>,
}

impl Receiver<'_> {
    pub(crate) async fn is_there(
        &self,
        tx: &mut SqliteConnection,
        space: &str,
        phase: &str,
    ) -> Result<bool> {
        let facts = PhaseFacts::read(tx, space, phase).await?;
        let now = facts.map(|facts| (facts.generation, facts.status == Status::Working));
        let outdates = undecided(tx, space, phase).await?;
        Ok(now == Some((self.generation, self.working)) && outdates.as_deref() == self.outdates)
    }
}

/// What reopening discards of the later phases, as it was on screen. All in any order.
#[derive(Clone, Copy, Debug, Default)]
pub struct Undoes<'a> {
    /// The current approval, for which the next worker redoes the phase.
    pub publication: i64,
    /// The accepted results.
    pub results: &'a [String],
    /// The open questions, each with its version.
    pub closes: &'a [(String, i64)],
    /// The newest save of each phase that has one, by its number. A result that nobody decided
    /// comes with a save of its own.
    pub saves: &'a [(String, i64)],
    /// The completed initiative that it opens again, with its version.
    pub opens: Option<(&'a str, i64)>,
    /// What the owner went on without, see [`crate::LeftOut`]. It ends with this.
    pub left_out: Option<&'a str>,
    /// The newest design, and the result of the review that they read of it. Only for a step that designs.
    pub design: Option<(i64, Option<&'a str>)>,
}

/// What a worker claims about its last save.
#[derive(Clone, Copy, Debug, Default)]
pub struct NewEvidence<'a> {
    pub claim: &'a str,
    pub method: &'a str,
    pub observed: &'a str,
    /// The case of the design that it is about, in the design's words.
    pub point: Option<&'a str>,
    /// How to draw its table, as JSON.
    pub chart: Option<&'a str>,
    pub file: Option<&'a FileShown>,
    /// The same thing before the change.
    pub before: Option<&'a FileShown>,
}

impl<'a> NewEvidence<'a> {
    /// Without anything to look at.
    pub fn said(claim: &'a str, method: &'a str, observed: &'a str) -> Self {
        Self {
            claim,
            method,
            observed,
            ..Self::default()
        }
    }

    fn files(&self) -> impl Iterator<Item = (bool, &'a FileShown)> {
        let shown = self.file.map(|file| (false, file));
        shown
            .into_iter()
            .chain(self.before.map(|file| (true, file)))
    }
}

/// A file that evidence shows. The Host keeps its bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileShown {
    /// Where it was in the worker's folder.
    pub name: String,
    /// The Host's word for what the bytes are.
    pub format: String,
    pub hash: String,
    pub size: i64,
    /// In pixels, only of a picture.
    pub width: Option<i64>,
    pub height: Option<i64>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Attached {
    Done,
    /// The same claim of this save shows something else. What the owner may have seen stays.
    ShowsAnother,
    /// The files of this run are as large as they may be together.
    TooLarge,
    /// Save first. Evidence belongs to exact files, and those of an earlier attempt do not count.
    NothingSaved,
    /// This save has as much as it can hold.
    TooMany,
    WrongRole,
    Fenced,
}

/// The most evidence on one save. More than anyone reads, and it has to have an end.
pub const MOST_EVIDENCE: i64 = 50;

/// The most that the files of one run may hold together. They stay for good.
pub const MOST_SHOWN: i64 = 200 * 1024 * 1024;

impl Store {
    /// A worker saves its work and proposes it as the phase's result. Its run ends with that.
    /// `review` is the word that a review has to end with.
    pub async fn finish(
        &self,
        worker: &Worker,
        saving: Saving<'_>,
        summary: &str,
        gaps: &[String],
        review: Option<Word>,
    ) -> Result<Finished> {
        (self.finish_review(worker, saving, summary, gaps, review, None, &[], None, &[])).await
    }

    /// The same, with what a review found, with the parts of the change that it says are outside the
    /// approved design, or `None` if it did not say, with how the owner could try the result if their project does
    /// not say it yet, and with what became of the findings that the owner sent to this phase.
    #[allow(clippy::too_many_arguments)]
    pub async fn finish_review(
        &self,
        worker: &Worker,
        saving: Saving<'_>,
        summary: &str,
        gaps: &[String],
        review: Option<Word>,
        outside: Option<&[String]>,
        findings: &[Finding],
        how_to_try: Option<&HowToTry>,
        answered: &[FindingAnswer],
    ) -> Result<Finished> {
        let Worker {
            space,
            phase,
            generation,
        } = worker;
        let heavy = findings.iter().filter(|one| one.weight != Weight::Small);
        let open = gaps.len() + heavy.count();
        let (gaps, listed) = (json(gaps), json(findings));
        let outside = outside.map(json);
        let how_to_try = how_to_try.map(HowToTry::kept);
        let mut tx = self.write().await?;
        let before: Option<String> = sqlx::query_scalar(
            "SELECT id FROM results WHERE space=? AND phase=? AND generation=?
            AND summary=? AND gaps=? AND review IS ? AND outside IS ? AND findings=?
            AND how_to_try IS ?",
        )
        .bind(space)
        .bind(phase)
        .bind(generation)
        .bind(summary)
        .bind(&gaps)
        .bind(review.map(Word::name))
        .bind(&outside)
        .bind(&listed)
        .bind(&how_to_try)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(id) = before
            && ended_with(&mut tx, worker, saving).await?
        {
            return Ok(Finished::Already(id));
        }
        let facts = PhaseFacts::read(&mut tx, space, phase).await?;
        let task = facts.as_ref().and_then(|facts| facts.is_for.task());
        let Some((facts, task)) = facts.as_ref().zip(task) else {
            return Ok(Finished::NotSaved(Progress::WrongRole));
        };
        // One that was written for a brief that counts no more is none.
        let (is_review, changes, designs, has_design): (bool, bool, bool, bool) = sqlx::query_as(
            "SELECT p.review, p.read_only=0, p.designs, EXISTS (SELECT 1 FROM design_versions d
                WHERE d.space=p.space AND d.phase=p.id AND d.generation>p.redo_after)
            FROM phases p WHERE p.space=? AND p.id=?",
        )
        .bind(space)
        .bind(phase)
        .fetch_one(&mut *tx)
        .await?;
        let of_others = is_of_pull_request(&mut tx, space, task).await?;
        let has_list = is_review || of_others;
        if !findings.is_empty() && !has_list {
            return Ok(Finished::NoList);
        }
        if let Err(misfit) = may_end(is_review, review, open) {
            return Ok(Finished::Misfit(misfit));
        }
        if outside.is_some() && (!is_review || designs || of_others) {
            return Ok(Finished::Misfit(Misfit::NoScope));
        }
        if designs && !is_review && !has_design {
            return Ok(Finished::NoDesign);
        }
        let unknown = match changes {
            true => findings::unknown(&mut tx, (space, task), Some(phase), answered).await?,
            false => (!answered.is_empty()).then_some(0),
        };
        if let Some(at) = unknown {
            return Ok(Finished::NoSuchFinding(at));
        }
        let progress = save_in(&mut tx, worker, saving).await?;
        let Progress::Saved(save) = progress else {
            return Ok(Finished::NotSaved(progress));
        };
        if has_unread(&mut tx, space, phase).await? {
            return Ok(Finished::NotSaved(Progress::Unread));
        }
        let id = new_id(&mut tx, "r").await?;
        sqlx::query(
            "INSERT INTO results(space,id,phase,generation,save,files,publication,summary,gaps,
            review,outside,findings,how_to_try) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)",
        )
        .bind(space)
        .bind(&id)
        .bind(phase)
        .bind(generation)
        .bind(save)
        .bind(saving.files)
        .bind(facts.publication)
        .bind(summary)
        .bind(&gaps)
        .bind(review.map(Word::name))
        .bind(&outside)
        .bind(&listed)
        .bind(&how_to_try)
        .execute(&mut *tx)
        .await?;
        findings::answer(&mut tx, (space, task), With::Change(&id), answered).await?;
        if designs {
            // Nobody accepts it, because only the owner's yes to a design ends this phase.
            sqlx::query(
                "UPDATE results SET decision='accepted', decided_by='orchard',
                decided_at=strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE space=? AND id=?",
            )
            .bind(space)
            .bind(&id)
            .execute(&mut *tx)
            .await?;
        }
        close_run(&mut tx, worker, Ending::Finished).await?;
        if designs && is_review {
            open_reviews(&mut tx, space, task).await?;
        }
        tx.commit().await?;
        Ok(Finished::Proposed(id))
    }

    /// The owner accepts exactly this commit for the current approval, or sends it back. Only
    /// an accepted result makes a phase done. This starts nothing.
    pub async fn decide(&self, tap: Tap<'_>, decide: Decide<'_>) -> Result<Tapped<()>> {
        self.decided(tap, decide, Sends::default(), None, None, |_| {
            std::future::ready(true)
        })
        .await
    }

    /// Keep the owner's publication choice with this acceptance. Only a revalidated owner
    /// send consumes it, even if Orchard closes between the two writes.
    pub async fn accept_for_sending(
        &self,
        tap: Tap<'_>,
        decide: Decide<'_>,
        choice: &str,
    ) -> Result<Tapped<()>> {
        if !matches!(decide.verdict, Verdict::Accept { .. }) {
            return Ok(Refusal::Outdated.into());
        }
        self.decided(tap, decide, Sends::default(), Some(choice), None, |_| {
            std::future::ready(true)
        })
        .await
    }

    /// The owner sends it back, and the phase goes on once, as after
    /// [`Store::answer_and_go_on`].
    pub async fn send_back_and_go_on(
        &self,
        tap: Tap<'_>,
        decide: Decide<'_>,
        goes_on: GoesOn<'_>,
    ) -> Result<Tapped<()>> {
        let sends = Sends {
            goes_on: Some(goes_on),
            ..Sends::default()
        };
        self.decided(tap, decide, sends, None, None, |_| std::future::ready(true))
            .await
    }

    /// The same, with what they chose for the findings of the review of this change.
    pub async fn send_back_with(
        &self,
        tap: Tap<'_>,
        decide: Decide<'_>,
        sends: Sends<'_>,
    ) -> Result<Tapped<()>> {
        self.decided(tap, decide, sends, None, None, |_| std::future::ready(true))
            .await
    }

    /// Compare the Host's prediction under the same writer lock as the acceptance.
    /// The Host may read the committed before-image here. Nothing has been written yet.
    pub async fn decide_after<F: Future<Output = bool>>(
        &self,
        tap: Tap<'_>,
        decide: Decide<'_>,
        pending: Option<&str>,
        effects: &str,
        agrees: impl FnOnce(Option<crate::ToCreate>) -> F,
    ) -> Result<Tapped<()>> {
        if pending.is_some() && !matches!(decide.verdict, Verdict::Accept { .. }) {
            return Ok(Refusal::Outdated.into());
        }
        self.decided(
            tap,
            decide,
            Sends::default(),
            pending,
            Some(effects),
            agrees,
        )
        .await
    }

    async fn decided<F: Future<Output = bool>>(
        &self,
        tap: Tap<'_>,
        decide: Decide<'_>,
        sends: Sends<'_>,
        pending: Option<&str>,
        effects: Option<&str>,
        agrees: impl FnOnce(Option<crate::ToCreate>) -> F,
    ) -> Result<Tapped<()>> {
        let space = tap.space;
        let note = decide.note.trim();
        let (decision, despite_checks, only_accept) = match decide.verdict {
            Verdict::Accept { despite_checks } => ("accepted", despite_checks, false),
            Verdict::OnlyAccept { despite_checks } => ("accepted", despite_checks, true),
            Verdict::SendBack => ("sent_back", false, false),
        };
        let mut shown = decide.checks.to_vec();
        shown.sort();
        let named: Vec<_> = shown
            .iter()
            .map(|(n, state, run)| (n, state.name(), run))
            .collect();
        let command = if only_accept { "only accept" } else { "decide" };
        let what = json(&(
            (command, decide.result, decide.commit, decide.publication),
            (decision, despite_checks, note, named),
        ));
        let what = sends.told(what);
        let what = match effects {
            None | Some("[]") => what,
            Some(list) => json(&(what, list)),
        };
        let goes_on = sends.goes_on;
        let mut tx = self.write().await?;
        if let Some(earlier) = tap
            .earlier(&mut tx, &what, Touches::Result(decide.result))
            .await?
        {
            if matches!(earlier, crate::commands::Earlier::Same(_)) {
                let different: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM result_decisions WHERE space=? AND result=?
                        AND pending_send IS NOT NULL AND pending_send IS NOT ?)",
                )
                .bind(space)
                .bind(decide.result)
                .bind(pending)
                .fetch_one(&mut *tx)
                .await?;
                if different {
                    return Ok(Refusal::Conflict.into());
                }
            }
            return Ok(earlier.into());
        }
        let Some(found) = Proposal::read(&mut tx, space, decide.result).await? else {
            return Ok(Refusal::Missing.into());
        };
        let facts = &found.facts;
        let current = facts.status == Status::Result
            && found.waits(decide.commit)
            && found.publication == decide.publication;
        let mut checks = required_checks(&mut tx, space, &found.phase, decide.commit).await?;
        checks.sort();
        if !current || checks != shown {
            return Ok(Refusal::Outdated.into());
        }
        if decide.verdict == Verdict::SendBack && note.is_empty() {
            return Ok(Refusal::NoteNeeded.into());
        }
        let accepted = decide.verdict != Verdict::SendBack;
        if accepted
            && effects.is_none()
            && crate::behind::needs_owner(&mut tx, space, &found.phase).await?
        {
            return Ok(Refusal::EffectsChanged.into());
        }
        if accepted && effects.is_some() {
            let due =
                crate::wishes::due(&mut tx, space, Some(found.task()), Some(decide.result)).await?;
            if !agrees(due.into_iter().last()).await {
                return Ok(Refusal::EffectsChanged.into());
            }
        }
        let last = found.generation;
        if let Some(on) = goes_on {
            let of = (found.task(), &*found.phase);
            let seen = on.is_as_shown(&mut tx, space, of, found.publication, last);
            if accepted || !seen.await? {
                return Ok(Refusal::Outdated.into());
            }
        }
        if sends.findings.is_some() || !sends.others.is_empty() || sends.round.is_some() {
            let to = (found.task(), &*found.phase, decide.result);
            if accepted || !findings::choose(&mut tx, space, to, sends).await? {
                return Ok(Refusal::Outdated.into());
            }
        }
        let passed = checks
            .iter()
            .all(|(_, state, _)| *state == CheckState::Pass);
        if accepted && !passed && !despite_checks {
            return Ok(Refusal::ChecksNotPassed.into());
        }
        let setting = in_force(&mut tx, space, &found.phase).await?;
        let decided = Decided {
            verdict: decision,
            by: tap.owner,
            note,
            despite_checks: accepted && !passed,
            only_accept,
            role: "owner",
            permission: "own_tap",
            setting: setting.map(|one| one.number),
            beforehand: None,
            generation: None,
            reason: "",
        };
        found
            .decide(&mut tx, space, decide.result, &decided)
            .await?;
        if accepted && decide.touched.is_some() || pending.is_some() {
            sqlx::query("UPDATE result_decisions SET owner_files=?,pending_send=? WHERE space=? AND result=?")
                .bind(decide.touched.filter(|_| accepted).map(crate::lead_accepts::kept))
                .bind(pending)
                .bind(space)
                .bind(decide.result)
                .execute(&mut *tx)
                .await?;
        }
        if only_accept
            && crate::lines::of_task(&mut tx, space, found.task())
                .await?
                .len()
                < 2
        {
            draft_rights::end(&mut tx, (space, found.task()), tap.owner).await?;
        }
        if !accepted {
            tell_note(
                &mut tx,
                tap,
                &found.phase,
                facts.publication,
                (note, decide.result),
            )
            .await?;
        }
        if let Some(on) = goes_on {
            add_answer(&mut tx, tap, decide.result, &found.phase, last, on.without).await?;
        }
        tap.record(&mut tx, &what, decide.result, facts.is_for.project())
            .await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// Whether the owner could still decide this result, for exactly this commit. An open question
    /// beside it only comes first.
    pub async fn waits_for_owner(&self, space: &str, result: &str, commit: &str) -> Result<bool> {
        let mut tx = self.0.begin().await?;
        if Touches::Result(result)
            .refused(&mut tx, space)
            .await?
            .is_some()
        {
            return Ok(false);
        }
        let found = Proposal::read(&mut tx, space, result).await?;
        Ok(found.is_some_and(|found| found.waits(commit)))
    }

    /// The owner wants this accepted result added to the repository now, as `branch`. If it is not
    /// there yet, every later try uses that name. Only the Host can add it, so a repeat of the tap
    /// adds nothing.
    pub async fn retry_branch(
        &self,
        tap: Tap<'_>,
        result: &str,
        branch: &str,
    ) -> Result<Tapped<()>> {
        let what = json(&("branch", result, branch));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap
            .earlier(&mut tx, &what, Touches::Accepted(result))
            .await?
        {
            return Ok(earlier.into());
        }
        let project: Option<String> = sqlx::query_scalar(
            "SELECT p.project FROM results r JOIN phases p ON p.space=r.space AND p.id=r.phase
            WHERE r.space=? AND r.id=? AND r.decision='accepted' AND r.superseded=0
            AND p.read_only=0",
        )
        .bind(tap.space)
        .bind(result)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(project) = project else {
            return Ok(Refusal::Outdated.into());
        };
        // Why another name failed says nothing about this one.
        sqlx::query(
            "INSERT INTO given(space,result,branch) VALUES (?,?,?)
            ON CONFLICT(space,result) DO UPDATE SET branch=excluded.branch, problem=''
            WHERE at IS NULL AND branch<>excluded.branch",
        )
        .bind(tap.space)
        .bind(result)
        .bind(branch)
        .execute(&mut *tx)
        .await?;
        tap.record(&mut tx, &what, result, Some(&project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// The owner takes back an accepted result. The note goes to that phase. Later phases lose
    /// their results and open questions, wait until this one is accepted again and then start from
    /// its new commit.
    pub async fn reopen(
        &self,
        tap: Tap<'_>,
        result: &str,
        undoes: Undoes<'_>,
        note: &str,
    ) -> Result<Tapped<()>> {
        let sends = Sends::default();
        self.reopen_with(tap, result, undoes, note, sends).await
    }

    /// The same, with what the owner chose for the findings of the review of this change, and the phase
    /// goes on once if they say so, as after [`Store::send_back_and_go_on`].
    pub async fn reopen_with(
        &self,
        tap: Tap<'_>,
        result: &str,
        undoes: Undoes<'_>,
        note: &str,
        sends: Sends<'_>,
    ) -> Result<Tapped<()>> {
        let space = tap.space;
        let note = note.trim();
        let closes: BTreeSet<_> = undoes.closes.iter().map(|(id, v)| (&**id, *v)).collect();
        let saves: BTreeSet<_> = undoes.saves.iter().map(|(id, n)| (&**id, *n)).collect();
        let results: BTreeSet<_> = undoes.results.iter().map(String::as_str).collect();
        let what = json(&(
            ("reopen", result, undoes.publication),
            (&results, &closes, &saves, undoes.opens),
            note,
        )) + &ends(undoes.left_out)
            + &(undoes.design).map_or_else(String::new, |seen| json(&("design", seen)));
        let what = sends.told(what);
        let mut tx = self.write().await?;
        if let Some(earlier) = tap
            .earlier(&mut tx, &what, Touches::Accepted(result))
            .await?
        {
            return Ok(earlier.into());
        }
        let Some(found) = Proposal::read(&mut tx, space, result).await? else {
            return Ok(Refusal::Missing.into());
        };
        if !open_for(&mut tx, space, found.task(), undoes.opens).await? {
            return Ok(Refusal::Outdated.into());
        }
        if !found.is_accepted || found.facts.publication != undoes.publication {
            return Ok(Refusal::Outdated.into());
        }
        // Building began from the approved design. Whoever wants another one writes it, and approves it.
        let is_behind: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM phases p JOIN publications b ON b.space=p.space AND b.task=p.task
                WHERE p.space=? AND p.id=? AND p.designs=1)",
        )
        .bind(space)
        .bind(&found.phase)
        .fetch_one(&mut *tx)
        .await?;
        if is_behind {
            return Ok(Refusal::Outdated.into());
        }
        let designs: bool = sqlx::query_scalar("SELECT designs FROM phases WHERE space=? AND id=?")
            .bind(space)
            .bind(&found.phase)
            .fetch_one(&mut *tx)
            .await?;
        // What the owner sends back is about what they read.
        let same = match undoes.design {
            Some(seen) if designs => sees_reviewed(&mut tx, space, found.task(), seen).await?,
            seen => seen.is_none() && !designs,
        };
        if !same {
            return Ok(Refusal::Outdated.into());
        }
        if designs {
            // Before building, the design belongs to the whole task and no change can have steps left out.
            if undoes.left_out.is_some() {
                return Ok(Refusal::Outdated.into());
            }
            crate::artifact_links::ends_waits(&mut tx, space, found.task(), None, OPENED).await?;
        } else if !back_to_earlier(&mut tx, space, found.task(), result, undoes.left_out).await? {
            return Ok(Refusal::Outdated.into());
        }
        if note.is_empty() {
            return Ok(Refusal::NoteNeeded.into());
        }
        // Read again and in order, so each later phase is looked at in this transaction.
        let later = later(&mut tx, space, &found.phase).await?;
        if later.iter().any(|(_, active, ..)| *active) {
            return Ok(Refusal::LaterPhaseRunning.into());
        }
        let accepted = later.iter().filter_map(|(.., result)| result.as_deref());
        let open = open_later(&mut tx, space, &found.phase).await?;
        let open: BTreeSet<_> = open.iter().map(|(id, v)| (&**id, *v)).collect();
        let saved = later
            .iter()
            .filter_map(|(phase, _, save, _)| Some((&**phase, (*save)?)));
        let now = (accepted.collect(), open, saved.collect());
        if now != (results, closes, saves) {
            return Ok(Refusal::Outdated.into());
        }
        let of = (found.task(), &*found.phase);
        if let Some(on) = sends.goes_on
            && !on
                .is_as_shown(&mut tx, space, of, undoes.publication, found.generation)
                .await?
        {
            return Ok(Refusal::Outdated.into());
        }
        if !findings::choose(&mut tx, space, (of.0, of.1, result), sends).await? {
            return Ok(Refusal::Outdated.into());
        }
        found
            .take_back(&mut tx, tap, &later, (note, result))
            .await?;
        if let Some(on) = sends.goes_on {
            let last = found.generation;
            add_answer(&mut tx, tap, result, &found.phase, last, on.without).await?;
        }
        tap.record(&mut tx, &what, result, found.facts.is_for.project())
            .await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// The owner tells the phase something. `publication` is the approval on screen, or 0.
    pub async fn note(
        &self,
        tap: Tap<'_>,
        phase: &str,
        text: &str,
        publication: i64,
        receiver: Receiver<'_>,
    ) -> Result<Tapped<()>> {
        let told = self.tell_phase(tap, phase, text, publication, receiver, None);
        Ok(told.await?.map(|_| ()))
    }

    /// The same, and the agent at work ends here and goes on once with these words, see
    /// [`Store::start_interrupted`]. The Host still has to end its process, as with [`Store::stop`].
    pub async fn interrupt_with_note(
        &self,
        tap: Tap<'_>,
        phase: &str,
        text: &str,
        publication: i64,
        receiver: Receiver<'_>,
        interrupts: Interrupting<'_>,
    ) -> Result<Tapped<Worker>> {
        let told = self.tell_phase(tap, phase, text, publication, receiver, Some(interrupts));
        Ok(told.await?.map(|stopped| stopped.expect("it was at work")))
    }

    async fn tell_phase(
        &self,
        tap: Tap<'_>,
        phase: &str,
        text: &str,
        publication: i64,
        receiver: Receiver<'_>,
        interrupts: Option<Interrupting<'_>>,
    ) -> Result<Tapped<Option<Worker>>> {
        let text = text.trim();
        let what = json(&("note", phase, text, publication, receiver));
        let what = match interrupts {
            None => what,
            Some(_) => json(&(what, "interrupt")),
        };
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Phase(phase)).await? {
            return Ok(earlier.into());
        }
        let facts = PhaseFacts::read(&mut tx, tap.space, phase).await?;
        let Some(facts) = facts.filter(|facts| facts.is_for.task().is_some()) else {
            return Ok(Refusal::Missing.into());
        };
        if facts.publication != publication {
            return Ok(Refusal::Outdated.into());
        }
        if facts.status == Status::LeftOut {
            return Ok(Refusal::PhaseLeftOut.into());
        }
        if facts.status == Status::Done {
            return Ok(Refusal::PhaseDone.into());
        }
        if !receiver.is_there(&mut tx, tap.space, phase).await? {
            return Ok(Refusal::Outdated.into());
        }
        if text.is_empty() {
            return Ok(Refusal::NoteNeeded.into());
        }
        if interrupts.is_some() && !receiver.working {
            return Ok(Refusal::Outdated.into());
        }
        tell_note(&mut tx, tap, phase, publication, (text, "")).await?;
        let stopped = interrupts.map(|_| Worker {
            space: tap.space.into(),
            phase: phase.into(),
            generation: receiver.generation,
        });
        if let (Some(worker), Some(now)) = (&stopped, interrupts) {
            let message = sqlx::query_scalar(
                "SELECT max(id) FROM deliveries WHERE space=? AND phase=? AND state='pending'",
            )
            .bind(tap.space)
            .bind(phase)
            .fetch_one(&mut *tx)
            .await?;
            let start = For::Phase(phase);
            if let Err(why) = give(&mut tx, tap, worker, message, start, now).await? {
                return Ok(why.into());
            }
        }
        tap.record(&mut tx, &what, phase, facts.is_for.project())
            .await?;
        tx.commit().await?;
        Ok(Tapped::Done(stopped))
    }

    /// A worker's claim about its latest save, with what it did and saw. Safe to repeat. The Host
    /// has the bytes of the files already.
    pub async fn attach(&self, worker: &Worker, new: NewEvidence<'_>) -> Result<Attached> {
        let NewEvidence {
            claim,
            method,
            observed,
            ..
        } = new;
        let mut tx = self.write().await?;
        if !is_active(&mut tx, worker).await? {
            return Ok(Attached::Fenced);
        }
        let facts = PhaseFacts::read(&mut tx, &worker.space, &worker.phase).await?;
        let Some(facts) = facts.filter(|facts| facts.is_for.task().is_some()) else {
            return Ok(Attached::WrongRole);
        };
        let saved: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM attempt_saves WHERE space=? AND phase=? AND number=?)",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(facts.save)
        .fetch_one(&mut *tx)
        .await?;
        if !saved {
            return Ok(Attached::NothingSaved);
        }
        let others: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM evidence WHERE space=? AND phase=? AND save=?
            AND NOT (claim=? AND method=? AND observed=?)",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(facts.save)
        .bind(claim)
        .bind(method)
        .bind(observed)
        .fetch_one(&mut *tx)
        .await?;
        if others >= MOST_EVIDENCE {
            return Ok(Attached::TooMany);
        }
        let before: Option<(i64, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT id, point, chart FROM evidence WHERE space=? AND phase=? AND save=?
            AND claim=? AND method=? AND observed=?",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(facts.save)
        .bind(claim)
        .bind(method)
        .bind(observed)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((id, point, chart)) = before {
            let files: Vec<(bool, String)> = sqlx::query_as(
                "SELECT before, hash FROM evidence_files WHERE evidence=? ORDER BY before",
            )
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
            let files = files.iter().map(|(before, hash)| (*before, &**hash));
            let same = (point.as_deref(), chart.as_deref()) == (new.point, new.chart)
                && files.eq(new.files().map(|(before, file)| (before, &*file.hash)));
            return Ok(match same {
                true => Attached::Done,
                false => Attached::ShowsAnother,
            });
        }
        // What this run took over counts too, because it can show things of that save.
        let held: i64 = sqlx::query_scalar(
            "SELECT coalesce(sum(f.size),0) FROM evidence_files f JOIN evidence e ON e.id=f.evidence
            JOIN saves s ON s.space=e.space AND s.phase=e.phase AND s.number=e.save
            WHERE e.space=? AND e.phase=? AND (s.generation=? OR e.save=(
                SELECT max(o.number) FROM saves o WHERE o.space=e.space AND o.phase=e.phase
                AND o.generation<?))",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(worker.generation)
        .bind(worker.generation)
        .fetch_one(&mut *tx)
        .await?;
        if held + new.files().map(|(_, file)| file.size).sum::<i64>() > MOST_SHOWN {
            return Ok(Attached::TooLarge);
        }
        let evidence = sqlx::query(
            "INSERT INTO evidence(space,phase,save,claim,method,observed,point,chart)
            VALUES (?,?,?,?,?,?,?,?)",
        )
        .bind(&worker.space)
        .bind(&worker.phase)
        .bind(facts.save)
        .bind(claim)
        .bind(method)
        .bind(observed)
        .bind(new.point)
        .bind(new.chart)
        .execute(&mut *tx)
        .await?
        .last_insert_rowid();
        for (before, file) in new.files() {
            sqlx::query(
                "INSERT INTO evidence_files(space,evidence,before,name,type,hash,size,width,height)
                VALUES (?,?,?,?,?,?,?,?,?)",
            )
            .bind(&worker.space)
            .bind(evidence)
            .bind(before)
            .bind(&file.name)
            .bind(&file.format)
            .bind(&file.hash)
            .bind(file.size)
            .bind(file.width)
            .bind(file.height)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(Attached::Done)
    }
}

/// A result with the phase it is for.
pub(crate) struct Proposal {
    pub phase: String,
    /// Of the run that made it.
    pub generation: i64,
    pub files: String,
    pub publication: i64,
    /// Nobody decided it and nothing superseded it.
    is_open: bool,
    pub is_accepted: bool,
    pub facts: PhaseFacts,
}

/// Who decided what about a result, and by which right. See the table `result_decisions`.
pub(crate) struct Decided<'a> {
    pub verdict: &'a str,
    pub by: &'a str,
    pub note: &'a str,
    pub despite_checks: bool,
    pub only_accept: bool,
    pub role: &'a str,
    pub permission: &'a str,
    pub setting: Option<i64>,
    /// The owner's yes that lets the checks accept it.
    pub beforehand: Option<i64>,
    pub generation: Option<i64>,
    pub reason: &'a str,
}

/// A phase after another one: its ID, whether an agent is at work there, its last save, and its accepted
/// result.
pub(crate) type Later = (String, bool, Option<i64>, Option<String>);

pub(crate) async fn later(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
) -> Result<Vec<Later>> {
    sqlx::query_as(
        "SELECT l.phase, l.active, l.save, (SELECT id FROM results r WHERE r.space=l.space
            AND r.phase=l.phase AND r.decision='accepted' AND r.superseded=0)
        FROM phase_facts l JOIN phase_facts p
        ON p.space=l.space AND p.task=l.task AND p.line IS l.line AND l.position>p.position
        WHERE p.space=? AND p.phase=?",
    )
    .bind(space)
    .bind(phase)
    .fetch_all(tx)
    .await
}

/// The questions of the phases after this one that nobody answered, each with its version.
pub(crate) async fn open_later(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
) -> Result<Vec<(String, i64)>> {
    sqlx::query_as(
        "SELECT q.id, q.version FROM requests q JOIN phases l ON l.space=q.space
            AND l.id=q.phase JOIN phases p ON p.space=l.space AND p.task=l.task AND p.line IS l.line
        WHERE p.space=? AND p.id=? AND l.position>p.position AND q.state='open'",
    )
    .bind(space)
    .bind(phase)
    .fetch_all(tx)
    .await
}

impl Proposal {
    /// Takes an accepted result back. The caller has made sure that nobody works in a later phase, and
    /// that the owner saw what this undoes there.
    pub async fn take_back(
        &self,
        tx: &mut SqliteConnection,
        tap: Tap<'_>,
        later: &[Later],
        note: (&str, &str),
    ) -> Result<()> {
        self.withdraw(tx, tap.space, later).await?;
        tell_note(tx, tap, &self.phase, self.facts.publication, note).await?;
        if self.publication < self.facts.publication {
            tell_design(tx, tap.space, self.task(), &self.phase).await?;
        }
        Ok(())
    }

    /// Both owner and approved repair retire exactly the same work. Only a person sends an owner note.
    pub(crate) async fn withdraw(
        &self,
        tx: &mut SqliteConnection,
        space: &str,
        later: &[Later],
    ) -> Result<()> {
        // One that is off counts for nothing now. What it had is as old, should it be on again.
        let off: Vec<String> = sqlx::query_scalar(
            "SELECT l.id FROM phases p JOIN steps_off o ON o.space=p.space AND o.task=p.task
            JOIN phases l ON l.space=o.space AND l.id=o.phase AND l.line IS p.line AND l.position>p.position
            WHERE p.space=? AND p.id=?",
        )
        .bind(space)
        .bind(&self.phase)
        .fetch_all(&mut *tx)
        .await?;
        let phases = later.iter().map(|(phase, ..)| phase).chain(&off);
        supersede(tx, space, &self.phase).await?;
        for phase in phases {
            starts_anew(tx, space, phase).await?;
        }
        settle(tx, space, &[self.task()], New::default()).await
    }

    /// Store the decision with what it rests on, and what follows from it for the other tasks. The
    /// caller has made sure in this transaction that it may be taken.
    pub async fn decide(
        &self,
        tx: &mut SqliteConnection,
        space: &str,
        result: &str,
        decided: &Decided<'_>,
    ) -> Result<()> {
        // The acceptance triggers read task_results during this update, before result_decisions exists.
        let turn = tick(tx).await?;
        sqlx::query(
            "UPDATE results SET decision=?, decided_by=?, note=?, despite_checks=?,
            finished_review=CASE WHEN EXISTS (
                SELECT 1 FROM phases p WHERE p.space=results.space AND p.id=results.phase AND p.parallel=1
            ) THEN ? ELSE 0 END,
            decided_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE space=? AND id=?",
        )
        .bind(decided.verdict)
        .bind(decided.by)
        .bind(decided.note)
        .bind(decided.despite_checks)
        .bind(if decided.verdict == "accepted" { turn } else { 0 })
        .bind(space)
        .bind(result)
        .execute(&mut *tx)
        .await?;
        let checks = required_checks(tx, space, &self.phase, &self.files).await?;
        let rested_on = checks
            .iter()
            .map(|(name, state, run)| (name, state.name(), run));
        let not_run = match request_checks::of_result(tx, space, self.task(), &self.phase).await? {
            Stands::NotRun(names) => Some(names),
            _ => None,
        };
        sqlx::query(
            "INSERT INTO result_decisions(space,result,role,permission,setting,beforehand,generation,reason,
                checks,turn,only_accept,not_run,reviews)
            SELECT r.space, r.id, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?,
                (SELECT json_group_array(json_array(id,review)) FROM (SELECT o.id, o.review
                    FROM results o JOIN phases q ON q.space=o.space AND q.id=o.phase
                    WHERE o.space=r.space AND q.task=p.task AND q.designs=p.designs AND q.line IS p.line AND o.files=r.files
                    AND o.publication=r.publication AND o.review IS NOT NULL ORDER BY o.rowid))
            FROM results r JOIN phases p ON p.space=r.space AND p.id=r.phase
            WHERE r.space=? AND r.id=?",
        )
        .bind(decided.role)
        .bind(decided.permission)
        .bind(decided.setting)
        .bind(decided.beforehand)
        .bind(decided.generation)
        .bind(decided.reason)
        .bind(json(&rested_on.collect::<Vec<_>>()))
        .bind(turn)
        .bind(decided.only_accept)
        .bind(not_run)
        .bind(space)
        .bind(result)
        .execute(&mut *tx)
        .await?;
        if decided.verdict == "accepted" {
            // sent_once allows just one current sending for this change.
            let current: Option<String> = sqlx::query_scalar(
                "SELECT id FROM sendings WHERE space=? AND line=(SELECT line FROM phases WHERE space=?1 AND id=?2) AND state='opened' AND later IS NULL",
            ).bind(space).bind(&self.phase).fetch_optional(&mut *tx).await?;
            if let Some(sending) = current {
                crate::holds::record_acceptance(tx, space, &sending, result).await?;
            }
            settle(tx, space, &[self.task()], New::default()).await?;
        }
        Ok(())
    }

    pub fn task(&self) -> &str {
        let task = self.facts.is_for.task();
        task.expect("a result belongs to a task")
    }

    /// It is for the approval that holds now, and nobody decided it.
    pub fn waits(&self, commit: &str) -> bool {
        matches!(self.facts.status, Status::Result | Status::Asks)
            && self.is_open
            && self.files == commit
            && self.publication == self.facts.publication
    }

    pub async fn read(
        tx: &mut SqliteConnection,
        space: &str,
        result: &str,
    ) -> Result<Option<Self>> {
        let row = sqlx::query(
            "SELECT phase, generation, files, publication,
            superseded=0 AND decision IS NULL AS open,
            superseded=0 AND decision IS 'accepted' AS accepted
            FROM results WHERE space=? AND id=?",
        )
        .bind(space)
        .bind(result)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else { return Ok(None) };
        let phase: String = row.try_get("phase")?;
        // A step that is off has none, and nobody decides about its result.
        let Some(facts) = PhaseFacts::read(tx, space, &phase).await? else {
            return Ok(None);
        };
        Ok(Some(Self {
            phase,
            generation: row.try_get("generation")?,
            files: row.try_get("files")?,
            publication: row.try_get("publication")?,
            is_open: row.try_get("open")?,
            is_accepted: row.try_get("accepted")?,
            facts,
        }))
    }
}

/// The result of a phase that the owner can still accept.
async fn undecided(tx: &mut SqliteConnection, space: &str, phase: &str) -> Result<Option<String>> {
    sqlx::query_scalar(
        "SELECT r.id FROM results r JOIN phase_facts f USING(space,phase)
        WHERE r.space=? AND r.phase=? AND r.publication=f.publication
        AND r.decision IS NULL AND r.superseded=0",
    )
    .bind(space)
    .bind(phase)
    .fetch_optional(tx)
    .await
}

/// The owner said something that a result nobody decided does not take into account.
pub(crate) async fn outdate_proposal(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
) -> Result<()> {
    sqlx::query(
        "UPDATE results SET superseded=1
        WHERE space=? AND phase=? AND decision IS NULL AND superseded=0",
    )
    .bind(space)
    .bind(phase)
    .execute(tx)
    .await?;
    Ok(())
}

async fn tell_note(
    tx: &mut SqliteConnection,
    tap: Tap<'_>,
    phase: &str,
    publication: i64,
    (text, key): (&str, &str),
) -> Result<()> {
    outdate_proposal(tx, tap.space, phase).await?;
    let note = HostEvent {
        artifact: phase,
        kind: NOTE,
        revision: &publication.to_string(),
        value: text,
        author: tap.owner,
        key,
    };
    let seq = note.save(tx, tap.space).await?;
    sqlx::query("INSERT INTO deliveries(space,phase,seq,state,receipt) VALUES (?,?,?,'pending',?)")
        .bind(tap.space)
        .bind(phase)
        .bind(seq)
        .bind(tap.request)
        .execute(tx)
        .await?;
    Ok(())
}

/// True if someone told this phase something that no worker was handed.
pub(crate) async fn has_unread(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM deliveries d JOIN events e USING(space,seq)
        WHERE d.space=? AND d.phase=? AND d.state='pending' AND e.kind IN (?,?,?,?))",
    )
    .bind(space)
    .bind(phase)
    .bind(NOTE)
    .bind(DESIGN)
    .bind(DECISION)
    .bind(INTERPRETATION)
    .fetch_one(tx)
    .await
}

async fn supersede(tx: &mut SqliteConnection, space: &str, phase: &str) -> Result<()> {
    sqlx::query("UPDATE results SET superseded=1 WHERE space=? AND phase=?")
        .bind(space)
        .bind(phase)
        .execute(tx)
        .await?;
    Ok(())
}

/// Nothing that a phase made so far counts any more, because what comes before it is another work now.
pub(crate) async fn starts_anew(tx: &mut SqliteConnection, space: &str, phase: &str) -> Result<()> {
    supersede(tx, space, phase).await?;
    sqlx::query("UPDATE requests SET state='closed' WHERE space=? AND phase=? AND state='open'")
        .bind(space)
        .bind(phase)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE phases SET redo_after=(SELECT coalesce(max(generation),0) FROM workers
            WHERE space=?1 AND phase=?2) WHERE space=?1 AND id=?2",
    )
    .bind(space)
    .bind(phase)
    .execute(tx)
    .await?;
    Ok(())
}
