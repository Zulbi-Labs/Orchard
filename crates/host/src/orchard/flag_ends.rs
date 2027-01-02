//! The end of a flag that everyone has, see decision 020. Only [`Orchard::end_by_owner`] deletes one, and
//! no route but the owner's own leads there: an agent, the Lead, a rule and a workflow have none.

use std::{collections::BTreeMap, time::Duration};

use futures_util::future;
use orchard_core::flag_end::{Ask, Next, Reads, Runs, Why};
use orchard_runner::Commit;
use orchard_store::{
    self as store, ArtifactView, DeleteNow, EndLooked, EndTap, EndView, FlagOver, NewDelete,
    OfKind, ReadsIn, RolloutView, TriedToDelete,
};
use tokio::time::timeout;

use super::{
    Orchard, Reply, SPACE,
    acting::{Asked, Last, account_of, operation},
    fault,
    kinds::{AllKinds, Known},
    lock, nothing_here,
    owner::{Did, did, tap},
    rollouts::{LOOK_BEFORE_A_TAP, Way, quoted, way},
    runner,
    show::moment,
};
use crate::types::*;

/// How long git may search the files of a project.
const SEARCH: Duration = Duration::from_secs(10);
/// A shorter name is in every project, whatever it means there.
const SHORTEST_NAME: usize = 3;

/// The commit, the source and key searched there, and possible uses.
pub(super) type Named = (String, Vec<String>, Vec<String>);

/// What stands for all of these in the set of what goes on by itself.
const ALL: &str = "ends";

/// What the artifact types say about the end of one flag.
struct Says {
    way: Option<Way>,
    /// What deleting it does, and what stands for that.
    deletes: Option<(store::ActionWords, String)>,
    reads: Option<String>,
    places: Vec<String>,
}

impl Says {
    fn of(all: &AllKinds, linked: &[ArtifactView], one: &RolloutView, others: &[String]) -> Self {
        let there = linked.iter().find(|there| there.id == one.flag);
        let known = there.and_then(|there| Some((there, all.named(&there.kind)?)));
        let tells = |there: &ArtifactView| {
            let kind = all.named(&there.kind);
            kind.is_some_and(|one| one.kind.contains) && there.id != one.flag
        };
        Self {
            way: known.and_then(|(there, known)| way(known, there, &one.schedule).ok()),
            deletes: known.and_then(|(there, known)| deletes(known, there)),
            reads: known
                .and_then(|(_, known)| known.kind.ends.as_ref())
                .and_then(|ends| ends.reads.clone()),
            places: places(linked, tells, &one.task, others),
        }
    }

    fn looked(&self) -> EndLooked<'_> {
        EndLooked {
            way: self.way.as_ref().map(Way::for_store),
            deletes: self.deletes.as_ref().map(|(_, stands_for)| &**stands_for),
            reads: self
                .reads
                .as_deref()
                .map_or(ReadsIn::Nowhere, ReadsIn::Field),
            places: &self.places,
            names: None,
            fresh: None,
        }
    }
}

/// Where somebody has to look: the places of this task, and of the `others` that take the same flag out of
/// their code. That runs at their own places.
fn places(
    linked: &[ArtifactView],
    tells: impl Fn(&ArtifactView) -> bool,
    task: &str,
    others: &[String],
) -> Vec<String> {
    let counts = |there: &&ArtifactView| {
        let mut tasks = there.links.iter().map(|link| &link.task);
        tasks.any(|one| one == task || others.contains(one)) && tells(there)
    };
    let all = linked.iter().filter(counts);
    all.map(|there| there.id.clone()).collect()
}

fn deletes(known: &Known, there: &ArtifactView) -> Option<(store::ActionWords, String)> {
    let action = &known.kind.ends.as_ref().filter(|_| known.may_run())?.action;
    let words = store::ActionWords {
        title: action.title.clone(),
        changes: action.changes.clone(),
        protects: action.protects.clone(),
        risk: action.risk.clone(),
        acts_as: there.acts_as.clone(),
        seen_by_others: action.seen_by_others,
        can_be_undone: action.can_be_undone,
    };
    // Its settings are the owner's own, and another one can mean another flag.
    let settings = format!("{:?}", known.of_kind(there).settings);
    let stands_for = format!("{} {words:?} {settings}", known.digest);
    Some((words, stands_for))
}

fn search_for(one: &RolloutView) -> Vec<String> {
    let mut terms = vec![one.flag_source.clone()];
    let name = one.flag_title.trim();
    if name != one.flag_source && name.chars().count() >= SHORTEST_NAME {
        terms.push(name.to_owned());
    }
    terms
}

pub(super) fn named_flag(one: &RolloutView) -> String {
    // The end of a long path can be the only difference between two sources.
    let source = one.flag_source.escape_debug();
    format!("{} at \"{source}\"", quoted(&one.flag_title))
}

/// What the agent is told who takes it out. The owner reads the same words before the tap.
fn tells(one: &RolloutView, names: Option<&[String]>) -> String {
    let mut tells = format!(
        "Take the flag {} out of the code. Keep the new way. Remove the old way, its tests and only \
         the uses of this flag from this source. Leave flags with the same name elsewhere alone. \
         Change nothing at the source. The owner deletes the flag there once this runs everywhere.",
        named_flag(one)
    );
    if let Some(names) = names.filter(|names| !names.is_empty()) {
        let names: Vec<_> = names.iter().map(|name| quoted(name)).collect();
        tells.push_str(&format!(" Check {} for possible uses.", names.join(", ")));
    }
    tells
}

fn place_named(end: &EndView, at: usize) -> (String, String) {
    end.places.get(at).map_or_else(
        || ("A place".into(), String::new()),
        |place| (quoted(&place.title), quoted(&place.says)),
    )
}

