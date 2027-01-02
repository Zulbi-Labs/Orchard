use std::collections::BTreeSet;

use orchard_core::delivery::DESIGN;
use sqlx::{Result, SqliteConnection};

use crate::{
    Store, Worker,
    beforehand::{ByItself, Had, Seen, add, is_as_seen, is_as_shown, keep_agent, told},
    board::{New, settle},
    briefs::{designs, is_a_design, is_design, is_reviewed_first, open_reviews, review_for},
    commands::{Refusal, Tap, Tapped, Touches},
    draft_rights::{self, DraftRight},
    drafts::{End, end},
    events::HostEvent,
    identities,
    initiatives::takes_no_more,
    left_out::ends,
    lines::{self, ChangesShown},
    optional::{self, Advice, Choice, Optional},
    rollouts::{MayMove, begin, goes_on, moves},
    threads::became,
    values::{json, new_id},
};

#[derive(Clone, Copy, Debug)]
pub struct NewTask<'a> {
    pub project: &'a str,
    pub title: &'a str,
    pub outcome: &'a str,
    /// The first revision of the design.
    pub design: &'a str,
    pub workflow: &'a str,
    /// The whole workflow as JSON, kept as it is now even if the pack changes later.
    pub snapshot: &'a str,
    /// What that workflow says to do, in order.
    pub phases: &'a [NewPhase<'a>],
    /// An open one of its project.
    pub initiative: Option<&'a str>,
    /// What of that workflow is off until the owner switches it on.
    pub optional: &'a [Optional],
    /// What the design recommends for those.
    pub advice: &'a [Advice],
}

#[derive(Clone, Copy, Debug)]
pub struct NewPhase<'a> {
    pub name: &'a str,
    /// The name of the phase of its workflow. What the store calls a phase is a step of one.
    /// `None` if the workflow is a flat list.
    pub part_of: Option<&'a str>,
    /// The agent of `part_of` does it, together with all others there that share it.
    pub shares_agent: bool,
    pub parallel: bool,
    /// It makes the design, so it begins with the yes to the brief. See decision 022.
    pub designs: bool,
    pub purpose: &'a str,
    /// What must be shown before it counts as finished.
    pub proof: &'a str,
    pub read_only: bool,
    /// It is the independent review, so its result needs a [`Word`](orchard_core::review::Word).
    pub review: bool,
    pub skills: &'a [String],
}

/// What the owner had beside them when they wrote a task.
#[derive(Clone, Copy, Debug)]
pub enum Began<'a> {
    /// The draft of a connected tool. It ends with the task, whatever the owner changed.
    Draft(i64),
    /// A thread, which stays as it is and can go on.
    Thread(&'a str),
}

/// Which text of a task an edit is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Writes {
    Brief,
    /// With the number of the yes to a brief that the owner had when they began.
    Design(i64),
}

