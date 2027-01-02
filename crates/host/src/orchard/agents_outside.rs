//! What agents get to know of things outside, and what they may do about them: link one to their task
//! and wait for it. What others wrote stays apart from the facts.

use orchard_core::{
    artifact::{Asker, Input, Type},
    request::State,
};
use orchard_store::{
    self as store, About, ArtifactNewsView, GivenNews, Linked, NewLink, OwnAction, TaskView,
    Waiting, WaitsFor, WantedAction,
};

use super::{
    Orchard, Reply, SPACE,
    acting::{can_happen, read_values, sent, shown, words},
    artifacts::{entry, news, summary, wants},
    fault,
    kinds::{AllKinds, actions, how},
    nothing_here,
    runs::now,
    show::moment,
    worker::{Extra, holder, lost, not_saved, over, project_of},
};
use crate::{Tool, desk::*, types::*};

/// An answer has to fit into one part, see `contracts/worker-tools`.
const MOST_WORDS: usize = 12_000;
const LONGEST_WORDS: usize = 3_000;
pub(super) const NOT_YOURS: &str = "You cannot do this for that task.";
const DAYS: i64 = 7;
const MOST_EARLIER: usize = 10;

/// Its beginning, and whether that is all.
fn beginning(text: &str) -> (String, bool) {
    match text.char_indices().nth(LONGEST_WORDS) {
        Some((end, _)) => (format!("{}…", &text[..end]), true),
        None => (text.into(), false),
    }
}

fn to_read(one: ArtifactEntry) -> EntryToRead {
    let (text, cut) = beginning(&one.text);
    EntryToRead {
        id: one.id,
        sort: one.sort,
        text,
        cut,
        edited: one.edited,
        ours: one.ours,
        by: one.by,
        at: one.at,
        link: one.link,
        older_version: one.older_version,
        place: one.place,
        reply_to: one.reply_to,
    }
}

impl Orchard {
    /// Whether this run may know of a task: a worker of its own one, a Lead of those of its project.
    async fn knows_task(&self, worker: &store::Worker, task: &str) -> Reply<bool> {
        let standing = self.standing(worker).await?;
        if let Some(own) = standing.is_for.task() {
            return Ok(own == task);
        }
        let own = project_of(&standing)?;
        let there = self.store.task_lines(SPACE, Some(own)).await?;
        Ok(there.iter().any(|one| one.id == task))
    }

    /// The task that a run means: a worker its own one, a Lead one of its project that it names.
    pub(super) async fn task_for(
        &self,
        worker: &store::Worker,
        named: Option<Id>,
    ) -> Reply<String> {
        let refuse = |why: &str| Err(Refusal::new(Problem::Invalid, why));
        let standing = self.standing(worker).await?;
        match (standing.is_for.task(), named) {
            (Some(own), None) => Ok(own.to_owned()),
            (Some(own), Some(task)) if own == task => Ok(task),
            (None, Some(task)) if self.knows_task(worker, &task).await? => Ok(task),
            (None, None) => refuse("Name the `task` that it is for."),
            _ => refuse(NOT_YOURS),
        }
    }