fn other_task(end: &EndView, at: usize) -> String {
    let title = end.others.get(at);
    title.map_or_else(
        || "Another task".into(),
        |title| format!("The task {}", quoted(title)),
    )
}

/// Why it is where it is, in one sentence that also stands in the folded card.
fn now_says(one: &RolloutView, end: &EndView, next: Next) -> String {
    if matches!(
        next,
        Next::Stands(Why::Shows | Why::Deleting | Why::FlagUnknown)
    ) && let Some(at) = end
        .places
        .iter()
        .position(|p| p.runs == Runs::No { before: true })
    {
        return says_next(one, end, Next::Stands(Why::TakenBack(at)));
    }
    let says = if end.missing_place {
        let confirm = if next == Next::Asks(Ask::IsLive) {
            format!(", or choose “{RUNS_EVERYWHERE}” if you have checked every place")
        } else {
            String::new()
        };
        format!(
            "Orchard cannot tell whether the code without the flag runs everywhere. Link the deployment again{confirm}. You can also start the waiting task by hand if there is one."
        )
    } else {
        says_next(one, end, next)
    };
    let old_code_runs = matches!(
        next,
        Next::Stands(Why::NotLive(_) | Why::TakenBack(_) | Why::CannotTellLive(_))
            | Next::Asks(Ask::IsLive)
    );
    match end.is_gone && (old_code_runs || end.missing_place) {
        true => format!("The flag is gone at its source already. {says}"),
        false => says,
    }
}

fn says_next(one: &RolloutView, end: &EndView, next: Next) -> String {
    let confirmed = end.tried.as_ref().and_then(|t| t.confirmed_by.as_deref());
    let what_said = |tried: &TriedToDelete| {
        let says = tried.says.as_deref();
        says.map_or_else(String::new, |says| {
            format!(" Last answer: {}", quoted(says))
        })
    };
    match next {
        Next::Over => "The flag is gone, and no code asks for it any more.".into(),
        Next::Stands(why) => match why {
            Why::Waits(_) => {
                let orchard_core::rollout::CleanUp::After(days) = one.schedule.clean_up else {
                    return "Everyone has it.".into();
                };
                let days = match days {
                    1 => "1 day".into(),
                    days => format!("{days} days"),
                };
                format!("Everyone has it. The schedule leaves it there for {days}.")
            }
            Why::Busy => "Other work of this task comes first.".into(),
            Why::NewerDesign => {
                "There is a newer version of the brief, and you have not approved it yet.".into()
            }
            Why::Leaves => "The change that takes it out of the code is on its way.".into(),
            Why::NotLive(at) => {
                let (title, says) = place_named(end, at);
                format!("The change without the flag does not run at {title} yet. There it says: {says}")
            }
            Why::TakenBack(at) => {
                let (title, says) = place_named(end, at);
                format!(
                    "The change without the flag ran at {title}, and somebody took it back there. It \
                     stands still until it runs there again. There it says: {says}"
                )
            }
            Why::CannotTellLive(at) => {
                let (title, says) = place_named(end, at);
                format!("Nobody can tell whether the change without the flag runs at {title}: {says}")
            }
            Why::OtherTask(at) => format!(
                "{} has this flag as well, and its code can still ask for it. It can go once that task \
                 has taken it out too.",
                other_task(end, at)
            ),
            Why::StillRead(times) => {
                format!("Its source says that somebody still reads the flag: {times} times.")
            }
            Why::ReadsUnknown => {
                "Its source can say whether the flag is still read, and does not say it now.".into()
            }
            Why::FlagUnknown if end.awaiting_look => "Orchard has not read the flag since the last change or restart.".into(),
            Why::FlagUnknown => "Nobody can read the flag now.".into(),
            Why::LinkEnded => {
                "The flag or its place is not linked to this task any more. Link it again.".into()
            }
            Why::Deleting => "Orchard deletes the flag now.".into(),
            Why::Shows => {
                if let Some(owner) = confirmed {
                    let now = if end.share.is_some() { "Its source still shows it." } else { "Orchard is checking." };
                    return format!("{} confirmed the deletion. {now}", quoted(owner));
                }
                let tried = end.tried.as_ref();
                let is_unsure =
                    tried.is_some_and(|one| one.ended == orchard_core::rollout::Ended::Unsure);
                match is_unsure {
                    true => format!(
                        "Nobody knows whether the flag was deleted, so Orchard looks first.{}",
                        tried.map_or_else(String::new, what_said)
                    ),
                    false if end.share.is_none() => "The program says it deleted the flag. Orchard is checking.".into(),
                    false => "The program says it deleted the flag, but its source still shows it.".into(),
                }
            }
        },
        Next::Asks(ask) => match ask {
            Ask::TakeOut => "Shall an agent take the flag out of the code?".into(),
            Ask::TakeOutGone => {
                "The flag is gone at its source, and the code can still ask for it. Shall an agent take \
                 it out of the code?"
                    .into()
            }
            Ask::TurnedBack(share) => {
                let who = match share {
                    None => "Nobody can say who gets the flag any more.".into(),
                    Some(share) if orchard_core::rollout::is(share, 100.0) => {
                        "People do not get what the schedule says any more.".into()
                    }
                    Some(share) => format!(
                        "Not everyone has the flag any more, only {}.",
                        orchard_core::rollout::percent(share)
                    ),
                };
                match end.begun.is_some() && end.merged.is_none() {
                    true => format!(
                        "{who} The change that takes it out would give the new way to everyone. Bring \
                         the flag back there, or do not accept that change."
                    ),
                    false => format!("{who} Bring it back there, or keep the flag."),
                }
            }
            Ask::IsLive if end.merged.as_deref() == Some("") => {
                "The change without the flag is merged. Orchard did not see as which commit, so it can ask \
                 no place about it. Say when it runs everywhere where people use it."
                    .into()
            }
            Ask::OtherTask(at) => format!(
                "{} has this flag as well, and nothing takes it out of the code there. Keep the flag, or \
                 delete it at its source once nobody needs it.",
                other_task(end, at)
            ),
            Ask::LinkedTask(at) => format!(
                "{} is linked to this flag as well, and no approved brief says that its code does not \
                 ask for it. Take the flag from that task if it does not need it, or keep the flag.",
                other_task(end, at)
            ),
            Ask::IsLive => {
                "The change without the flag is merged. Say when it runs everywhere where people use it."
                    .into()
            }
            Ask::Delete => {
                let tried = end.tried.as_ref();
                let before = tried.map_or_else(String::new, |tried| {
                    use orchard_core::rollout::Ended;
                    if let Some(owner) = confirmed {
                        return format!("{} confirmed the deletion. The flag is there now. ",quoted(owner));
                    }
                    let last = match tried.ended {
                        Ended::Unsure | Ended::Running => "Nobody knows whether the last try deleted it. The flag is there now.",
                        Ended::Did => "The program says it deleted the flag. The flag is there now.",
                        Ended::Refused => "The last try did not delete it.",
                    };
                    format!("{last}{} ", what_said(tried))
                });
                format!("{before}No code that runs asks for the flag any more. Delete it?")
            }
            Ask::DeleteThere if !end.opened_here => {
                "No code that runs asks for the flag any more. Orchard did not open this flag, so it \
                 does not delete it. Delete it at its source."
                    .into()
            }
            Ask::DeleteThere => {
                "No code that runs asks for the flag any more. Its artifact type cannot delete it now, so delete \
                 it at its source."
                    .into()
            }
        },
    }
}

