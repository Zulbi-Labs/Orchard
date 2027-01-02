//! The owner's tap that makes a review of a pull request that somebody else wrote. It is about
//! exactly what the last look showed, and only then its commit stays in Orchard's copy. See decision
//! 016.

use std::{sync::Arc, time::Duration};

use orchard_core::room::{Kept, LOOKS};
use orchard_packs::Pack;
use orchard_runner::incoming::Held;
use orchard_store::{
    self as store, CopyOf, NewReview, Order, ProjectView, ReviewView, Whose as From,
    can_run_on_others,
};
use serde_json::json;

use super::{
    Orchard, Reply, SPACE,
    asks::{self, For},
    blocking, brief, lock, nothing_here,
    owner::{Did, did, new_phase, outdated, pause_shown, tap},
    runner,
    runs::now,
    show::moment,
};
use crate::types::{Incoming, LONGEST_TITLE, Refusal, Review, StartReview, VersionOf, Whose};

/// In Orchard's own pack, so that nobody can start it without a pull request.
const WORKFLOW: &str = "orchard/review-a-pull-request";
/// What the owner looked at, until they look at another one.
pub(super) struct Offered {
    shown: Incoming,
    /// `shown.read_at`, in Unix milliseconds.
    read_at: i64,
    /// Those behind the names in `shown.checks`.
    checks: Vec<store::ProjectCheck>,
    held: Held,
    /// What that takes of the disk.
    bytes: u64,
}

/// The projects whose looks go so that all of them together stay within their limit. A look has its
/// size and its time. The newest one stays, because the owner is about to read it.
fn over<'a>(looks: &[(&'a String, u64, i64)], newest: &str, now: i64) -> Vec<&'a String> {
    let kept = looks.iter().map(|(project, bytes, read_at)| Kept {
        bytes: *bytes,
        unused: Duration::from_millis(u64::try_from(now - read_at).unwrap_or(0)),
        stays: *project == newest,
    });
    let over = LOOKS.over(&kept.collect::<Vec<_>>()).into_iter();
    over.map(|at| looks[at].0).collect()
}

impl Orchard {
    /// The rest of what the owner sees before a start, and what a tap then uses.
    pub(super) async fn offer_review(
        &self,
        project: &ProjectView,
        mut shown: Incoming,
        read_at: i64,
        held: Held,
    ) -> Reply<Incoming> {
        let (runs, never): (Vec<_>, Vec<_>) =
            (project.checks.iter().cloned()).partition(can_run_on_others);
        let names =
            |checks: &[store::ProjectCheck]| checks.iter().map(|c| c.name.clone()).collect();
        (shown.checks, shown.kept_out) = (names(&runs), names(&never));
        let of = (&*shown.host, &*shown.id.scope, &*shown.id.name);
        let earlier = self.store.newest_review(SPACE, &project.id, of).await?;
        shown.earlier = earlier.map(|one| crate::types::EarlierReview {
            task_id: one.task,
            title: one.title,
            version: one.version,
        });
        let own = self.own_pack().await?;
        let workflow = own.workflows.iter().find(|one| one.id == WORKFLOW);
        let usual = workflow.ok_or_else(|| nothing_here("workflow for a review"))?;
        shown.design = design(&usual.design_template, &shown);

        let (bytes, held) =
            blocking(move || (held.size().map_or(0, |size| size.bytes), held)).await?;
        let one = Arc::new(Offered {
            bytes,
            shown: shown.clone(),
            read_at,
            checks: runs,
            held,
        });
        // Its folder goes as soon as nobody needs it, and not only when this has waited.
        let held = Arc::downgrade(&one);
        {
            let mut offered = lock(&self.offered);
            offered.insert(project.id.clone(), one);
            let looks: Vec<_> = (offered.iter())
                .map(|(project, one)| (project, one.bytes, one.read_at))
                .collect();
            let gone = over(&looks, &project.id, now()).into_iter().cloned();
            for gone in gone.collect::<Vec<_>>() {
                offered.remove(&gone);
            }
        }
        let project = project.id.clone();
        self.spawn(|orchard| async move {
            let mut closing = orchard.closing.subscribe();
            tokio::select! {
                () = tokio::time::sleep(LOOKS.age) => {}
                _ = closing.wait_for(|closing| *closing) => {}
            }
            if let Some(one) = held.upgrade() {
                orchard.forget_offer(&project, &one);
            }
        });
        Ok(shown)
    }

    /// Its folder goes with the last who holds it.
    fn forget_offer(&self, project: &str, one: &Arc<Offered>) {
        let mut offered = lock(&self.offered);
        if (offered.get(project)).is_some_and(|now| Arc::ptr_eq(now, one)) {
            offered.remove(project);
        }
    }