    async fn outside_for(
        &self,
        worker: &store::Worker,
        all: &AllKinds,
        id: &str,
    ) -> Reply<ArtifactToRead> {
        let whole = self.store.artifact(SPACE, id).await?;
        let whole = whole.ok_or_else(|| nothing_here("artifact"))?;
        let mut linked = Vec::new();
        for link in &whole.artifact.links {
            if self.knows_task(worker, &link.task).await? {
                linked.push(link);
            }
        }
        if linked.is_empty() {
            let why = "No artifact with this ID is linked to your task. Use one of the `artifacts` in \
                       your brief, or link_artifact.";
            return Err(Refusal::new(Problem::NotFound, why));
        }
        let known = all.named(&whole.artifact.kind);
        let short = summary(all, &whole.artifact);
        let (mut facts, mut fields) = (vec![], vec![]);
        for one in short.fields {
            let closed = known.is_some_and(|known| {
                let mut all = known.kind.fields.iter();
                all.any(|field| field.field.name == one.name && field.field.of.is_closed())
            });
            let Some(value) = one.value else { continue };
            let (is, said) = match closed {
                true => (&mut facts, value),
                false => (&mut fields, value),
            };
            is.push(Fact {
                name: one.name,
                title: one.title,
                value: said,
            });
        }
        let (mut entries, mut words) = (vec![], 0);
        for view in &whole.entries {
            let one = to_read(entry(known, &whole.artifact.version, view));
            words += one.text.len() + 200;
            if words > MOST_WORDS {
                break;
            }
            entries.push(one);
        }
        let mut earlier = whole.actions;
        earlier.retain(|one| linked.iter().any(|link| one.is_for(&link.task)));
        let earlier = earlier.into_iter().take(MOST_EARLIER).map(proposed);
        let mut contains = self.contained(known, &whole.artifact).await?;
        contains.retain(|one| linked.iter().any(|link| link.task == one.task_id));
        let contains = contains.into_iter().map(|one| ContainsChange {
            task: one.task_id,
            version: one.version,
            is: one.is,
        });
        Ok(ArtifactToRead {
            contains: contains.collect(),
            artifact: short.id,
            kind: short.kind,
            reading: short.reading,
            state: short.state,
            read_at: short.read_at,
            facts,
            linked: (linked.into_iter())
                .map(|link| LinkedTo {
                    task: link.task.clone(),
                    role: link.role.clone(),
                    wants: (link.wants.iter())
                        .map(|(event, of)| Wanted {
                            event: event.clone(),
                            how: how(*of),
                        })
                        .collect(),
                })
                .collect(),
            events: known.map_or_else(Vec::new, |known| {
                let all = known.events().into_iter().map(|one| EventToExpect {
                    event: one.name,
                    says: one.says,
                    suggests: one.suggests,
                });
                all.collect()
            }),
            actions: known.map_or_else(Vec::new, |known| {
                let all = actions(known, known.actions_at(&whole.artifact));
                let all = all.into_iter().filter(|one| one.rests.is_none());
                all.map(|one| ActionThere {
                    action: one.name,
                    title: one.title,
                    says: one.says,
                    changes: one.changes,
                    input: one.input,
                })
                .collect()
            }),
            earlier: earlier.collect(),
            said_by_others: SaidByOthers {
                title: short.title,
                link: short.link,
                version: short.version.unwrap_or_default(),
                why: short.why,
                fields,
                entries_left_out: (whole.entries.len() - entries.len()) as i64,
                entries,
                older_were_not_read: whole.artifact.more,
            },
        })
    }

    pub(super) async fn read_outside(
        &self,
        worker: &Worker,
        read: ReadArtifact,
    ) -> Reply<ArtifactToRead> {
        let worker = holder(worker);
        let all = self.all_kinds().await?;
        // Nobody makes Orchard look at something that is none of their business.
        let before = self.outside_for(&worker, &all, &read.artifact).await?;
        if read.look != Some(true) {
            return Ok(before);
        }
        self.look_now(&all, &read.artifact).await?;
        self.rules_soon(&read.artifact);
        self.outside_for(&worker, &all, &read.artifact).await
    }