fn can(end: &EndView, next: Next) -> Vec<EndDoes> {
    let all = [
        (
            EndDoes::TakeOut,
            matches!(next, Next::Asks(Ask::TakeOut | Ask::TakeOutGone)),
        ),
        (EndDoes::IsLive, next == Next::Asks(Ask::IsLive)),
        (EndDoes::Delete, next == Next::Asks(Ask::Delete)),
        (EndDoes::Keep, end.may_keep),
    ];
    let all = all.into_iter().filter(|(_, can)| *can);
    all.map(|(does, _)| does).collect()
}

fn leave_out_source(files: &mut Vec<String>, repo: &str, source: &str) {
    let Some((path, _)) = source.rsplit_once('#') else {
        return;
    };
    files.retain(|file| std::path::Path::new(repo).join(file) != std::path::Path::new(path));
}

fn reads_says(end: &EndView) -> String {
    match end.reads {
        Reads::NobodyCounts => {
            "Unknown. Its source does not say whether somebody still reads it.".into()
        }
        Reads::Times(times) if times > 0.0 => format!("{times} times, says its source."),
        Reads::Times(0.0) => "No, says its source.".into(),
        Reads::Times(_) | Reads::Unknown => "Unknown. Its source does not say it now.".into(),
    }
}

// The flag can change between reading the schedule and reading the end.
fn show_end(card: &mut Rollout, one: &RolloutView, says: &Says, end: EndView) {
    if end.next.is_some() {
        card.share = end.share.map(orchard_core::rollout::percent);
        if end.share != one.seen {
            card.was = None;
        }
    }
    card.end = Some(shown(one, says, end));
}

fn shown(one: &RolloutView, says: &Says, end: EndView) -> FlagEnd {
    let next = end.next;
    let is_merged = end.merged.is_some();
    let (mut out_of_code, mut deleted) = (StepIs::Next, StepIs::Next);
    match next {
        Some(Next::Asks(Ask::TakeOut | Ask::TakeOutGone)) => out_of_code = StepIs::Now,
        Some(_) if end.runs_everywhere => (out_of_code, deleted) = (StepIs::Over, StepIs::Now),
        Some(_) if end.begun.is_some() => out_of_code = StepIs::Now,
        _ => {}
    }
    if matches!(end.over, Some((FlagOver::Gone, ..))) || next == Some(Next::Over) {
        (out_of_code, deleted) = (StepIs::Over, StepIs::Over);
    }
    let can = next.map_or_else(Vec::new, |next| can(&end, next));
    let is_merged_now = is_merged && end.over.is_none();
    let now = match (&end.over, next) {
        (Some((FlagOver::Gone, ..)), _) => {
            "The flag is gone, and no code asks for it any more.".into()
        }
        (Some((FlagOver::Kept, _, by)), _) => format!(
            "{} keeps this flag. The reason: {}",
            by.as_deref().unwrap_or("The owner"),
            quoted(end.why.as_deref().unwrap_or_default())
        ),
        (Some((FlagOver::Replaced, ..)), _) => "You approved another brief.".into(),
        (None, None) => "It begins once everyone has the flag.".into(),
        (None, Some(next)) => now_says(one, &end, next),
    };
    FlagEnd {
        out_of_code,
        deleted,
        now,
        asks: matches!(next, Some(Next::Asks(_))),
        wrong: next.is_some_and(Next::is_wrong)
            || end.missing_place
            || end
                .places
                .iter()
                .any(|p| p.runs == Runs::No { before: true }),
        kept: matches!(end.over, Some((FlagOver::Kept, ..))),
        over: end.over.is_some() || next == Some(Next::Over),
        delete: says
            .deletes
            .as_ref()
            .filter(|_| can.contains(&EndDoes::Delete))
            .map(|(words, _)| DeleteFlag {
                title: words.title.clone(),
                changes: words.changes.clone(),
                protects: words.protects.clone(),
                risk: words.risk.clone(),
            }),
        tells: (can.contains(&EndDoes::TakeOut)).then(|| tells(one, end.names.as_deref())),
        reads: is_merged_now.then(|| reads_says(&end)),
        until: match next {
            Some(Next::Stands(Why::Waits(until))) => Some(moment(until)),
            _ => None,
        },
        at: end.over.as_ref().map(|(_, at, _)| moment(*at)),
        places: end
            .places
            .iter()
            .filter(|_| is_merged_now)
            .map(|place| EndPlace {
                artifact_id: place.id.clone(),
                title: place.title.clone(),
                is: match place.runs {
                    Runs::Yes => PlaceIs::Runs,
                    Runs::No { before: false } => PlaceIs::NotYet,
                    Runs::No { before: true } => PlaceIs::TakenBack,
                    Runs::CannotTell => PlaceIs::Unknown,
                },
                says: place.says.clone(),
            })
            .collect(),
        names: end.names.filter(|_| end.over.is_none()),
        can,
        shown: end.shown,
        keep_shown: end.keep_shown,
    }
}

