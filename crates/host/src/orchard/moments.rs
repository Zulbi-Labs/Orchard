//! Tells the artifact types what happened to a task of something that they know. An answer is a draft for the
//! owner, and nothing waits for it.

use std::{collections::BTreeMap, sync::Arc, time::Duration};

use orchard_packs::{AtMoment, Moment};
use orchard_store::{KindProposes, MomentView};

use super::{
    Orchard, Reply, SPACE, acting::words, kinds::Known, nothing_here, runs::now, show::moment,
};

/// A program that gave no answer is asked again by nobody else.
const AGAIN: Duration = Duration::from_secs(60);

impl Orchard {
    pub(super) async fn tell_the_kinds(self) {
        let mut closing = self.closing.subscribe();
        loop {
            if let Err(refusal) = self.tell_moments().await {
                eprintln!("The artifact types could not be told: {}", refusal.message);
            }
            tokio::select! {
                () = self.moments_soon.notified() => {}
                () = tokio::time::sleep(AGAIN) => {}
                _ = closing.wait_for(|closing| *closing) => return,
            }
        }
    }

    async fn tell_moments(&self) -> Reply<()> {
        let waiting = self.store.moments(SPACE, now()).await?;
        if waiting.is_empty() {
            return Ok(());
        }
        let all = self.all_kinds().await?;
        let mut of_kinds: BTreeMap<_, Vec<_>> = BTreeMap::new();
        let mut unwanted = Vec::new();
        for one in waiting {
            // The word of an artifact type that is not there, or has other files, comes with the owner's yes.
            let Some(known) = all.named(&one.kind) else {
                continue;
            };
            let named = Moment::ALL.into_iter().find(|it| it.name() == one.name);
            match named.filter(|it| known.kind.moments.contains(it)) {
                None => unwanted.push(one.number),
                Some(named) if known.may_run() => {
                    let of_kind = of_kinds.entry(one.kind.clone()).or_default();
                    of_kind.push((named, one));
                }
                Some(_) => {}
            }
        }
        if !unwanted.is_empty() {
            self.store.forget_moments(SPACE, &unwanted).await?;
        }
        // Side by side, so that one slow program holds up no other.
        let mut told = Vec::new();
        for known in all.known {
            let Some(of_kind) = of_kinds.remove(&known.kind.name) else {
                continue;
            };
            told.push(self.spawn(|orchard| async move {
                for (named, one) in of_kind {
                    if let Err(refusal) = orchard.tell_one(&known, named, &one).await {
                        let name = &known.kind.name;
                        eprintln!("{name} could not be told: {}", refusal.message);
                    }
                }
            }));
        }
        for one in told {
            let _ = one.await;
        }
        Ok(())
    }

    async fn tell_one(&self, known: &Arc<Known>, named: Moment, one: &MomentView) -> Reply<()> {
        if !(self.store.begin_moment(SPACE, one.number, now()).await?) {
            return Ok(());
        }
        let there = self.store.artifact(SPACE, &one.artifact).await?;
        let there = there.ok_or_else(|| nothing_here("artifact"))?.artifact;
        let settings = known.settings_in(known.place(&there));
        let told = one.clone();
        let asked = self.ask_kind(known, move |kind, ask| {
            let phase = told.phase.as_ref().map(|(id, name)| (&**id, &**name));
            let at = AtMoment {
                id: &format!("moment-{}", told.number),
                moment: named,
                at: &moment(told.at),
                task: (&told.task, &told.task_title),
                phase,
                commit: told.commit.as_deref(),
                artifact: &told.theirs,
                version: &told.version,
                settings: &settings,
            };
            kind.at_moment(ask, &at)
        });
        let said = match asked.await {
            Ok(Ok(proposed)) => Ok(proposed),
            Ok(Err(problem)) => Err(problem.why.to_string()),
            Err(why) => Err(why),
        };
        // Whoever stops Orchard says nothing about the artifact type.
        if self.is_closing() {
            let again = self.store.moment_was_not_told(SPACE, one.number);
            return Ok(again.await?);
        }
        let proposed = match said {
            Ok(proposed) => proposed,
            Err(why) => {
                let name = &known.kind.name;
                eprintln!("{name} gave no answer about {}: {why}", named.name());
                self.store.moment_failed(SPACE, one.number, now()).await?;
                return Ok(());
            }
        };
        let there = self.store.artifact(SPACE, &one.artifact).await?;
        let there = there.ok_or_else(|| nothing_here("artifact"))?.artifact;
        let nameable = self.nameable(&one.artifact).await?;
        let proposed = proposed.into_iter().filter_map(|new| {
            // The artifact type knows nothing of what is different for the owner, such as that this is hidden or
            // that something else stands in for it and has other inputs.
            let action = known.action_at(&there, &new.action)?;
            if action.rests.is_some() {
                return None;
            }
            let mut given = action.given(&new.input);
            let input = action
                .attribute(&mut given, super::acting::posting_name(&there).as_deref())
                .and_then(|()| nameable.check(&action, &given));
            let input = match input.and_then(|()| action.sent(&given, &one.version)) {
                Ok(input) => input,
                Err(why) => {
                    eprintln!("{} proposed what cannot be: {why}", known.kind.name);
                    return None;
                }
            };
            Some(KindProposes {
                words: words(&action, &input, there.acts_as.clone()),
                action: new.action,
                input,
                why: new.why,
            })
        });
        let proposed: Vec<_> = proposed.collect();
        let of_kind = known.of_kind(&there);
        let kept = (self.store).keep_proposals(SPACE, one, &proposed, &of_kind, now());
        kept.await?;
        self.changed();
        Ok(())
    }
}
