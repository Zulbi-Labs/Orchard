//! What is checked before the first worker of a phase. The owner's tap on Start and a start that
//! they approved beforehand both go through here, so a check that is added counts for both. The
//! store checks the rest in the transaction that makes the worker.

use std::collections::BTreeSet;

use orchard_core::phase::{Blocker, Status};
use orchard_store::{AccountView, Refusal as No, TaskView};

use super::{Orchard, Reply, brief, owner::refused, projects::Head};
use crate::types::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum StartedBy {
    /// They look at the page, which says when the tool answered last. So a good answer from a
    /// moment ago will do.
    Tap,
    /// Nobody looks. The tool has to say right now that it is as the owner approved it.
    Itself,
}

pub(super) struct Checked {
    head: Head,
    foreign: Option<String>,
}

/// What a first worker starts with, as it is under the owner's turn.
pub(super) struct Ready {
    pub view: TaskView,
    pub position: usize,
    pub account: AccountView,
    pub base: String,
    /// The results that the worker is told about.
    pub earlier: BTreeSet<Id>,
}

impl Orchard {
    /// What only the repositories and the tool know. This can take long, so call it before any
    /// lock. Gives where new work starts now, for [`Self::ready_to_start`].
    pub(super) async fn look_before_first(
        &self,
        phase: &str,
        account: &str,
        by: StartedBy,
    ) -> Reply<Option<Checked>> {
        let (view, position) = self.phase_in_task(phase).await?;
        // What is known already comes first, so that no tool is asked for nothing.
        told(&view, position)?;
        if let StartedBy::Itself = by
            && let Some(why) = self.tools.just_said_no(account)
        {
            // Or a tool that is signed out would be asked again after every change here.
            return Err(Refusal::new(Problem::Blocked, why));
        }
        match by {
            StartedBy::Tap => {
                let asked = self.ask_before_start(account);
                let (head, asked) = tokio::join!(self.look_and_read(&view, position, by), asked);
                asked.and(head)
            }
            StartedBy::Itself => {
                let head = self.look_and_read(&view, position, by).await?;
                // Before the tool, so that it is not asked for nothing again and again.
                let (view, position) = self.phase_in_task(phase).await?;
                let start = head
                    .as_ref()
                    .and_then(|checked| checked.head.commit.as_ref().ok());
                if let Some(base) = view.phases[position].base.as_ref().or(start) {
                    self.has_its_merges(&view, position, base, None).await?;
                }
                self.ask_right_now(account).await?;
                Ok(head)
            }
        }
    }

    /// Whoever waited for a merge needs its code. So a phase that would start without it does not
    /// start by itself. If nobody can tell, the owner is asked once, and their tap on Start answers
    /// for the phases that build on it. `seen` is what stood beside the owner's yes about that.
    pub(super) async fn has_its_merges(
        &self,
        view: &TaskView,
        position: usize,
        base: &str,
        seen: Option<&str>,
    ) -> Reply<()> {
        let project = self.project_view(&view.summary.project).await?;
        let without = self.without(view, position, base, &project).await?;
        without.map_or(Ok(()), |without| without.may_start_itself(seen))
    }

    /// The merges come first. If one is found that came after the page, the base branch is read
    /// after it, and the commit on the page is an older one.
    async fn look_and_read(
        &self,
        view: &TaskView,
        position: usize,
        by: StartedBy,
    ) -> Reply<Option<Checked>> {
        let attempt = self.attempt(view, by);
        self.look_before_start(view, &attempt).await?;
        if view.phases[position].base.is_some() {
            return Ok(None);
        }
        let project = self.project_view(&view.summary.project).await?;
        let head = self.newest_base(&project, &attempt).await?;
        let mut foreign = None;
        if view.begins(position)
            && let Some(one) =
                super::newer::below(view, position).and_then(|line| line.foreign_merge())
            && let Ok(start) = &head.commit
        {
            self.contains_merge(&project, one, start).await?;
            foreign = Some(one.0.id.clone());
        }
        Ok(Some(Checked { head, foreign }))
    }

    /// Everything again under the owner's turn, without waiting for anybody. `head` is from
    /// [`Self::look_before_first`].
    pub(super) async fn ready_to_start(
        &self,
        phase: &str,
        account: &str,
        head: Option<Checked>,
        seen: Option<&str>,
    ) -> Reply<Ready> {
        let (view, position) = self.phase_in_task(phase).await?;
        if view.summary.phases[position].status == Status::LeftOut {
            return Err(refused(No::PhaseLeftOut));
        }
        let account = self.usable_for(account, seen).await?;
        let base = view.phases[position].base.clone();
        // Only a first phase starts at the base branch, and the first one after the design does too.
        let base = match head.filter(|_| base.is_none() && view.begins(position)) {
            Some(Checked { head, foreign }) => {
                let commit = head.commit?;
                let now =
                    super::newer::below(&view, position).and_then(|line| line.foreign_merge());
                if now.map(|(sent, _)| &sent.id) != foreign.as_ref() {
                    return Err(Refusal::new(
                        Problem::Outdated,
                        "What this builds on has changed. Look again.",
                    ));
                }
                let project = self.project_view(&view.summary.project).await?;
                if (&head.base, &head.upstream) != (&project.base, &project.upstream) {
                    let why = "Where this project's work starts was changed a moment ago. Look \
                               again and then start.";
                    return Err(Refusal::new(Problem::Outdated, why));
                }
                Some(commit)
            }
            None => base,
        };
        let base = base.ok_or_else(|| refused(No::PhaseBlocked(Blocker::PreviousPhase)))?;
        let earlier = told(&view, position)?;
        Ok(Ready {
            view,
            position,
            account,
            base,
            earlier,
        })
    }
}

/// The results that a worker of this phase is told about.
pub(super) fn told(view: &TaskView, position: usize) -> Reply<BTreeSet<Id>> {
    let snapshot = brief::snapshot(view)?;
    let told = brief::told_about(view, position, &snapshot);
    Ok(told.map(|(.., result)| result.id.clone()).collect())
}