/// The approval button, with everything that was on screen beside it.
#[derive(Clone, Copy, Debug)]
pub struct Approve<'a> {
    pub revision: i64,
    /// The newest revision, which is another one if the owner approves an older one on purpose.
    pub newest: i64,
    /// The newest approval, or 0.
    pub publication: i64,
    /// The newest yes to a brief, or 0 where nobody designs. Another one can have come since, and then this
    /// design is for an earlier brief than the owner thinks.
    pub accepted: i64,
    /// The version of the flag and the waits, which the owner approves with the design. See
    /// [`crate::PlanView::version`].
    pub plan: i64,
    /// The open questions this closes, each with its version, in any order.
    pub closes: &'a [(String, i64)],
    /// The workers this stops, each phase with its generation, in any order.
    pub stops: &'a [(String, i64)],
    /// The results nobody decided yet, which this makes outdated, in any order.
    pub outdates: &'a [String],
    /// What the owner went on without, see [`crate::LeftOut`]. It ends with this. With several changes
    /// [`ChangesShown::left_out`] has all of them.
    pub left_out: Option<&'a str>,
    /// What the owner knows of a review. `None` where no step of the workflow reviews a design.
    pub review: Option<Reviewed<'a>>,
    /// The phases that start by themselves from now on, if the owner says so with the same tap.
    pub starts: Option<ByItself<'a>>,
    /// The right to open a draft without another tap, if the owner gives it with this one.
    pub drafts: Option<DraftRight<'a>>,
    /// One for each optional part of the workflow, in any order. This approval holds for exactly these.
    pub optional: &'a [Choice],
    /// The flags that Orchard moves from now on, if the owner says so with the same tap. One for each
    /// schedule of the design in its order, or none.
    pub rollouts: &'a [MayMove<'a>],
    /// The changes that the design names, and what becomes of those that are there.
    pub changes: ChangesShown<'a>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reviewed<'a> {
    /// The one that says the most about this version, by its result. If the design changed since, it is one of
    /// a version before, and the owner approves this one knowing that.
    Saw(&'a str),
    /// The workflow has a review, none is complete, and the owner says that they want none.
    Without,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Published {
    pub number: i64,
    /// They worked on the earlier approval and can no longer save. The Host must stop them.
    pub fenced: Vec<Worker>,
}

type Work = (Vec<(String, i64)>, Vec<crate::StepAgent>);

fn for_changes(
    starts: ByItself<'_>,
    steps: Vec<(String, i64, bool)>,
    fresh: Vec<(String, i64)>,
) -> Option<Work> {
    let places: std::collections::BTreeMap<_, _> =
        steps.iter().map(|(id, place, _)| (id, place)).collect();
    let mut phases = starts.phases.to_vec();
    let mut agents = starts.agents.to_vec();
    let mut copied = BTreeSet::new();
    for (id, generation) in fresh {
        let place = places.get(&id)?;
        let mut shown = starts
            .phases
            .iter()
            .filter(|(p, _)| places.get(p) == Some(place));
        let choice = |p: &String| starts.agents.iter().find(|a| a.phase == *p);
        let first = choice(&shown.next()?.0);
        for (p, _) in shown {
            match (first, choice(p)) {
                (None, None) => {}
                (Some(a), Some(b))
                    if !b.same_model
                        && a.account == b.account
                        && a.asks == b.asks
                        && a.signed_in == b.signed_in => {}
                _ => return None,
            }
        }
        if let Some(agent) = first {
            if agent.same_model {
                return None;
            }
            agents.push(crate::StepAgent {
                phase: id.clone(),
                ..agent.clone()
            });
        }
        copied.insert(**place);
        phases.push((id, generation));
    }
    // A finished or removed step described only the copy. Never start it again.
    let templates: BTreeSet<_> = steps
        .iter()
        .filter(|(_, p, open)| !open && copied.contains(p))
        .map(|(id, ..)| id)
        .collect();
    phases.retain(|(id, _)| !templates.contains(id));
    agents.retain(|a| !templates.contains(&a.phase));
    Some((phases, agents))
}

impl Store {
    /// The task that this tap made already, or `None` if it made nothing yet. `new` is what the client
    /// sent, with the ID of the workflow. Its pack can say something else since, or be gone, so the name
    /// of the workflow comes from the task.
    pub async fn made_task(
        &self,
        tap: Tap<'_>,
        new: NewTask<'_>,
        began: Option<Began<'_>>,
    ) -> Result<Option<Tapped<String>>> {
        let made: Option<(String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT c.what, t.id, t.workflow FROM commands c
            LEFT JOIN tasks t ON t.space=c.space AND t.id=c.about
                AND json_extract(t.snapshot,'$.workflow.id')=?
            WHERE c.space=? AND c.request=? AND c.owner=?",
        )
        .bind(new.workflow)
        .bind(tap.space)
        .bind(tap.request)
        .bind(tap.owner)
        .fetch_optional(&self.0)
        .await?;
        let Some((sent, id, workflow)) = made else {
            return Ok(None);
        };
        let same = id.zip(workflow).filter(|(_, workflow)| {
            let new = NewTask { workflow, ..new };
            what(&new, began) == sent
        });
        Ok(Some(match same {
            Some((id, _)) => Tapped::Repeat(id),
            None => Refusal::Conflict.into(),
        }))
    }

    /// Create a task with its phases and the first revision of its design. Nothing starts.
    pub async fn create_task(
        &self,
        tap: Tap<'_>,
        new: NewTask<'_>,
        began: Option<Began<'_>>,
    ) -> Result<Tapped<String>> {
        let space = tap.space;
        let what = what(&new, began);
        let mut tx = self.write().await?;
        if let Some(earlier) = tap
            .earlier(&mut tx, &what, Touches::Project(new.project))
            .await?
        {
            return Ok(earlier.into());
        }
        let project: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM projects WHERE space=? AND id=?)")
                .bind(space)
                .bind(new.project)
                .fetch_one(&mut *tx)
                .await?;
        if !project || new.phases.is_empty() {
            return Ok(Refusal::Missing.into());
        }
        if !crate::workflow_versions::current_task(&mut tx, space, new.project, new.snapshot)
            .await?
        {
            return Ok(Refusal::Outdated.into());
        }
        if let Some(initiative) = new.initiative
            && let Some(not) = takes_no_more(&mut tx, space, new.project, initiative).await?
        {
            return Ok(not.into());
        }
        let (id, _) = insert(&mut tx, space, tap.owner, new).await?;
        match began {
            Some(Began::Draft(draft)) if !end(&mut tx, space, draft, End::Used(&id)).await? => {
                return Ok(Refusal::Outdated.into());
            }
            Some(Began::Thread(thread)) if !became(&mut tx, space, thread, &id).await? => {
                return Ok(Refusal::Missing.into());
            }
            _ => {}
        }
        tap.record(&mut tx, &what, &id, Some(new.project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(id))
    }

    /// Save an edit of the brief on top of revision `after`, and return its number. Where no agent
    /// designs, that is the only text. Approving it is a separate step.
    pub async fn revise(
        &self,
        tap: Tap<'_>,
        task: &str,
        text: &str,
        after: i64,
    ) -> Result<Tapped<i64>> {
        self.edit(tap, task, text, after, Writes::Brief).await
    }

    /// The same for the design of a task where an agent designs. The owner can also write the first one
    /// by hand. It is for the brief that they had `accepted` when they began, and saved only while that
    /// one still counts.
    pub async fn revise_design(
        &self,
        tap: Tap<'_>,
        task: &str,
        text: &str,
        after: i64,
        accepted: i64,
    ) -> Result<Tapped<i64>> {
        self.edit(tap, task, text, after, Writes::Design(accepted))
            .await
    }

    async fn edit(
        &self,
        tap: Tap<'_>,
        task: &str,
        text: &str,
        after: i64,
        writes: Writes,
    ) -> Result<Tapped<i64>> {
        let what = json(&("revise", task, text, after));
        let what = match writes {
            Writes::Brief => what,
            Writes::Design(accepted) => json(&(what, "design", accepted)),
        };
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Task(task)).await? {
            return Ok(earlier.into());
        }
        let Some(project) = project_of(&mut tx, tap.space, task).await? else {
            return Ok(Refusal::Missing.into());
        };
        let latest: i64 =
            sqlx::query_scalar("SELECT max(number) FROM revisions WHERE space=? AND task=?")
                .bind(tap.space)
                .bind(task)
                .fetch_one(&mut *tx)
                .await?;
        if after != latest {
            return Ok(Refusal::Outdated.into());
        }
        let is_approved: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM publications WHERE space=? AND task=?)",
        )
        .bind(tap.space)
        .bind(task)
        .fetch_one(&mut *tx)
        .await?;
        let has_two = designs(&mut tx, tap.space, task).await?;
        match writes {
            // Its only text, or one from which nobody designs any more.
            Writes::Design(_) if !has_two => return Ok(Refusal::Missing.into()),
            Writes::Design(accepted)
                if accepted != newest_yes(&mut tx, tap.space, task).await? =>
            {
                return Ok(Refusal::Outdated.into());
            }
            Writes::Brief if has_two && is_approved => return Ok(Refusal::Outdated.into()),
            _ => {}
        }
        add_revision(&mut tx, tap.space, tap.owner, task, after + 1, text).await?;
        if let Writes::Design(_) = writes {
            is_design(&mut tx, tap.space, task, after + 1, None).await?;
            optional::advise_nothing(&mut tx, tap.space, task).await?;
            open_reviews(&mut tx, tap.space, task).await?;
        }
        tap.record(&mut tx, &what, task, Some(&project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(after + 1))
    }

    /// Approve exactly one revision. It closes the questions about the approval before it, stops
    /// every worker of the task and tells each unfinished phase that had one. It starts nothing
    /// itself. [`Approve::starts`] says what may start from here on.
    ///
    /// The number is always new, so an answer to a closed question can never match again, even
    /// if an old revision is restored. A finished phase stays done for the revision it was for.
    pub async fn approve(
        &self,
        tap: Tap<'_>,
        task: &str,
        shown: Approve<'_>,
    ) -> Result<Tapped<Published>> {
        self.approve_after(tap, task, shown, &Default::default(), "[]", |_| {
            std::future::ready(true)
        })
        .await
    }

    /// Compare the effects of making an earlier result final before committing the tap.
    pub async fn approve_after<F: Future<Output = bool>>(
        &self,
        tap: Tap<'_>,
        task: &str,
        shown: Approve<'_>,
        links: &crate::ApprovalLinks,
        effects: &str,
        agrees: impl FnOnce(crate::ApprovalEffects) -> F,
    ) -> Result<Tapped<Published>> {
        let space = tap.space;
        let closes: BTreeSet<_> = shown.closes.iter().map(|(id, v)| (&**id, *v)).collect();
        let stops: BTreeSet<_> = shown.stops.iter().map(|(id, g)| (&**id, *g)).collect();
        let outdates: BTreeSet<_> = shown.outdates.iter().map(String::as_str).collect();
        let what = json(&(
            (
                "approve",
                task,
                shown.revision,
                shown.newest,
                shown.publication,
                shown.plan,
            ),
            (&closes, &stops, &outdates),
        )) + &links.told()
            + &told(shown.starts)
            + &ends(shown.left_out)
            + &draft_rights::told(shown.drafts)
            + &match shown.review {
                None => String::new(),
                Some(Reviewed::Saw(id)) => json(&("review", id)),
                Some(Reviewed::Without) => json(&["without a review"]),
            }
            + &optional::chosen(shown.optional)
            + &moves(shown.rollouts)
            + &lines::told(shown.changes)
            + &match shown.accepted {
                0 => String::new(),
                accepted => json(&("accepted", accepted)),
            };
        let what = if effects == "[]" {
            what
        } else {
            json(&(what, effects))
        };
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::Task(task)).await? {
            return Ok(earlier.into());
        }
        let Some(project) = project_of(&mut tx, space, task).await? else {
            return Ok(Refusal::Missing.into());
        };
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM revisions WHERE space=? AND task=? AND number=?)",
        )
        .bind(space)
        .bind(task)
        .bind(shown.revision)
        .fetch_one(&mut *tx)
        .await?;
        if !exists {
            return Ok(Refusal::Missing.into());
        }
        // The database would refuse it as well, but without a word for the owner.
        if designs(&mut tx, space, task).await?
            && !is_a_design(&mut tx, space, task, shown.revision).await?
        {
            return Ok(Refusal::NoDesign.into());
        }
        let open = open_questions(&mut tx, space, task).await?;
        let open: BTreeSet<_> = open.iter().map(|(id, v)| (&**id, *v)).collect();
        let working = working(&mut tx, space, task).await?;
        let working: BTreeSet<_> = working.iter().map(|(id, g)| (&**id, *g)).collect();
        let undecided: Vec<String> = sqlx::query_scalar(
            "SELECT r.id FROM results r JOIN phases p ON p.space=r.space AND p.id=r.phase
            WHERE r.space=? AND p.task=? AND r.publication=?
            AND r.decision IS NULL AND r.superseded=0",
        )
        .bind(space)
        .bind(task)
        .bind(shown.publication)
        .fetch_all(&mut *tx)
        .await?;
        let undecided: BTreeSet<_> = undecided.iter().map(String::as_str).collect();
        let seen = Seen {
            publication: shown.publication,
            newest: shown.newest,
            plan: shown.plan,
            phases: shown.starts.map_or(&[], |starts| starts.phases),
            pause: shown.starts.map(|starts| starts.pause),
            starts_from: shown.starts.map(|starts| starts.starts_from),
        };
        let same = is_as_seen(&mut tx, space, task, seen).await?
            && match shown.starts {
                Some(starts) => is_as_shown(&mut tx, space, task, starts).await?,
                None => true,
            };
        let (saw, without) = match shown.review {
            None => (None, false),
            Some(Reviewed::Saw(id)) => (Some(id), false),
            Some(Reviewed::Without) => (None, true),
        };
        let known = review_for(&mut tx, space, task, shown.revision).await?;
        let needs = known.is_none() && is_reviewed_first(&mut tx, space, task).await?;
        let counted: Option<i64> = sqlx::query_scalar(
            "SELECT revision FROM publications WHERE space=? AND task=? AND number=?",
        )
        .bind(space)
        .bind(task)
        .bind(shown.publication)
        .fetch_optional(&mut *tx)
        .await?;
        let of = (task, shown.revision);
        let (changes, skipped) =
            match lines::as_shown(&mut tx, space, of, (shown.changes, shown.left_out)).await? {
                Ok(changes) => changes,
                Err(refusal) => return Ok(refusal.into()),
            };
        let is_another = counted != Some(shown.revision);
        // The same design with another choice of what is optional leaves every step that stays on as it is.
        if !same
            || shown.accepted != newest_yes(&mut tx, space, task).await?
            || known.as_deref() != saw
            || without && !needs
            || !optional::fits(&mut tx, space, task, shown.optional).await?
            || (open, working, undecided) != (closes, stops, outdates)
        {
            return Ok(Refusal::Outdated.into());
        }
        if needs && !without {
            return Ok(Refusal::NotReviewed.into());
        }
        let Some(access) = links.checked(&mut tx, space, task).await? else {
            // The last look can both reveal an open flag and make the link stale.
            if is_another
                && let Some(title) =
                    crate::rollouts::left_unwatched(&mut tx, space, task, shown.rollouts).await?
            {
                return Ok(Refusal::FlagIsOpen(title).into());
            }
            return Ok(Refusal::Outdated.into());
        };
        let bindings = if is_another {
            match crate::behind::bindings(&mut tx, space, task, shown.revision, &links.kinds)
                .await?
            {
                Ok(list) => list,
                Err(why) => return Ok(Refusal::Changes(why).into()),
            }
        } else {
            vec![]
        };
        if links.behind != (!bindings.is_empty()).then(|| json(&bindings)) {
            return Ok(Refusal::Outdated.into());
        }
        let before = Box::pin(crate::ApprovalState::read(&mut tx, space, task, links)).await?;
        let change = Publication {
            limits: links.limits.as_deref(),
            revision: shown.revision,
            publication: shown.publication,
            optional: shown.optional,
            rollouts: shown.rollouts,
            is_another,
            skipped,
            changes,
            bindings,
            access,
        };
        let (published, added) = match Box::pin(change.apply(&mut tx, tap, task)).await? {
            Ok(done) => done,
            Err(reason) => return Ok(reason.into()),
        };
        // Starts, drafts and schedules granted by this very tap have their own confirmations.
        let effects = Box::pin(before.difference(&mut tx, space, task, links)).await?;
        if let Some(starts) = shown.starts {
            if starts.keep {
                keep_agent(&mut tx, space, &project, starts).await?;
            }
            let fresh = lines::to_start(&mut tx, space, &added).await?;
            let expanded;
            let starts = if fresh.is_empty() {
                starts
            } else {
                // A new change has no step IDs on screen. The approval names its steps by
                // their counterparts in the same workflow, even ones already accepted there.
                let steps: Vec<(String, i64, bool)> = sqlx::query_as(
                    "SELECT p.id,p.place,f.phase IS NOT NULL AND f.accepted=0 AND f.left_out=0
                    FROM phases p LEFT JOIN phase_facts f ON f.space=p.space AND f.phase=p.id
                    WHERE p.space=? AND p.task=? AND p.place IS NOT NULL",
                )
                .bind(space)
                .bind(task)
                .fetch_all(&mut *tx)
                .await?;
                let Some(work) = for_changes(starts, steps, fresh) else {
                    return Ok(Refusal::Outdated.into());
                };
                expanded = work;
                ByItself {
                    agents: &expanded.1,
                    phases: &expanded.0,
                    ..starts
                }
            };
            if let Err(refusal) = add(&mut tx, tap, task, starts, Had::Workers).await? {
                return Ok(refusal.into());
            }
        }
        if let Some(right) = shown.drafts {
            draft_rights::give(&mut tx, tap, task, right).await?;
        }
        if !crate::review_requests::approve(
            &mut tx,
            tap,
            task,
            links.reviews.as_ref(),
            shown.starts,
            shown.drafts,
        )
        .await?
        {
            return Ok(Refusal::Outdated.into());
        }
        if !agrees(effects).await {
            return Ok(Refusal::EffectsChanged.into());
        }
        tap.record(&mut tx, &what, task, Some(&project)).await?;
        tx.commit().await?;
        Ok(Tapped::Done(published))
    }

    /// Run the same publication with the proposed switches, without a receipt or a grant to start.
    pub async fn preview_approval(
        &self,
        space: &str,
        task: &str,
        revision: i64,
        optional: &[Choice],
        links: &crate::ApprovalLinks,
        rollouts: &[MayMove<'_>],
    ) -> Result<ApprovalPreview> {
        // A task read can still show everything else while the only writer is busy.
        let mut tx =
            match tokio::time::timeout(std::time::Duration::from_secs(1), self.write()).await {
                Ok(Err(sqlx::Error::PoolTimedOut)) | Err(_) => return Ok(ApprovalPreview::Busy),
                Ok(result) => result?,
            };
        let current: Option<(i64, i64)> = sqlx::query_as("SELECT number,revision FROM publications WHERE space=? AND task=? ORDER BY number DESC LIMIT 1")
            .bind(space).bind(task).fetch_optional(&mut *tx).await?;
        let publication = current.map_or(0, |p| p.0);
        let is_another = current.is_none_or(|p| p.1 != revision);
        let Ok(changes) = lines::named(&mut tx, space, (task, revision)).await? else {
            return Ok(ApprovalPreview::Unavailable);
        };
        if !optional::fits(&mut tx, space, task, optional).await? {
            return Ok(ApprovalPreview::Unavailable);
        }
        let (_, skipped) = lines::ending(&mut tx, space, task, &changes, false).await?;
        let bindings = if is_another {
            let Ok(list) =
                crate::behind::bindings(&mut tx, space, task, revision, &links.kinds).await?
            else {
                return Ok(ApprovalPreview::Unavailable);
            };
            list
        } else {
            vec![]
        };
        let Some(access) = links.checked(&mut tx, space, task).await? else {
            return Ok(ApprovalPreview::Unavailable);
        };
        let before = Box::pin(crate::ApprovalState::read(&mut tx, space, task, links)).await?;
        let limits = crate::task_limits::read(&mut tx, space, task).await?;
        let change = Publication {
            limits: limits.shown.as_deref(),
            revision,
            publication,
            optional,
            rollouts,
            is_another,
            skipped,
            changes,
            bindings,
            access,
        };
        let tap = Tap::new(space, "preview", "preview");
        if Box::pin(change.apply(&mut tx, tap, task)).await?.is_err() {
            return Ok(ApprovalPreview::Unavailable);
        }
        let effects = Box::pin(before.difference(&mut tx, space, task, links)).await?;
        tx.rollback().await?;
        Ok(ApprovalPreview::Ready(effects))
    }
}