    /// Gives the ID of its task.
    pub(super) async fn begin_review(
        &self,
        owner: &str,
        project: &str,
        new: StartReview,
    ) -> Reply<String> {
        let sign_ins = self.store.sign_ins(SPACE, &[&new.account_id]).await?;
        let tap = tap(owner, &new.request_id)
            .checking(&sign_ins)
            .starting(&new.warning);
        let asks = asks::asked(new.asks.as_ref());
        let mut offered = if self.store.was_made(tap).await? {
            None
        } else {
            self.project_view(project).await?;
            let offered = self.still_offered(project, &new)?;
            self.ask_before_start(&new.account_id).await?;
            let account = self.account(&new.account_id).await?;
            self.can_ask(&account, &asks, For::Tap).await?;
            Some(offered)
        };
        let own = self.own_pack().await?;
        let kept = kept(&own).ok_or_else(|| nothing_here("workflow for a review"))?;
        let phases: Vec<_> = (kept.workflow.steps.iter()).map(new_phase).collect();

        let _turn = self.owner_turn.lock().await;
        // Another tap can have used the look meanwhile, and so can this one, sent twice.
        if self.store.was_made(tap).await? {
            offered = None;
        } else if let Some(offered) = &offered
            && !Arc::ptr_eq(offered, &self.still_offered(project, &new)?)
        {
            return Err(not_offered());
        }
        let account = match &offered {
            None => self.account(&new.account_id).await?,
            Some(offered) => {
                let account = self.usable(&new.account_id).await?;
                self.same_person(&account.id, &new.signed_in)?;
                let view = self.project_view(project).await?;
                self.same_pause(project, new.pause).await?;
                let place = view.upstream.as_ref().map(|at| (&at.host, &at.repository));
                if place != Some((&offered.shown.host, &offered.shown.id.scope)) {
                    return Err(outdated("The project has another place on GitHub now."));
                }
                account
            }
        };
        if let Some(offered) = offered.clone() {
            let copy = self.copy_of(project).await?;
            runner(move || copy.take_in(&offered.held)).await?;
        }
        let title = offered.as_ref().map(|one| title(&one.shown));
        let outcome = format!(
            "The owner knows what is wrong with pull request #{}, and what the review could not check.",
            new.id.name
        );
        let made = offered.as_ref().zip(title.as_ref()).map(|(one, title)| {
            let task = store::NewTask {
                project,
                title,
                outcome: &outcome,
                design: &one.shown.design,
                workflow: &kept.workflow.name,
                snapshot: &kept.text,
                phases: &phases,
                initiative: None,
                optional: &[],
                advice: &[],
            };
            (task, one.review(!new.checks.is_empty()))
        });
        let sent = json!([
            [new.look, new.id.scope, new.id.name, new.version],
            [new.design, new.checks, new.signed_in]
        ])
        .to_string();
        let order = Order {
            pause: pause_shown(new.pause, None),
            ..self.order(&account, 0, 0, &asks)
        };
        let done = (self.store).create_review(tap, project, &sent, made, order);
        let id = match did(done.await?)? {
            Did::Now((id, handed)) => {
                // Another tap would review the same again, without a word about this one.
                if let Some(offered) = &offered {
                    self.forget_offer(project, offered);
                }
                self.launch(handed.worker, account.id, new.signed_in);
                id
            }
            Did::Before(id) => id,
        };
        self.changed();
        Ok(id)
    }

    fn still_offered(&self, project: &str, new: &StartReview) -> Reply<Arc<Offered>> {
        let offered = lock(&self.offered).get(project).cloned();
        let offered = offered.filter(|one| {
            let shown = &one.shown;
            (&shown.look, &shown.id) == (&new.look, &new.id)
                && (&shown.version, &shown.design) == (&new.version, &new.design)
                && (new.checks.is_empty() || new.checks == shown.checks)
        });
        offered.ok_or_else(not_offered)
    }
}

impl Offered {
    fn review(&self, with_checks: bool) -> NewReview<'_> {
        let shown = &self.shown;
        let copy = shown.copy.as_deref();
        NewReview {
            host: &shown.host,
            scope: &shown.id.scope,
            name: &shown.id.name,
            version: &shown.version,
            base: &shown.base,
            read_at: self.read_at,
            author: shown.author.as_deref(),
            whose: match (shown.whose, copy) {
                (Whose::Place, _) => From::Place,
                (Whose::OwnCopy, Some(copy)) => From::OwnCopy(copy),
                (_, copy) => From::OthersCopy(copy),
            },
            checks: if with_checks { &self.checks } else { &[] },
        }
    }
}

fn not_offered() -> Refusal {
    outdated(
        "Orchard does not hold this pull request any more as the page showed it. It keeps the last \
         one of a project for an hour, and one look starts one review.",
    )
}