    pub(super) async fn link_for(
        &self,
        worker: &Worker,
        new: LinkOutside,
    ) -> Reply<ArtifactToRead> {
        let role = worker.role;
        let worker = holder(worker);
        let refuse = |why: String| Err(Refusal::new(Problem::Invalid, why));
        let task = self.task_for(&worker, new.task).await?;
        let mut all = self.all_kinds().await?;
        if let Some(kind) = &new.kind {
            all.known.retain(|known| known.kind.name == *kind);
        }
        let mut found = self.find(&all, &new.names).await?;
        let one = match (found.found.len(), found.found.pop()) {
            (1, Some(one)) => one,
            (_, None) => {
                let why = match found.problems.is_empty() {
                    true => {
                        let one =
                            "No artifact type in Orchard knows this. Only the owner can add one.";
                        [&[one.to_owned()], &*found.hints].concat().join(" ")
                    }
                    false => found.problems.join(" "),
                };
                return refuse(format!("Nothing was linked. {why}"));
            }
            (_, Some(last)) => {
                let all = found.found.iter().chain([&last]);
                let kinds: Vec<_> = all.map(|one| &*one.kind_id).collect();
                return refuse(format!(
                    "Nothing was linked, because more than one artifact type knows this. Name one in `artifactType`: {}.",
                    kinds.join(", ")
                ));
            }
        };
        let known = all.usable(&one.kind_id)?;
        let wants = wants(known, &new.wants)?;
        let only = new.only_this_phase == Some(true) && role == Role::Worker;
        let link = NewLink {
            kind: &one.kind_id,
            theirs: &one.theirs,
            place: one.place.as_deref(),
            title: &one.title,
            link: one.link.as_deref(),
            task: &task,
            about: About {
                role: new.role.trim(),
                wants: &wants,
                phase: only.then_some(&*worker.phase),
            },
        };
        let ids = match self.store.link_for_agent(&worker, link, now()).await? {
            Linked::New(ids) | Linked::Already(ids) => ids,
            Linked::Fenced => return Err(over()),
            Linked::Missing => return refuse(NOT_YOURS.into()),
            Linked::Refused(_) => {
                let why = "This task takes nothing any more, so nothing was linked.";
                return Err(Refusal::new(Problem::Blocked, why));
            }
        };
        self.changed();
        self.read_first(&all, &ids.artifact).await?;
        self.outside_for(&worker, &all, &ids.artifact).await
    }

    pub(super) async fn wait_outside(
        &self,
        worker: &Worker,
        call: &str,
        wait: WaitFor,
    ) -> Reply<Waits> {
        let worker = holder(worker);
        if let Some(made) = self.made(&worker, call).await? {
            return waits(&made);
        }
        self.may_end(&worker)?;
        let all = self.all_kinds().await?;
        let mut on = Vec::new();
        for one in wait.on {
            let there = self.store.artifact(SPACE, &one.artifact).await?;
            let kind = there.map(|there| there.artifact.kind).unwrap_or_default();
            // Nobody waits for a program that may not run, or for a word that never comes.
            if let Some(known) = all.named(&kind) {
                all.usable(&kind)?;
                let wanted = one.events.iter().map(|event| Wanted {
                    event: event.clone(),
                    how: How::Wake,
                });
                wants(known, &wanted.collect::<Vec<_>>())?;
            }
            on.push(WaitsFor {
                artifact: one.artifact,
                reading: one.reading,
                events: one.events,
            });
        }
        let written = self.write(&worker, &wait.note, &wait.handled).await?;
        let left_out = written.left_out.clone();
        let begun = self.begin_call(&worker, call, Tool::WaitFor, left_out);
        if let Some(made) = begun.await? {
            return waits(&made);
        }
        let days = wait.days.unwrap_or(DAYS);
        let saving = written.saving(&wait.note);
        let refuse = |why: String| Err(Refusal::new(Problem::Invalid, why));
        match self
            .store
            .wait_for(&worker, saving, &on, days, now())
            .await?
        {
            Waiting::Began | Waiting::Already => {}
            Waiting::NotSaved(progress) => return Err(not_saved(&progress)),
            Waiting::NotLinked(id) => {
                return refuse(format!(
                    "The news of {id} does not come to your phase, so nothing was saved and your run \
                     goes on. Link it with link_artifact first."
                ));
            }
            Waiting::NoSuchReading(id) => {
                return refuse(format!(
                    "{id} has no such `reading`, so nothing was saved and your run goes on. Call \
                     read_artifact and name the number that it gives you."
                ));
            }
        }
        fault::point("waits");
        self.after_save(&worker, &written).await;
        // Before anything else can fail, because the run is over in any case.
        self.over(&worker, project_of(&written.standing)?);
        self.look_soon.notify_one();
        waits(&self.just_made(&worker, call).await?)
    }