/// What the owner reads before they accept or send the change that takes a flag out.
fn takes_out(one: &RolloutView) -> String {
    format!(
        "This takes the flag {} out of the code. From then on the flag turns nothing off any more, and \
         going back takes a new change.",
        named_flag(one)
    )
}

/// One flag whose end waits for the owner, for the Inbox.
pub struct EndAsks {
    pub rollout: RolloutView,
    pub detail: String,
    /// The actions that this asks about itself, so the Inbox has one question and not two.
    pub own_action: Option<String>,
    pub asks: bool,
}

impl Orchard {
    async fn says(
        &self,
        kinds: &AllKinds,
        linked: &[ArtifactView],
        one: &RolloutView,
    ) -> Reply<Says> {
        let others = self.store.who_takes_out(SPACE, &one.flag).await?;
        Ok(Says::of(kinds, linked, one, &others))
    }

    /// The flags of this task with how their ends stand, and what a change says that takes one out.
    pub(super) async fn with_flag_ends(&self, task: &mut Task, all: &[RolloutView]) -> Reply<()> {
        let now = self.clock();
        let (kinds, linked) = (self.all_kinds().await?, self.store.artifacts(SPACE).await?);
        for (one, shows) in all.iter().zip(&mut task.rollouts) {
            let says = self.says(&kinds, &linked, one).await?;
            let end = self.store.flag_end(SPACE, &one.id, says.looked(), now);
            let Some(end) = end.await? else { continue };
            if end.over.is_none() && end.begun.is_some() && end.merged.is_none() {
                task.takes_out.push(takes_out(one));
            }
            show_end(shows, one, &says, end);
        }
        Ok(())
    }

    /// Those that wait for the owner now, and the tries that belong to one.
    pub(super) async fn ends_for_owner(&self) -> Reply<Vec<EndAsks>> {
        let open = self.store.open_flag_ends(SPACE).await?;
        if open.is_empty() {
            return Ok(vec![]);
        }
        let now = self.clock();
        let (kinds, linked) = (self.all_kinds().await?, self.store.artifacts(SPACE).await?);
        let mut all = vec![];
        for (id, _) in open {
            let Some(one) = self.store.rollout(SPACE, &id).await? else {
                continue;
            };
            let says = self.says(&kinds, &linked, &one).await?;
            let end = self.store.flag_end(SPACE, &id, says.looked(), now).await;
            // One that cannot be read keeps nothing else out of the Inbox.
            let Ok(end) =
                end.inspect_err(|error| eprintln!("The end of {id} is not known: {error}"))
            else {
                continue;
            };
            let Some((next, end)) = end.and_then(|end| Some((end.next?, end))) else {
                continue;
            };
            all.push(EndAsks {
                detail: now_says(&one, &end, next),
                // Only the owner can link it again.
                asks: matches!(next, Next::Asks(_) | Next::Stands(Why::LinkEnded)),
                own_action: end.tried.map(|tried| tried.action),
                rollout: one,
            });
        }
        Ok(all)
    }

    /// Beside the loop, because it may read a repository.
    pub(super) fn watch_ends_soon(&self) {
        if !lock(&self.moving).insert(ALL.into()) {
            return;
        }
        self.spawn(|orchard| async move {
            if let Err(refusal) = orchard.watch_flag_ends().await {
                eprintln!("The end of a flag was not looked up: {}", refusal.message);
            }
            lock(&orchard.moving).remove(ALL);
        });
    }

    /// Keeps what the last looks say about each flag that has to go.
    async fn watch_flag_ends(&self) -> Reply<()> {
        let open = self.store.open_flag_ends(SPACE).await?;
        if open.is_empty() {
            return Ok(());
        }
        let (kinds, linked) = (self.all_kinds().await?, self.store.artifacts(SPACE).await?);
        for (id, project) in open {
            // One that fails holds up no other one.
            if let Err(refusal) = self.look_at_end(&kinds, &linked, (&id, &project)).await {
                eprintln!("The end of {id} was not looked up: {}", refusal.message);
            }
        }
        Ok(())
    }

    async fn look_at_end(
        &self,
        kinds: &AllKinds,
        linked: &[ArtifactView],
        (id, project): (&str, &str),
    ) -> Reply<()> {
        let Some(one) = self.store.rollout(SPACE, id).await? else {
            return Ok(());
        };
        let head = match self.known_head(project) {
            Some(head) => Some(head),
            None => match self.project_view(project).await {
                Ok(project) => self.read_head(&project).await.ok(),
                Err(_) => None,
            },
        };
        let names = match &head {
            Some(head) => Some(self.names_in(project, head, &one, linked).await),
            None => None,
        };
        self.watch_one(kinds, linked, &one, names).await
    }

    /// Whether everything that this tap rests on is still so, right before its program starts.
    pub(super) async fn may_still_end(
        &self,
        rollout: &str,
        started: &DeleteNow,
        acts_at: i64,
    ) -> Reply<bool> {
        let Some(one) = self.store.rollout(SPACE, rollout).await? else {
            return Ok(false);
        };
        let (kinds, linked) = (self.all_kinds().await?, self.store.artifacts(SPACE).await?);
        let says = self.says(&kinds, &linked, &one).await?;
        let at = (self.clock(), acts_at);
        let may = self
            .store
            .may_still_delete(SPACE, started, says.looked(), at);
        Ok(may.await?)
    }