pub enum ApprovalPreview {
    Ready(crate::ApprovalEffects),
    Busy,
    Unavailable,
}

struct Publication<'a> {
    limits: Option<&'a str>,
    revision: i64,
    publication: i64,
    optional: &'a [Choice],
    rollouts: &'a [MayMove<'a>],
    is_another: bool,
    skipped: Vec<String>,
    changes: lines::Named,
    bindings: Vec<crate::Binding>,
    access: Vec<crate::artifact_access::AccessForApproval>,
}

impl Publication<'_> {
    async fn apply(
        self,
        tx: &mut SqliteConnection,
        tap: Tap<'_>,
        task: &str,
    ) -> Result<std::result::Result<(Published, Vec<String>), Refusal>> {
        let Self {
            limits,
            revision,
            publication,
            optional,
            rollouts,
            is_another,
            skipped,
            changes,
            bindings,
            access,
        } = self;
        let space = tap.space;
        if !crate::task_limits::confirm(tx, space, task, limits).await? {
            return Ok(Err(Refusal::Outdated));
        }
        let number = publication + 1;
        // The first reason sticks. Going on without a step came before this approval.
        for line in skipped {
            crate::left_out::end_for_line(tx, space, task, &line, crate::left_out::WENT_ON).await?;
        }
        if is_another {
            crate::artifact_links::ends_waits(tx, space, task, None, crate::left_out::APPROVED)
                .await?;
        }
        let was_off = optional::off_in(tx, space, task).await?;
        publish(tx, tap, task, number, revision, optional).await?;
        if !access.is_empty() {
            let at = crate::board::tick(tx).await?;
            crate::artifact_access::give(tx, tap, access, at).await?;
        }
        optional::came_in(tx, space, task, &was_off).await?;
        let added = lines::approve(tx, space, (task, number), changes).await?;
        if is_another {
            crate::behind::approve(tx, space, task, number, &bindings).await?;
        } else {
            sqlx::query("INSERT INTO change_flags(space,task,publication,line,binding)
                SELECT space,task,?,line,binding FROM change_flags WHERE space=? AND task=? AND publication=?")
                .bind(number).bind(space).bind(task).bind(publication).execute(&mut *tx).await?;
        }
        let approved = (number, revision);
        let flags = match is_another {
            true => begin(tx, tap, task, approved, rollouts, false).await?,
            false => goes_on(tx, space, task, approved, rollouts).await?,
        };
        if let Err(refusal) = flags {
            return Ok(Err(refusal));
        }
        sqlx::query(
            "UPDATE requests SET state='closed', closed_by=?
            WHERE space=? AND task=? AND state='open'",
        )
        .bind(number)
        .bind(space)
        .bind(task)
        .execute(&mut *tx)
        .await?;
        let fenced = fence_all(tx, space, task).await?;
        let unfinished: Vec<String> = sqlx::query_scalar(
            "SELECT phase FROM phase_facts
            WHERE space=? AND task=? AND generation>0 AND accepted=0 ORDER BY position",
        )
        .bind(space)
        .bind(task)
        .fetch_all(&mut *tx)
        .await?;
        for phase in unfinished {
            tell_design(tx, space, task, &phase).await?;
        }
        settle(tx, space, &[task], New::default()).await?;
        Ok(Ok((Published { number, fenced }, added)))
    }
}

