use orchard_store::{self as store, Tap, TaskView};

use super::{Orchard, Reply, SPACE, show};
use crate::{orchard::needs_person::Grants, types::*};

impl Orchard {
    pub(super) async fn review_permission(
        &self,
        tap: Tap<'_>,
        made: bool,
        reviews: Option<HandleReviews>,
    ) -> Reply<Option<store::ReviewPermission>> {
        let known_as = match &reviews {
            Some(choice) if !made => self.confirm_sign_in(tap, &choice.account_id).await?,
            _ => None,
        };
        Ok(reviews.map(|choice| store::ReviewPermission {
            builder: choice.phase_id,
            account: choice.account_id,
            known_as,
            reviewers: choice.reviewers,
            starts: choice.starts,
            rounds: choice.rounds,
            repair: choice.repair,
            answer: choice.answer,
        }))
    }

    pub(super) async fn show_review_repairs(
        &self,
        view: &TaskView,
        shown: &mut Task,
        grants: &mut Grants,
    ) -> Reply<()> {
        let repairs = self.store.repair_history(SPACE, &view.summary.id).await?;
        for repair in &repairs {
            grants.repair(&repair.phase, repair.generation);
        }
        shown.review_repairs = (!repairs.is_empty()).then(|| {
            repairs
                .into_iter()
                .map(|one| {
                    let step = view.summary.phases.iter().find(|p| {
                        p.id == one.phase
                            && p.run
                                .as_ref()
                                .is_some_and(|r| r.generation == one.generation)
                    });
                    let waiting = step
                        .and_then(|p| p.after_limit.as_ref())
                        .is_some_and(|limit| {
                            matches!(limit.next, store::NextAfterLimit::GoesOn(_))
                        });
                    let earlier = step
                        .filter(|p| {
                            !one.taken_over
                                && matches!(
                                    p.status,
                                    orchard_core::phase::Status::Stopped
                                        | orchard_core::phase::Status::Continue
                                )
                        })
                        .and_then(|_| {
                            view.phases
                                .iter()
                                .find(|p| p.id == one.phase && p.blocked.is_none())
                        })
                        .map(|p| EarlierRepairResult {
                            result_id: one.previous,
                            generation: one.generation,
                            save: p.save.as_ref().map_or(0, |s| s.number),
                        });
                    ReviewRepair {
                        why: view
                            .summary
                            .missed_replies
                            .get(&one.seq)
                            .cloned()
                            .or_else(|| step.and_then(|p| p.repair_stop).map(str::to_owned)),
                        earlier,
                        accepted_at: one.accepted_at,
                        owner: one.owner,
                        head: one.head,
                        attempt: one.attempt,
                        writer: one.writer,
                        request: one.request,
                        state: if waiting && one.state == "Repair stopped" {
                            "Waiting for the limit to reset".into()
                        } else {
                            one.state
                        },
                        draft: one.draft,
                    }
                })
                .collect()
        });
        let drafts = self.store.draft_right(SPACE, &view.summary.id).await?;
        shown.drafts = drafts.map(|one| AllowsDrafts {
            reviews: one.reviews.map(|right| HandleReviews {
                phase_id: right.builder,
                account_id: right.account,
                reviewers: right.reviewers,
                starts: right.starts,
                rounds: right.rounds,
                repair: right.repair,
                answer: right.answer,
            }),
            number: one.number,
            says: one.says,
            by: one.by,
            at: show::moment(one.at),
        });
        Ok(())
    }
}