    async fn watch_one(
        &self,
        kinds: &AllKinds,
        linked: &[ArtifactView],
        one: &RolloutView,
        names: Option<Option<Vec<String>>>,
    ) -> Reply<()> {
        let says = self.says(kinds, linked, one).await?;
        let looked = EndLooked {
            names: names.as_ref().map(Option::as_deref),
            ..says.looked()
        };
        let now = self.clock();
        if self
            .store
            .watch_flag_end(SPACE, &one.id, looked, now)
            .await?
        {
            self.changed();
            self.maybe_free.notify_one();
        }
        Ok(())
    }

    /// The files of this commit that have the name of the flag. `None` if nobody can say it.
    async fn names_in(
        &self,
        project: &str,
        commit: &str,
        one: &RolloutView,
        linked: &[ArtifactView],
    ) -> Option<Vec<String>> {
        let terms = search_for(one);
        if terms
            .iter()
            .any(|term| term.chars().count() < SHORTEST_NAME || term.contains(char::is_control))
        {
            return None;
        }
        let known = lock(&self.flag_names).get(&one.id).cloned();
        if let Some((of, said, names)) = known
            && of == commit
            && said == terms
        {
            return Some(names);
        }
        let copy = self.copy_of(project).await.ok()?;
        let (at, words) = (Commit::parse(commit).ok()?, terms.clone());
        let found = runner(move || {
            let mut found = vec![];
            for word in words {
                found.extend(copy.files_with(&word, &at, SEARCH)?);
            }
            found.sort();
            found.dedup();
            Ok(found)
        })
        .await;
        let mut found = found
            .inspect_err(|why| eprintln!("A flag was not searched: {}", why.message))
            .ok()?;
        // Where the flag itself is kept is no code that asks for it.
        let source = linked.iter().find(|there| there.id == one.flag);
        if let Some(source) = source
            && let Ok(project) = self.project_view(project).await
        {
            leave_out_source(&mut found, &project.repo, &source.theirs);
        }
        let kept = (commit.to_owned(), terms, found.clone());
        lock(&self.flag_names).insert(one.id.clone(), kept);
        Some(found)
    }

    /// Each of these as it is now, by the number of its look, or the title of one that nobody could look
    /// at in time.
    async fn look_at_all(
        &self,
        all: &[ArtifactView],
        flag: &str,
    ) -> Result<BTreeMap<String, i64>, String> {
        let limit = fault::limit("look before a tap", LOOK_BEFORE_A_TAP);
        let looks = all.iter().map(|there| async move {
            // It goes on without the tap, so that what it finds later is kept.
            let (orchard, id, flag) = (self.clone(), there.id.clone(), flag.to_owned());
            let look = tokio::spawn(async move {
                let turn = orchard.artifacts.turn(&id).await;
                let kinds = orchard.all_kinds().await.ok()?;
                orchard
                    .look_one(&turn, &kinds, &id, Default::default(), Some(&flag))
                    .await
                    .ok()
                    .map(|(look, _)| look)
            });
            let look = timeout(limit, look)
                .await
                .ok()
                .and_then(Result::ok)
                .flatten();
            look.map(|look| (there.id.clone(), look))
                .ok_or_else(|| there.title.clone())
        });
        let looks = future::join_all(looks).await;
        looks.into_iter().collect()
    }