/// Each with its version.
pub(crate) async fn open_questions(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
) -> Result<Vec<(String, i64)>> {
    sqlx::query_as("SELECT id,version FROM requests WHERE space=? AND task=? AND state='open'")
        .bind(space)
        .bind(task)
        .fetch_all(tx)
        .await
}

/// The phases of a task that somebody works on, each with its generation.
pub(crate) async fn working(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
) -> Result<Vec<(String, i64)>> {
    sqlx::query_as(
        "SELECT w.phase,w.generation FROM workers w JOIN phases p
        ON p.space=w.space AND p.id=w.phase
        WHERE w.space=? AND p.task=? AND w.state='active'",
    )
    .bind(space)
    .bind(task)
    .fetch_all(tx)
    .await
}

/// Nobody who works on this task can save any more. The Host must stop them.
pub(crate) async fn fence_all(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
) -> Result<Vec<Worker>> {
    let fenced: Vec<(String, i64)> = sqlx::query_as(
        "UPDATE workers SET state='fenced' WHERE space=?1 AND state='active'
        AND phase IN (SELECT id FROM phases WHERE space=?1 AND task=?2)
        RETURNING phase,generation",
    )
    .bind(space)
    .bind(task)
    .fetch_all(tx)
    .await?;
    let fenced = fenced.into_iter().map(|(phase, generation)| Worker {
        space: space.into(),
        phase,
        generation,
    });
    Ok(fenced.collect())
}