    /// The owner answers it, or a rule of theirs allows it at once.
    pub(super) async fn propose_outside(
        &self,
        worker: &Worker,
        call: &str,
        wanted: ProposeAction,
    ) -> Reply<ActionProposed> {
        let role = worker.role;
        let worker = holder(worker);
        let refuse = |problem, why: String| Err(Refusal::new(problem, why));
        let all = self.all_kinds().await?;
        // It says so if the artifact is none of their business.
        let there = self.outside_for(&worker, &all, &wanted.artifact).await?;
        let whole = self.store.artifact(SPACE, &wanted.artifact).await?;
        let whole = whole.ok_or_else(|| nothing_here("artifact"))?.artifact;
        let known = all.usable(&whole.kind)?;
        let Some(action) = known.action_at(&whole, &wanted.action) else {
            let names: Vec<_> = there.actions.iter().map(|one| &*one.action).collect();
            let why = match names.is_empty() {
                true => "Nothing can be done there through Orchard.".into(),
                false => format!("There is no such action. Use one of: {}.", names.join(", ")),
            };
            return refuse(Problem::Invalid, why);
        };
        can_happen(&action)?;
        let given = wanted.input.into_iter().map(|one| {
            let of = action.inputs.iter().find(|input| input.name == one.name);
            Ok(InputValue {
                value: of_text(of, &one)?,
                name: one.name,
            })
        });
        let mut given = read_values(given.collect::<Reply<_>>()?)?;
        for (name, value) in &action.starts {
            given.entry(name.clone()).or_insert_with(|| value.clone());
        }
        action
            .attribute(&mut given, super::acting::posting_name(&whole).as_deref())
            .map_err(|why| Refusal::new(Problem::Invalid, why))?;
        let input = sent(&action, &given, &whole.version)?;
        let nameable = self.nameable(&wanted.artifact).await?;
        if let Err(why) = nameable.check(&action, &given) {
            let why = format!(
                "{why} Use the `id` of one of the `entries` in the answer of read_artifact."
            );
            return refuse(Problem::Invalid, why);
        }
        let words = words(&action, &input, whole.acts_as.clone());
        let new = WantedAction {
            artifact: &wanted.artifact,
            action: &wanted.action,
            input: &input,
            kind: &known.of_kind(&whole),
            reading: wanted.reading,
            digest: &known.digest,
            words: &words,
            why: wanted.why.trim(),
            call,
        };
        let id = match self.store.propose_action(&worker, new, now()).await? {
            store::Wanted::There(id) => id,
            store::Wanted::Fenced => return Err(over()),
            store::Wanted::NotLinked => return Err(nothing_here("artifact")),
            store::Wanted::Newer(reading) => {
                return refuse(
                    Problem::Outdated,
                    format!(
                        "It has changed since. Read it again, and propose this for reading {reading} if \
                         it is still right."
                    ),
                );
            }
            store::Wanted::TooMany => {
                let why = "So many proposals wait there for the owner that this one was not kept.";
                return refuse(Problem::Blocked, why.into());
            }
            store::Wanted::Refused(_) => {
                let why = "This task takes nothing any more, so nothing was proposed.";
                return refuse(Problem::Blocked, why.into());
            }
        };
        self.changed();
        let kept = self.store.action(SPACE, &id).await?.ok_or_else(lost)?;
        if kept.state == store::ActionState::Asks {
            let asker = match role {
                Role::Lead => Asker::Lead,
                _ => Asker::Worker,
            };
            self.act_for_agent(&all, known, &kept, (&worker, asker))
                .await?;
        }
        let kept = self.store.action(SPACE, &id).await?.ok_or_else(lost)?;
        let program_said = kept.says.clone();
        Ok(ActionProposed {
            program_said,
            ..proposed(kept)
        })
    }