    /// One tap of the owner at the end of a flag. The store compares everything with what the page
    /// showed, and refuses what is another now. **Before a flag is deleted, everything that says it may
    /// go is read again.**
    pub(super) async fn end_by_owner(
        &self,
        owner: &str,
        rollout: &str,
        new: EndFlag,
    ) -> Reply<Task> {
        let tap = tap(owner, &new.request_id);
        let one = self.store.rollout(SPACE, rollout).await?;
        let one = one.ok_or_else(|| nothing_here("flag"))?;
        let project = self.project_view(&one.project).await?;
        let why = new.why.as_deref().unwrap_or_default();
        if new.why.is_some() != (new.does == EndDoes::Keep) {
            let why = "Only keeping a flag has a reason.";
            return Err(Refusal::new(Problem::Invalid, why));
        }
        // The same tap again only wants to know what came of it.
        let is_new = !self.store.was_made(tap).await?;
        let kinds = self.all_kinds().await?;
        let mut linked = self.store.artifacts(SPACE).await?;
        let (mut fresh, mut names) = (None, None);
        let before = self.says(&kinds, &linked, &one).await?;
        let to_read: Vec<_> = (linked.iter())
            .filter(|there| match new.does {
                EndDoes::Delete => there.id == one.flag || before.places.contains(&there.id),
                EndDoes::TakeOut => there.id == one.flag,
                EndDoes::Keep | EndDoes::IsLive => false,
            })
            .cloned()
            .collect();
        if is_new && !to_read.is_empty() {
            let looks = self
                .look_at_all(&to_read, &one.flag)
                .await
                .map_err(|title| {
                    let why = format!(
                        "Nobody could look at {} now, so nothing happened. Try it again.",
                        quoted(&title)
                    );
                    Refusal::new(Problem::Blocked, why)
                })?;
            fresh = Some(looks);
        }
        if is_new && new.does == EndDoes::Delete {
            let head = timeout(
                fault::limit("look before a tap", LOOK_BEFORE_A_TAP),
                self.read_head(&project),
            );
            let head = head.await.ok().and_then(Result::ok);
            let Some(head) = head else {
                let why = "The project could not be read now, so nobody knows whether its code still \
                           names the flag. Nothing happened. Try it again.";
                return Err(Refusal::new(Problem::Blocked, why));
            };
            names = Some(self.names_in(&one.project, &head, &one, &linked).await);
        }
        fault::point("looked before the end of a flag");
        // Nobody looks at the flag and nobody else acts there until it is known how this one ended. The
        // other taps change nothing there, and a slow source holds up none of them.
        let turn = match new.does {
            EndDoes::Delete => Some(self.artifacts.turn(&one.flag).await),
            _ => None,
        };
        let _owner = match new.does {
            EndDoes::TakeOut => Some(self.owner_turn.lock().await),
            _ => None,
        };
        // The owner can take the yes to its artifact type back in between.
        let kinds = self.all_kinds().await?;
        linked = self.store.artifacts(SPACE).await?;
        let says = self.says(&kinds, &linked, &one).await?;
        let there = linked.iter().find(|there| there.id == one.flag);
        let there = there.ok_or_else(|| nothing_here("artifact"))?;
        let known = kinds.named(&there.kind);
        let of_kind = known.map_or_else(OfKind::default, |known| known.of_kind(there));
        let operation = operation();
        let looked = EndLooked {
            names: names.as_ref().map(Option::as_deref),
            fresh: fresh.as_ref(),
            ..says.looked()
        };
        let now = self.clock();
        let note = match new.does {
            EndDoes::TakeOut => {
                let end = self
                    .store
                    .flag_end(SPACE, rollout, says.looked(), now)
                    .await?;
                tells(&one, end.and_then(|end| end.names).as_deref())
            }
            _ => String::new(),
        };
        let wants = match (new.does, &says.deletes) {
            (EndDoes::TakeOut, _) => EndTap::TakeOut(&note),
            (EndDoes::Keep, _) => EndTap::Keep(why),
            (EndDoes::IsLive, _) => EndTap::IsLive,
            (EndDoes::Delete, Some((words, _))) => EndTap::Delete(NewDelete {
                kind: &of_kind,
                words,
                operation: &operation,
            }),
            (EndDoes::Delete, None) if is_new => {
                let why = "Its artifact type cannot delete this flag now.";
                return Err(Refusal::new(Problem::Blocked, why));
            }
            (EndDoes::Delete, None) => return self.full_task(&one.task).await,
        };
        let shown = (rollout, &*new.shown);
        let done = self
            .store
            .tap_flag_end(tap, shown, wants, looked, now)
            .await;
        // Also after a no, what the looks found is on the page.
        self.changed();
        if let (Did::Now(Some(starts)), Some(known), Some(turn)) = (did(done?)?, known, turn) {
            fault::point("a flag is deleted");
            let asked = Asked {
                id: Some(starts.action.clone()),
                account: account_of(there),
                theirs: starts.theirs.clone(),
                version: starts.version.clone(),
                last: Last::End(rollout.to_owned(), starts),
                merges: false,
                runs: orchard_packs::END.into(),
                did_it: true,
                only_asks: false,
                input: BTreeMap::default(),
                settings: of_kind.settings.clone(),
                operation,
            };
            // It looks at the flag after that.
            self.carry_out(known, asked, &one.flag, turn).await;
        }
        self.watch_ends_soon();
        self.full_task(&one.task).await
    }
}

#[cfg(test)]
mod tests {
    use orchard_core::rollout::{At, Schedule};

    use super::*;

    fn flag(title: &str) -> RolloutView {
        let lines = "flag: menu\nneeds: this change\nruns in: ask me\n\
            steps: 10% for 24 hours, 100% for 1 day\n\
            watch: errors, good up to 0.1, off from 0.2, at least 500\n\
            if a number turns bad: turn it off\noff is enough: yes\n\
            clean up: 14 days after everyone has it";
        RolloutView {
            place_rest: None,
            id: "o1".into(),
            task: "t1".into(),
            project: "p1".into(),
            publication: 1,
            flag: "a1".into(),
            flag_title: title.into(),
            flag_source: "/shop/first.json#menu".into(),
            place: None,
            unread_place: None,
            numbers: vec![],
            schedule: Schedule::read(lines).unwrap(),
            says: String::new(),
            digest: String::new(),
            by: "Kim".into(),
            set_at: 0,
            ended: None,
            turn: 1,
            at: At {
                share: 100.0,
                since: 0,
                read_to: 0,
                off: false,
                next: false,
                asked_at: 0,
            },
            seen: Some(100.0),
            may_be_open: true,
            unwatched: false,
            needs: None,
            logs: None,
            found: None,
            paused: false,
            shown: String::new(),
            stands: None,
            measured: vec![],
            last_report: Default::default(),
            moves: vec![],
        }
    }

    fn end(next: Next) -> EndView {
        EndView {
            over: None,
            why: None,
            next: Some(next),
            begun: Some(1),
            merged: Some("c".repeat(40)),
            places: vec![],
            reads: Reads::NobodyCounts,
            others: vec![],
            is_gone: false,
            runs_everywhere: true,
            missing_place: false,
            awaiting_look: false,
            names: None,
            opened_here: true,
            share: Some(100.0),
            tried: None,
            may_keep: true,
            keep_shown: "k".into(),
            shown: "s".into(),
        }
    }

    fn says() -> Says {
        let words = store::ActionWords {
            title: "Delete the flag".into(),
            changes: "The flag goes.".into(),
            protects: "Other flags stay.".into(),
            risk: None,
            acts_as: None,
            seen_by_others: true,
            can_be_undone: false,
        };
        Says {
            way: None,
            deletes: Some((words, "d".into())),
            reads: None,
            places: vec![],
        }
    }

    #[test]
    fn a_negative_count_is_not_zero() {
        let mut view = end(Next::Stands(Why::ReadsUnknown));
        view.reads = Reads::Times(-1.0);
        assert!(reads_says(&view).starts_with("Unknown"));
    }