/// What the client sent, by which a repeat is known. The pack may have changed since, so nothing else of it
/// counts.
fn what(new: &NewTask<'_>, began: Option<Began<'_>>) -> String {
    let sent = (
        "task",
        new.project,
        new.title,
        new.outcome,
        new.workflow,
        new.design,
    );
    let what = match began {
        None => json(&sent),
        Some(Began::Draft(draft)) => json(&(sent, draft)),
        Some(Began::Thread(thread)) => json(&(sent, thread)),
    };
    match new.initiative {
        None => what,
        Some(initiative) => json(&(what, "in", initiative)),
    }
}

/// The task with its phases, the first revision of its design by `author`, and a plan without waits.
/// Gives its ID and those of the phases in order.
pub(crate) async fn insert(
    tx: &mut SqliteConnection,
    space: &str,
    author: &str,
    new: NewTask<'_>,
) -> Result<(String, Vec<String>)> {
    let id = new_id(tx, "t").await?;
    let number = identities::next_number(tx, space, new.project).await?;
    sqlx::query(
        "INSERT INTO tasks(space,id,project,title,outcome,workflow,snapshot,number)
        VALUES (?,?,?,?,?,?,?,?)",
    )
    .bind(space)
    .bind(&id)
    .bind(new.project)
    .bind(new.title)
    .bind(new.outcome)
    .bind(new.workflow)
    .bind(new.snapshot)
    .bind(number)
    .execute(&mut *tx)
    .await?;
    let limits = crate::task_limits::workflow_limits(tx, space, new.snapshot).await?;
    if !limits.is_empty() {
        sqlx::query("INSERT INTO task_limits(space,task,workflow) VALUES(?,?,?)")
            .bind(space)
            .bind(&id)
            .bind(crate::values::json(&limits))
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("INSERT INTO plans(space,task) VALUES (?,?)")
        .bind(space)
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    if let Some(initiative) = new.initiative {
        sqlx::query("INSERT INTO members(space,task,project,initiative) VALUES (?,?,?,?)")
            .bind(space)
            .bind(&id)
            .bind(new.project)
            .bind(initiative)
            .execute(&mut *tx)
            .await?;
    }
    let line = lines::add(tx, space, &id).await?;
    let mut phases = Vec::new();
    for (position, phase) in (1..).zip(new.phases) {
        let phase_id = new_id(tx, "p").await?;
        sqlx::query(
            "INSERT INTO phases(space,id,project,task,position,name,purpose,proof,
            read_only,review,skills,part_of,shares_agent,designs,parallel,line)
            VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
        )
        .bind(space)
        .bind(&phase_id)
        .bind(new.project)
        .bind(&id)
        .bind(position)
        .bind(phase.name)
        .bind(phase.purpose)
        .bind(phase.proof)
        .bind(phase.read_only)
        .bind(phase.review)
        .bind(json(phase.skills))
        .bind(phase.part_of)
        .bind(phase.shares_agent)
        .bind(phase.designs)
        .bind(phase.parallel)
        .bind((!phase.designs).then_some(&line))
        .execute(&mut *tx)
        .await?;
        phases.push(phase_id);
    }
    optional::insert(tx, space, &id, new.optional, new.advice).await?;
    add_revision(tx, space, author, &id, 1, new.design).await?;
    Ok((id, phases))
}