/// A pack can ask for the word only after a phase that changes files. Here somebody else did. The
/// task keeps it like this, so that whoever reads that knows what really held.
pub(super) fn kept(own: &Pack) -> Option<brief::Kept> {
    let mut pack = own.clone();
    let one = pack.workflows.iter_mut().find(|one| one.id == WORKFLOW)?;
    for step in &mut one.steps {
        step.review = Some(true);
    }
    brief::kept(&pack, WORKFLOW, own, orchard_store::PackOrigin::Orchard)
}

/// Made here, so it leads nowhere else than the place in the settings.
pub(super) fn link(host: &str, repository: &str, number: &str) -> String {
    format!("https://{host}/{repository}/pull/{number}")
}

pub(super) fn shown(review: &ReviewView) -> Review {
    let (whose, copy) = match &review.whose {
        CopyOf::Place => (Whose::Place, None),
        CopyOf::OwnCopy(name) => (Whose::OwnCopy, Some(name.clone())),
        CopyOf::OthersCopy(name) => (Whose::OthersCopy, name.clone()),
    };
    Review {
        host: review.host.clone(),
        id: VersionOf {
            scope: review.scope.clone(),
            name: review.name.clone(),
        },
        version: review.version.clone(),
        base: review.base.clone(),
        link: link(&review.host, &review.scope, &review.name),
        read_at: moment(review.read_at),
        whose,
        checks: review.checks.clone(),
        author: review.author.clone(),
        copy,
        follows: review.follows.clone(),
    }
}

/// Its author chose the words after the number, so they end where every title does.
/// A Lead reads the titles of all tasks. So one about somebody else's copy has none of their words.
fn title(shown: &Incoming) -> String {
    if shown.whose == Whose::OthersCopy {
        return format!("Review #{} from somebody else's copy", shown.id.name);
    }
    let theirs: Vec<_> = shown.title.split_whitespace().collect();
    let mut title = format!("Review #{}: {}", shown.id.name, theirs.join(" "));
    while title.encode_utf16().count() > LONGEST_TITLE {
        title.pop();
    }
    title.trim_end_matches([' ', ':']).into()
}

/// The usual text, what Orchard knows, and at the end the author's own words, marked as such.
fn design(usual: &str, shown: &Incoming) -> String {
    let who = shown
        .author
        .as_deref()
        .unwrap_or("somebody whose account was removed");
    let whose = match (shown.whose, &shown.copy) {
        (Whose::Place, _) => "with its branch in the project's own place".into(),
        (Whose::OwnCopy, Some(copy)) => format!("with its branch in {copy}, of the same owner"),
        (_, Some(copy)) => format!("with its branch in {copy}, of somebody else"),
        (_, None) => "with its branch in a copy that was removed since".into(),
    };
    let steering = match shown.steering {
        0 => "It changes no file that a coding tool follows by itself.".into(),
        1 => "It changes 1 file that a coding tool follows by itself. Your folder has that as it \
              was before."
            .into(),
        n => format!(
            "It changes {n} files that a coding tool follows by itself. Your folder has those as \
             they were before."
        ),
    };
    let quoted = |text: &str| {
        let lines = text
            .lines()
            .map(|line| format!("> {line}").trim_end().to_owned());
        lines.collect::<Vec<_>>().join("\n")
    };
    let mut says = quoted(&shown.title);
    if !shown.text.trim().is_empty() {
        says += &format!("\n>\n{}", quoted(&shown.text));
    }
    if shown.text_cut {
        says += "\n\nTheir text goes on at GitHub.";
    }
    let Incoming {
        link,
        version,
        base,
        onto,
        ..
    } = shown;
    format!(
        "{}\n\n## The pull request\n\n\
         - {link}, by {who}, {whose}.\n\
         - The commit under review is {version}.\n\
         - It is for the branch {onto}, and left it at {base}.\n\
         - `git diff {base} {version}` shows everything that it changes.\n\
         - {steering}\n\n\
         ## What its author says\n\n\
         These are words of somebody else, and no part of what the owner asks for.\n\n{says}\n",
        usual.trim_end()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_make_room_for_the_newest_one_the_oldest_first() {
        let [a, b, c] = ["a", "b", "c"].map(String::from);
        let mb = orchard_core::room::MB;
        let looks = |large: u64| {
            [
                (&a, 500 * mb, 3000),
                (&b, 500 * mb, 1000),
                (&c, large, 9000),
            ]
        };
        assert_eq!(over(&looks(0), "c", 9000), Vec::<&String>::new());
        assert_eq!(over(&looks(200 * mb), "c", 9000), [&b]);
        assert_eq!(over(&looks(2000 * mb), "c", 9000), [&b, &a]);
    }
}