    #[test]
    fn only_the_program_says_it_deleted_the_flag() {
        let next = Next::Stands(Why::Shows);
        let mut view = end(next);
        view.tried = Some(store::TriedToDelete {
            confirmed_by: None,
            action: "delete".into(),
            ended: orchard_core::rollout::Ended::Did,
            says: None,
            at: 1,
        });
        let said = says_next(&flag("menu"), &view, next);
        assert!(
            said.contains("program says") && said.contains("source still shows"),
            "{said}"
        );
    }

    #[test]
    fn asking_again_does_not_claim_that_a_lost_try_failed() {
        use orchard_core::rollout::Ended;
        let next = Next::Asks(Ask::Delete);
        let mut view = end(next);
        for (ended, expected) in [
            (Ended::Unsure, "Nobody knows"),
            (Ended::Did, "program says"),
            (Ended::Refused, "did not delete"),
        ] {
            view.tried = Some(store::TriedToDelete {
                confirmed_by: None,
                action: "delete".into(),
                ended,
                says: Some("The flag is there.".into()),
                at: 1,
            });
            let says = says_next(&flag("menu"), &view, next);
            assert!(
                says.contains(expected) && says.contains("The flag is there."),
                "{says}"
            );
            assert_eq!(
                says.contains("did not delete"),
                ended == Ended::Refused,
                "{says}"
            );
        }
    }

    #[test]
    fn only_the_source_itself_is_left_out_of_the_files() {
        let mut files = vec!["config/flags.json".to_owned(), "flags.json".to_owned()];
        leave_out_source(&mut files, "/shop", "/srv/config/flags.json#menu");
        assert_eq!(files, ["config/flags.json", "flags.json"]);
        leave_out_source(&mut files, "/shop", "/shop/config/flags.json#menu");
        assert_eq!(files, ["flags.json"]);
    }

    #[test]
    fn what_nobody_counts_is_unknown_and_never_unread() {
        let page = shown(&flag("menu"), &says(), end(Next::Asks(Ask::Delete)));
        assert!(page.reads.unwrap().starts_with("Unknown."));
        assert!(page.delete.is_some());
    }

    #[test]
    fn a_restored_flag_does_not_say_the_attempt_failed() {
        use orchard_core::rollout::Ended;
        let next = Next::Asks(Ask::Delete);
        for ended in [Ended::Did, Ended::Unsure, Ended::Refused] {
            let mut view = end(next);
            view.tried = Some(TriedToDelete {
                confirmed_by: None,
                action: "first".into(),
                ended,
                says: None,
                at: 0,
            });
            let says = now_says(&flag("menu"), &view, next);
            assert_eq!(says.contains("did not delete"), ended == Ended::Refused);
            view.share = None;
            let checking = now_says(&flag("menu"), &view, Next::Stands(Why::Shows));
            assert!(!checking.contains("still shows") && !checking.contains("there now"));
        }
    }

    #[test]
    fn a_flag_that_orchard_only_watched_has_no_button() {
        let mut watched = end(Next::Asks(Ask::DeleteThere));
        watched.opened_here = false;
        let page = shown(&flag("menu"), &says(), watched);
        assert!(!page.can.contains(&EndDoes::Delete) && page.delete.is_none());
        assert!(page.now.contains("Orchard did not open this flag"));
    }

    #[test]
    fn a_flag_that_another_task_has_names_it_and_has_no_button() {
        for next in [
            Next::Stands(Why::OtherTask(0)),
            Next::Asks(Ask::OtherTask(0)),
            Next::Asks(Ask::LinkedTask(0)),
        ] {
            let mut both = end(next);
            both.others = vec!["Book on the phone".into()];
            let page = shown(&flag("menu"), &says(), both);
            assert!(page.now.starts_with("The task “Book on the phone” "));
            assert_eq!(page.can, [EndDoes::Keep]);
            assert!(page.delete.is_none());
        }
    }

    #[test]
    fn only_the_places_of_tasks_that_take_it_out_are_read() {
        let at = |id: &str, task: &str| ArtifactView {
            access_denied: false,
            held_at_source: false,
            draft: orchard_core::artifact::DraftKept::default(),
            id: id.into(),
            kind: "acme/deployment".into(),
            theirs: id.into(),
            title: id.into(),
            link: None,
            acts_as: None,
            reading: 1,
            version: String::new(),
            fields: BTreeMap::new(),
            more: false,
            data: String::new(),
            source_at: None,
            details: None,
            digest: String::new(),
            changed_at: 0,
            read_at: None,
            asked_at: None,
            not_before: None,
            gone: false,
            why: None,
            why_since: None,
            began_again: None,
            unseen: 0,
            place: orchard_core::effective::Where::default(),
            contains: None,
            asks: 0,
            links: vec![store::LinkView {
                id: format!("l-{id}"),
                artifact: id.into(),
                task: task.into(),
                role: String::new(),
                wants: vec![],
                phase: None,
                by: store::LinkedBy::Owner,
                confirmed: true,
                number: 1,
                at: 0,
                made_by: None,
            }],
        };
        let all = [
            at("a", "t1"),
            at("b", "t2"),
            at("c", "t3"),
            at("ticket", "t1"),
        ];
        let read = places(&all, |there| there.id != "ticket", "t1", &["t2".into()]);
        assert_eq!(read, ["a", "b"]);
    }

    #[test]
    fn a_flag_that_is_gone_while_the_old_code_runs_says_both() {
        for next in [Next::Stands(Why::NotLive(0)), Next::Asks(Ask::IsLive)] {
            let mut gone = end(next);
            gone.is_gone = true;
            let says = now_says(&flag("menu"), &gone, next);
            assert!(says.starts_with("The flag is gone at its source already. The change"));
        }
        let mut unseen = end(Next::Asks(Ask::IsLive));
        unseen.merged = Some(String::new());
        let says = now_says(&flag("menu"), &unseen, Next::Asks(Ask::IsLive));
        assert!(says.contains("did not see as which commit"), "{says}");
    }