/// The number of the owner's newest yes to a brief of this task, or 0.
async fn newest_yes(tx: &mut SqliteConnection, space: &str, task: &str) -> Result<i64> {
    sqlx::query_scalar("SELECT coalesce(max(number),0) FROM brief_yes WHERE space=? AND task=?")
        .bind(space)
        .bind(task)
        .fetch_one(tx)
        .await
}

/// Tell one phase which revision is approved now.
pub(crate) async fn tell_design(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    phase: &str,
) -> Result<()> {
    let (number, revision, by): (i64, i64, String) = sqlx::query_as(
        "SELECT number,revision,by FROM publications WHERE space=? AND task=?
        ORDER BY number DESC LIMIT 1",
    )
    .bind(space)
    .bind(task)
    .fetch_one(&mut *tx)
    .await?;
    let change = HostEvent {
        artifact: task,
        kind: DESIGN,
        revision: &format!("r{revision}"),
        value: &number.to_string(),
        author: &by,
        ..HostEvent::default()
    };
    change.send(tx, space, phase).await
}

pub(crate) async fn add_revision(
    tx: &mut SqliteConnection,
    space: &str,
    author: &str,
    task: &str,
    number: i64,
    text: &str,
) -> Result<()> {
    sqlx::query("INSERT INTO revisions(space,task,number,text,author) VALUES (?,?,?,?,?)")
        .bind(space)
        .bind(task)
        .bind(number)
        .bind(text)
        .bind(author)
        .execute(tx)
        .await?;
    Ok(())
}

/// Save the approval of one revision, with what of its workflow is on. What it means for the rest of
/// the task is up to the caller.
pub(crate) async fn publish(
    tx: &mut SqliteConnection,
    tap: Tap<'_>,
    task: &str,
    number: i64,
    revision: i64,
    chosen: &[Choice],
) -> Result<()> {
    sqlx::query("INSERT INTO publications(space,task,number,revision,by) VALUES (?,?,?,?,?)")
        .bind(tap.space)
        .bind(task)
        .bind(number)
        .bind(revision)
        .bind(tap.owner)
        .execute(&mut *tx)
        .await?;
    optional::choose(tx, tap.space, task, number, chosen).await
}

/// The project of a task, or `None` if there is no such task.
pub(crate) async fn project_of(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
) -> Result<Option<String>> {
    sqlx::query_scalar("SELECT project FROM tasks WHERE space=? AND id=?")
        .bind(space)
        .bind(task)
        .fetch_optional(tx)
        .await
}