    /// The news in what an agent takes now.
    pub(super) async fn changes_for(&self, given: &[GivenNews]) -> Reply<Vec<ChangeOutside>> {
        if given.is_empty() {
            return Ok(vec![]);
        }
        let all = self.all_kinds().await?;
        let there = self.store.artifacts(SPACE).await?;
        let told = given.iter().filter_map(|one| {
            let GivenNews { id, news: view, .. } = one;
            let artifact = there.iter().find(|there| there.id == view.artifact)?;
            let shown: &ArtifactNewsView = view;
            let known = all.named(&artifact.kind);
            let field = known.and_then(|known| known.kind.field_of_event(&shown.event));
            let news = news(known, artifact, shown);
            let ((was, is), theirs) = match field.is_some_and(|one| one.field.of.is_closed()) {
                true => ((news.was, news.is), (None, None)),
                // Nobody held it for the owner, so no word goes along that the action was not given.
                false if shown.action.is_some() => {
                    let gave = |own: &OwnAction| {
                        own.input.values().any(|one| Some(one) == shown.is.as_ref())
                    };
                    let own = shown.action.as_ref().is_some_and(gave);
                    ((None, None), (None, news.is.filter(|_| own)))
                }
                false => ((None, None), (news.was, news.is)),
            };
            Some(ChangeOutside {
                id: super::show::message_id(*id),
                artifact: artifact.id.clone(),
                event: news.event,
                says: news.says,
                reading: news.reading,
                at: news.at,
                was,
                is,
                action: shown.request.as_ref().map(|(one, _)| one.name.clone()),
                request: shown.request.as_ref().map(|(one, _)| RequestThere {
                    state: one.state.clone(),
                    why: one.why.clone(),
                    part: one.part.clone(),
                    also: one.also.clone(),
                    outcome: one.outcome.clone(),
                    next_at: None,
                    asked_for: one.asked_for.clone(),
                }),
                others_wrote: WroteOutside {
                    link: shown.request.as_ref().and_then(|(_, link)| link.clone()),
                    title: artifact.title.clone(),
                    was: theirs.0,
                    is: theirs.1,
                    entry: news.entry.map(to_read),
                },
                done_here: shown.action.as_ref().map(|one| DoneHere {
                    action: one.title.clone(),
                    by: super::acting::by(one.by),
                }),
                seen_before: one.seen_before,
            })
        });
        Ok(told.collect())
    }

    /// For the brief of a phase. The pull request of another change of the task is not for it.
    pub(super) async fn linked_to(
        &self,
        view: &TaskView,
        position: usize,
    ) -> Reply<Vec<LinkedOutside>> {
        let task = &view.summary.id;
        let phase = &view.summary.phases[position].id;
        let others = self.store.of_other_changes(SPACE, phase).await?;
        let there = self.store.artifacts(SPACE).await?;
        if there
            .iter()
            .all(|one| one.links.iter().all(|link| link.task != *task))
        {
            return Ok(vec![]);
        }
        let all = self.all_kinds().await?;
        let linked = there.iter().filter_map(|one| {
            let link = one.links.iter().find(|link| link.task == *task)?;
            let short = summary(&all, one);
            (!others.contains(&short.id)).then_some(LinkedOutside {
                id: short.id,
                kind: short.kind,
                role: link.role.clone(),
                state: short.state,
                said_by_others: TitleOutside { title: short.title },
            })
        });
        Ok(linked.collect())
    }
}

fn proposed(view: store::ActionView) -> ActionProposed {
    let request = view.request.as_ref().map(|one| RequestThere {
        state: one.state.map_or("sending", State::name).into(),
        why: one.why.map(|why| why.name().into()),
        part: one.part.clone(),
        also: one.also.clone(),
        outcome: one.outcome.clone(),
        next_at: one.next_at.map(moment),
        asked_for: None,
    });
    let one = shown(view);
    ActionProposed {
        id: one.id,
        action: one.action,
        changes: one.changes,
        state: one.state,
        at: one.at,
        request,
        program_said: None,
    }
}

/// An agent sends each value as text. The artifact type says what it is.
fn of_text(of: Option<&Input>, given: &InputAsText) -> Reply<Scalar> {
    let text = &given.value;
    let value = match of.map(|input| input.of) {
        Some(Type::YesNo) => text.parse().ok().map(Scalar::YesNo),
        Some(Type::Number) => text.trim().parse().ok().map(Scalar::Number),
        _ => Some(Scalar::Text(text.clone())),
    };
    value.ok_or_else(|| {
        let is = match of.map(|input| input.of) {
            Some(Type::YesNo) => "`true` or `false`",
            _ => "a number",
        };
        Refusal::new(Problem::Invalid, format!("{} has to be {is}.", given.name))
    })
}

/// The answer that the call got, made again from what the store knows.
pub(super) fn waits(made: &store::Made) -> Reply<Waits> {
    let (_, commit) = made.save.clone().ok_or_else(lost)?;
    Ok(Waits {
        commit,
        left_out: Extra::of(made),
    })
}