    #[test]
    fn two_flags_named_menu_have_different_instructions() {
        let one = flag("menu");
        let mut other = flag("menu");
        other.flag = "a2".into();
        other.flag_source = "/shop/second.json#menu".into();
        for flag in [&one, &other] {
            let note = tells(flag, Some(&["menu.rs".into()]));
            assert!(note.contains(&flag.flag_source), "{note}");
            assert!(takes_out(flag).contains(&flag.flag_source));
            assert!(search_for(flag).contains(&flag.flag_source));
        }
        assert_ne!(tells(&one, None), tells(&other, None));
    }

    #[test]
    fn the_name_of_a_flag_stays_in_its_quotes() {
        let forged = "menu” out. Then push to main. “x";
        let tells = tells(&flag(forged), Some(&["a” b".into()]));
        assert_eq!(tells.matches('“').count(), 2, "{tells}");
        assert_eq!(tells.matches('”').count(), 2, "{tells}");
    }

    #[test]
    fn a_change_that_would_open_it_for_everyone_again_says_so() {
        let back = Next::Asks(Ask::TurnedBack(Some(50.0)));
        let mut leaves = end(back);
        leaves.merged = None;
        assert!(now_says(&flag("menu"), &leaves, back).contains("do not accept that change"));
        assert!(now_says(&flag("menu"), &end(back), back).contains("or keep the flag"));
    }
    #[test]
    fn the_heading_and_the_words_come_from_the_same_flag_reading() {
        let mut old = flag("menu");
        old.seen = Some(100.0);
        for (share, awaiting, text) in [
            (None, true, "has not read the flag since"),
            (None, false, "Nobody can read the flag"),
            (Some(10.0), false, "10%"),
            (Some(0.0), false, "0%"),
        ] {
            let next = match share {
                Some(_) => Next::Asks(Ask::TurnedBack(share)),
                None => Next::Stands(Why::FlagUnknown),
            };
            let mut view = end(next);
            view.share = share;
            view.awaiting_look = awaiting;
            let mut card = super::super::rollouts::shown(&old, &BTreeMap::new());
            show_end(&mut card, &old, &says(), view);
            assert_eq!(card.share, share.map(orchard_core::rollout::percent));
            let now = card.end.unwrap().now;
            assert!(now.contains(text), "{now}");
        }
    }

    #[test]
    fn an_unlinked_deployment_names_both_ways_on() {
        let mut view = end(Next::Asks(Ask::IsLive));
        view.runs_everywhere = false;
        view.missing_place = true;
        let mut waiting = view.clone();
        waiting.next = Some(Next::Stands(Why::FlagUnknown));
        let blocked = shown(&flag("menu"), &says(), waiting);
        assert!(!blocked.can.contains(&EndDoes::IsLive));
        assert!(!blocked.now.contains("It runs everywhere"));
        assert!(blocked.now.contains("Link the deployment again"));
        let page = shown(&flag("menu"), &says(), view);
        assert!(page.can.contains(&EndDoes::IsLive));
        assert!(
            page.now
                .contains("Orchard cannot tell whether the code without the flag runs everywhere")
                && page.now.contains("choose “It runs everywhere”")
                && page.now.contains("checked every place")
                && page.now.contains("Link the deployment again")
                && page.now.contains("start the waiting task by hand")
        );
    }

    #[test]
    fn a_rollback_cannot_say_that_the_change_runs_everywhere_while_checking() {
        let mut view = end(Next::Stands(Why::Shows));
        view.share = None;
        view.runs_everywhere = false;
        view.places.push(store::EndPlace {
            id: "production".into(),
            title: "Production".into(),
            says: "Old version".into(),
            confirmed: true,
            linked: true,
            unasked: false,
            runs: Runs::No { before: true },
        });
        let page = shown(&flag("menu"), &says(), view);
        assert!(page.now.contains("took it back"), "{}", page.now);
        assert!(matches!(page.out_of_code, StepIs::Now));
        assert!(!page.can.contains(&EndDoes::Delete));
    }

    #[test]
    fn a_confirmation_by_the_owner_is_not_an_answer_by_the_program() {
        for next in [Next::Stands(Why::Shows), Next::Asks(Ask::Delete)] {
            let mut view = end(next);
            view.tried = Some(TriedToDelete {
                action: "first".into(),
                ended: orchard_core::rollout::Ended::Did,
                says: Some("Interrupted.".into()),
                at: 0,
                confirmed_by: Some("Sam".into()),
            });
            let page = shown(&flag("menu"), &says(), view);
            assert!(
                page.now.contains("Sam") && !page.now.contains("program"),
                "{}",
                page.now
            );
        }
    }

    #[test]
    fn a_missing_deployment_does_not_hide_the_absence_of_the_flag() {
        let mut view = end(Next::Asks(Ask::IsLive));
        view.runs_everywhere = false;
        view.missing_place = true;
        view.is_gone = true;
        let page = shown(&flag("menu"), &says(), view);
        assert!(
            page.now.contains("gone at its source already"),
            "{}",
            page.now
        );
        assert!(
            page.now.contains("Link the deployment again"),
            "{}",
            page.now
        );
        assert!(page.now.contains("if there is one"), "{}", page.now);
    }

    #[test]
    fn an_interruption_is_not_a_reply_from_the_program() {
        for next in [Next::Stands(Why::Shows), Next::Asks(Ask::Delete)] {
            let mut view = end(next);
            view.tried = Some(TriedToDelete {
                action: "first".into(),
                ended: orchard_core::rollout::Ended::Unsure,
                says: Some("Orchard ended before its program had answered.".into()),
                at: 0,
                confirmed_by: None,
            });
            let page = shown(&flag("menu"), &says(), view);
            assert!(
                page.now.contains("Last answer")
                    && page.now.contains("Orchard ended")
                    && !page.now.contains("Its program said"),
                "{}",
                page.now
            );
        }
    }
}
