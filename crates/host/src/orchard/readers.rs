//! Connected tools: any tool that the owner lets read what needs them and how every project stands.
//!
//! Each has a token in a private file of its own, and the store keeps only what the token hashes
//! to. The file also says where the Host is. Every start of the Host writes it again, with another
//! token: while no Host runs, another program can take its port and read what a tool sends there.

use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use orchard_core::point::Stage;
use orchard_store as store;

use super::{
    Orchard, SPACE, blocking, lock, nothing_here,
    owner::{Did, did, tap},
    places,
    runs::now,
    show, threads,
    worker::{PLAN_FINISHED, PLAN_OPEN},
};
use crate::{
    RunFile, data,
    desk::*,
    hash, own_name, secret,
    types::{
        AllowReader, Inbox, InboxItem, InboxKind, LineOf, Problem, Reader, Refusal, Section,
        TakeBackReader, TaskStage,
    },
};

/// The page with everything that needs the owner.
const HOME: &str = "needs-you";
/// The most things that one answer names.
const MOST: usize = 50;
/// The longest text of anybody in an answer. The whole of it is on the page.
const LONGEST: usize = 300;
const LONGEST_NAME: usize = 100;

impl Orchard {
    fn reader_file(&self, reader: &str) -> PathBuf {
        self.places.readers().join(reader)
    }

    pub(super) async fn show_readers(&self) -> Reply<Vec<Reader>> {
        let views = self.store.readers(SPACE).await?;
        let mut can_read = BTreeSet::new();
        for view in &views {
            // Not always: at a start the file could not be written, or somebody changed it since.
            if let Ok(file) = RunFile::read(&self.reader_file(&view.id))
                && let Some(outside) = self.outside.get()
                && file == RunFile::new(outside.port, file.token.clone(), &outside.key)
                && self.store.reader(SPACE, &hash(&file.token)).await?.as_ref() == Some(&view.id)
            {
                can_read.insert(view.id.clone());
            }
        }
        let used = lock(&self.readers_used);
        let readers = views.into_iter().map(|view| Reader {
            cut_off: !can_read.contains(&view.id),
            last_used_at: used.get(&view.id).copied().map(show::moment),
            command: vec![
                self.options.program.display().to_string(),
                "mcp".into(),
                "--reader".into(),
                self.reader_file(&view.id).display().to_string(),
            ],
            id: view.id,
            name: view.name,
            allowed_at: view.allowed_at,
            may_draft: view.may_draft,
            choice: view.choice,
            drafts: view.drafts,
        });
        Ok(readers.collect())
    }

    pub(super) async fn let_read(&self, owner: &str, allow: &AllowReader) -> Reply<Vec<Reader>> {
        let name = allow.name.trim();
        let long = name.chars().count() > LONGEST_NAME;
        if name.is_empty() || long || name.chars().any(|c| c.is_control() || unseen(c)) {
            let why = "The name is one line of at most 100 characters.";
            return Err(Refusal::new(Problem::Invalid, why));
        }
        let _turn = self.owner_turn.lock().await;
        let token = secret::random::<32>();
        let tap = tap(owner, &allow.request_id);
        match did(self.store.allow_reader(tap, name, &hash(&token)).await?)? {
            Did::Now(reader) => self.write_reader(&reader, token).await?,
            // The file may have failed then.
            Did::Before(reader) if !self.reader_file(&reader).exists() => {
                if (self.store.renew_reader(SPACE, &reader, &hash(&token))).await? {
                    self.write_reader(&reader, token).await?;
                }
            }
            Did::Before(_) => {}
        }
        self.everything_changed();
        self.show_readers().await
    }

    pub(super) async fn take_back(
        &self,
        owner: &str,
        reader: &str,
        take: &TakeBackReader,
    ) -> Reply<Vec<Reader>> {
        let _turn = self.owner_turn.lock().await;
        let done = (self.store).take_back_reader(tap(owner, &take.request_id), reader);
        did(done.await?)?;
        // Its token opens nothing any more. If the file stays, it goes at the next start.
        let _ = fs::remove_file(self.reader_file(reader));
        lock(&self.readers_used).remove(reader);
        self.everything_changed();
        self.show_readers().await
    }

    /// At each start, before anybody is answered. A file whose reader ended goes.
    pub(super) async fn tell_readers(&self) -> Reply<()> {
        let mut own = BTreeSet::new();
        for reader in self.store.readers(SPACE).await? {
            let token = secret::random::<32>();
            // Without this the token before would still count, so nothing starts then.
            (self.store.renew_reader(SPACE, &reader.id, &hash(&token))).await?;
            if let Err(refusal) = self.write_reader(&reader.id, token).await {
                eprintln!(
                    "The connected tool {} cannot read until Orchard starts again: {}",
                    reader.name, refusal.message
                );
            }
            own.insert(self.reader_file(&reader.id));
        }
        for entry in fs::read_dir(self.places.readers())? {
            let path = entry?.path();
            if own.contains(&path) {
                continue;
            }
            if !is_reader(&path) {
                places::say_that_it_stays(&path);
                continue;
            }
            // It opens nothing, so Orchard starts also if it stays.
            if let Err(error) = fs::remove_file(&path) {
                eprintln!(
                    "{} is of no connected tool and stays: {error}",
                    path.display()
                );
            }
        }
        Ok(())
    }

    async fn write_reader(&self, reader: &str, token: String) -> Reply<()> {
        let Some(outside) = self.outside.get() else {
            return Err(Refusal::new(Problem::Failed, "Orchard has just started."));
        };
        let file = RunFile::new(outside.port, token, &outside.key).to_json();
        let path = self.reader_file(reader);
        let written: io::Result<()> = blocking(move || data::write_private(&path, &file)).await?;
        Ok(written?)
    }

    /// Where the owner opens it, as a whole address.
    pub(super) fn page(&self, place: &str) -> String {
        let port = self.outside.get().map_or(0, |outside| outside.port);
        format!("http://{}/#/{place}", own_name(port))
    }
}

/// Whether Orchard wrote it, or was still writing it when it died.
fn is_reader(file: &Path) -> bool {
    let name = file.file_name().and_then(OsStr::to_str).unwrap_or_default();
    let number = name.strip_suffix(".new").unwrap_or(name).strip_prefix('e');
    number
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|one| one.is_ascii_digit()))
}

/// Characters that nobody sees, and that can hide words or turn a line around.
fn unseen(c: char) -> bool {
    matches!(c,
        '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}'
        | '\u{e0000}'..='\u{e0fff}')
}

/// On one line, without what nobody sees, and cut.
fn words(by: WrittenBy, text: &str) -> Words {
    let seen: String = text.chars().filter(|c| !unseen(*c)).collect();
    let mut line = String::new();
    // A long text is not read to its end.
    for word in seen.split(|c: char| c.is_whitespace() || c.is_control()) {
        if line.chars().count() > LONGEST {
            break;
        }
        if !word.is_empty() {
            line += if line.is_empty() { "" } else { " " };
            line += word;
        }
    }
    if let Some((cut, _)) = line.char_indices().nth(LONGEST) {
        // One less, for the sign that something is missing.
        let last = line[..cut].char_indices().next_back();
        line.truncate(last.map_or(0, |(at, _)| at));
        line.push('…');
    }
    Words { by, text: line }
}

fn count(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// Who wrote the title of each task, if it was not the owner.
struct Titles(BTreeMap<String, WrittenBy>);

impl Titles {
    fn of(&self, id: &str, title: &str) -> NamedTask {
        let by = self.0.get(id).copied().unwrap_or(WrittenBy::Owner);
        NamedTask {
            id: id.into(),
            title: words(by, title),
        }
    }
}

/// What the owner does about it. Beside it stand only a worker's or the Lead's words. Orchard's own
/// notes can quote git or the system, with folders of the owner's, so they stay on the page.
fn asked(item: &InboxItem, by_lead: bool) -> Option<(&'static str, Option<Words>)> {
    Some(match item.kind {
        // Only one of them could stand beside it.
        InboxKind::Question if item.questions.is_some() => (
            "Answer the questions of one agent. The work waits for all of them. The page has them.",
            None,
        ),
        InboxKind::Question => {
            let by = match by_lead {
                true => WrittenBy::Lead,
                false => WrittenBy::Worker,
            };
            let said = Some(words(by, &item.title));
            ("Answer a question. The work waits for it.", said)
        }
        InboxKind::Result => (
            "Review a result. The work waits for it.",
            Some(words(WrittenBy::Worker, &item.detail)),
        ),
        InboxKind::Stopped => (
            "A worker ended without a result. The page says why. Decide how it goes on.",
            None,
        ),
        InboxKind::Continue => ("Let the next worker go on.", None),
        InboxKind::Action => (
            "Decide about a change outside of Orchard. The page says which one.",
            None,
        ),
        InboxKind::News => (
            "Read what somebody wrote outside of Orchard, and decide whether a worker gets it.",
            None,
        ),
        InboxKind::AcceptBrief => (
            "Read the brief and send it, so that an agent can design it.",
            None,
        ),
        InboxKind::ApproveDesign if item.is_design == Some(true) => (
            "Read and approve the design. Nothing is built before that.",
            None,
        ),
        InboxKind::ApproveDesign => (
            "Read and approve the brief. The work starts only after that.",
            None,
        ),
        InboxKind::Start => (
            "Start this phase. The page says if something is in its way.",
            None,
        ),
        InboxKind::Branch => (
            "An accepted commit is not in your repository yet. The page says why.",
            None,
        ),
        InboxKind::PullRequest => (
            "A pull request stopped halfway. The page says how far it came.",
            None,
        ),
        InboxKind::Rollout => (
            "Decide how a flag goes on. The page says why it stands still.",
            None,
        ),
        InboxKind::Wish => (
            "Decide whether a pull request is opened for accepted work. The page has what was proposed.",
            None,
        ),
        InboxKind::ToOpen => (
            "Send accepted work to its pull request. The page has what would be sent.",
            None,
        ),
        InboxKind::ToMerge => ("Decide whether to merge the pull request.", None),
        InboxKind::ToSettle => (
            "Say whether accepted work is merged. The page says what is known.",
            None,
        ),
        // These need nobody.
        InboxKind::Working | InboxKind::Waiting | InboxKind::LeadAnswered | InboxKind::Done => {
            return None;
        }
    })
}

/// Where the owner decides about it.
fn place_of(item: &InboxItem) -> String {
    let mut place = vec![];
    if let Some(phase) = &item.phase_id {
        place.push(format!("phase={phase}"));
    }
    if let Some(question) = &item.request_id {
        place.push(format!("question={question}"));
    }
    match item.kind {
        InboxKind::AcceptBrief => place.push("show=brief".into()),
        InboxKind::ApproveDesign => place.push("show=design".into()),
        _ => {}
    }
    match place.join("&") {
        all if all.is_empty() => format!("tasks/{}", item.task_id),
        all => format!("tasks/{}?{all}", item.task_id),
    }
}

impl ReaderDesk for Orchard {
    async fn may_read(&self, token_hash: &str) -> Reply<bool> {
        let Some(reader) = self.store.reader(SPACE, token_hash).await? else {
            return Ok(false);
        };
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.map_or(0, |now| i64::try_from(now.as_millis()).unwrap_or(0));
        // Only in memory, so that reading writes nothing.
        lock(&self.readers_used).insert(reader, now);
        Ok(true)
    }

    async fn what_needs_me(&self) -> Reply<NeedsMe> {
        let (known, inbox) = self.needs().await?;
        let tasks = &known.tasks;
        let titles = self.titles().await?;
        let strange = self.store.reviews_for_strangers(SPACE).await?;
        let projects = self.store.projects(SPACE).await?;
        let mut standing: BTreeMap<&str, StandingProject> = BTreeMap::new();
        for project in &projects {
            let open = |task: &&store::TaskSummary| {
                task.project == project.id && task.plan.stage == Stage::Open
            };
            let new = StandingProject {
                id: project.id.clone(),
                name: words(WrittenBy::Owner, &project.name),
                needs_you: 0,
                working: 0,
                waiting: 0,
                open_tasks: count(tasks.iter().filter(open).count()),
                paused: known.paused.contains(&project.id),
                waits_in_the_pause: (inbox.paused.iter())
                    .find(|there| there.project_id == project.id)
                    .map_or(0, |there| there.questions + there.others),
            };
            standing.insert(&project.id, new);
        }
        let tasks: BTreeMap<_, _> = (tasks.iter().chain(&known.put_away))
            .map(|task| (&*task.id, task))
            .collect();

        for item in &inbox.items {
            let task = tasks.get(&*item.task_id);
            let Some(project) = task.and_then(|task| standing.get_mut(&*task.project)) else {
                continue;
            };
            match item.section {
                Section::Working => project.working += 1,
                Section::Waiting => project.waiting += 1,
                // What needs the owner is counted below, and what a pause holds already is.
                Section::NeedsYou | Section::Settled | Section::Paused => {}
            }
        }
        let items = inbox.items.iter().map(|item| (&*item.id, item));
        let items: BTreeMap<_, _> = items.collect();
        let initiatives = self.store.initiatives(SPACE).await?;
        let mut needs_you = Vec::new();
        // The order of the page.
        for line in &inbox.lines {
            let mut of_project = |project: &str, what: &str, said: Option<Words>, place: &str| {
                let project = standing.get_mut(project)?;
                project.needs_you += 1;
                Some(Need {
                    what: what.into(),
                    project: Some(project.name.clone()),
                    task: None,
                    phase: None,
                    since: line.since.clone(),
                    said,
                    page: self.page(place),
                })
            };
            let need = match line.of {
                LineOf::Item => (items.get(&*line.id)).and_then(|item| {
                    let task = tasks.get(&*item.task_id)?;
                    let by_lead = task
                        .requests
                        .iter()
                        .any(|one| Some(&one.id) == item.request_id.as_ref() && one.worded.by_lead);
                    let (what, said) = asked(item, by_lead)?;
                    // A connected tool can reach all that the owner can, so like a Lead it hears nothing of it.
                    let said = said.filter(|_| !strange.contains(&task.id));
                    let phase = item.phase_id.as_ref();
                    let phase = phase.and_then(|id| task.phases.iter().find(|one| one.id == *id));
                    let place = place_of(item);
                    // An archived project stands nowhere, and what it still has to say is told.
                    let need = of_project(&task.project, what, said, &place).unwrap_or(Need {
                        what: what.into(),
                        project: None,
                        task: None,
                        phase: None,
                        since: line.since.clone(),
                        said: None,
                        page: self.page(&place),
                    });
                    Some(Need {
                        task: Some(titles.of(&task.id, &task.title)),
                        phase: phase.map(|phase| words(WrittenBy::Workflow, &phase.name)),
                        ..need
                    })
                }),
                LineOf::List => {
                    let what = "The Lead proposes a list of new tasks. Accept or decline it.";
                    let project = &line.id;
                    let place = match line.message {
                        Some(message) => format!("projects/{project}/proposal?message={message}"),
                        None => format!("projects/{project}/proposal"),
                    };
                    of_project(project, what, None, &place)
                }
                LineOf::Lead => {
                    let what = "Your message to the Lead waits until you start the Lead.";
                    of_project(&line.id, what, None, HOME)
                }
                LineOf::Initiative => {
                    let one = initiatives.iter().find(|one| one.id == line.id);
                    one.and_then(|one| {
                        let what = "Say whether this initiative is complete.";
                        let said = Some(words(WrittenBy::Owner, &one.name));
                        of_project(&one.project, what, said, &format!("initiatives/{}", one.id))
                    })
                }
                // The page has the message. A thread begins with another one, which can be answered.
                LineOf::Thread => Some(Need {
                    what: "Your message in a thread waits until you start its agent.".into(),
                    project: None,
                    task: None,
                    phase: None,
                    since: line.since.clone(),
                    said: None,
                    page: self.page(&format!("threads/{}", line.id)),
                }),
                // Only counted, see `NeedsMe::drafts`.
                LineOf::Draft => None,
            };
            needs_you.extend(need);
        }
        if inbox.left_runs > 0 {
            let what = match inbox.left_runs {
                1 => "An agent that a plugin started may still work, and only you can look.".into(),
                n => format!(
                    "{n} agents that plugins started may still work, and only you can look."
                ),
            };
            needs_you.insert(
                0,
                Need {
                    what,
                    project: None,
                    task: None,
                    phase: None,
                    since: None,
                    said: None,
                    page: self.page(HOME),
                },
            );
        }
        let left_out = count(needs_you.len().saturating_sub(MOST));
        needs_you.truncate(MOST);
        // In the order of the page, which is the one in which they were added. If there are too many,
        // those without anything for the owner go first.
        let mut projects: Vec<_> = (projects.iter())
            .filter_map(|project| standing.remove(&*project.id))
            .collect();
        let projects_left_out = count(projects.len().saturating_sub(MOST));
        if projects_left_out > 0 {
            projects.sort_by_key(|project| project.needs_you == 0);
            projects.truncate(MOST);
        }
        Ok(NeedsMe {
            needs_you,
            left_out,
            projects,
            projects_left_out,
            drafts: count(self.store.drafts(SPACE).await?.len()),
        })
    }

    async fn plan_to_read(&self, project: &str) -> Reply<PlanToRead> {
        let known = self.store.projects(SPACE).await?;
        let known = known.into_iter().find(|one| one.id == project);
        let known = known.ok_or_else(|| nothing_here("project"))?;
        let titles = self.titles().await?;
        // Those of every project, because one can wait for a task elsewhere.
        let all = self.store.task_lines(SPACE, None).await?;
        let named: BTreeMap<_, _> = all.iter().map(|one| (&*one.id, &*one.title)).collect();
        let own = all.iter().filter(|task| task.project == project);
        let (mut finished, mut open): (Vec<_>, Vec<_>) = (own.map(show::summary))
            .partition(|task| matches!(task.stage, TaskStage::Done | TaskStage::Dropped));
        let tasks_left_out = count(open.len().saturating_sub(PLAN_OPEN));
        let finished_left_out = count(finished.len().saturating_sub(PLAN_FINISHED));
        open.truncate(PLAN_OPEN);
        finished.truncate(PLAN_FINISHED);
        let initiatives = self.store.initiatives(SPACE).await?;
        let mut initiatives: Vec<_> = (initiatives.into_iter())
            .filter(|one| one.project == project && one.confirmed.is_none())
            .collect();
        let initiatives_left_out = count(initiatives.len().saturating_sub(MOST));
        initiatives.truncate(MOST);
        let by_owner = |text: &str| words(WrittenBy::Owner, text);
        Ok(PlanToRead {
            project: by_owner(&known.name),
            paused: known.pause.now.is_some(),
            tasks: (open.into_iter())
                .map(|task| TaskToRead {
                    task: titles.of(&task.id, &task.title),
                    stage: task.stage,
                    phases: (task.phases.into_iter())
                        .map(|phase| PhaseToRead {
                            name: words(WrittenBy::Workflow, &phase.name),
                            status: phase.status,
                        })
                        .collect(),
                    waits: (task.waits.into_iter())
                        .map(|wait| WaitToRead {
                            on: titles.of(&wait.on, named.get(&*wait.on).unwrap_or(&"")),
                            until: wait.until,
                        })
                        .collect(),
                    initiative: task.initiative_id,
                    page: self.page(&format!("tasks/{}", task.id)),
                })
                .collect(),
            tasks_left_out,
            finished: (finished.into_iter())
                .map(|task| FinishedToRead {
                    task: titles.of(&task.id, &task.title),
                    stage: task.stage,
                })
                .collect(),
            finished_left_out,
            initiatives: (initiatives.into_iter())
                .map(|one| InitiativeToRead {
                    name: by_owner(&one.name),
                    goal: by_owner(&one.goal),
                    reached_when: by_owner(&one.reached_when),
                    id: one.id,
                })
                .collect(),
            initiatives_left_out,
        })
    }
}

impl Orchard {
    /// Everything that needs the owner, with the tasks that it is about.
    pub(super) async fn needs(&self) -> Reply<(store::InboxView, Inbox)> {
        let known = self.store.inbox(SPACE).await?;
        let linked = self.linked().await?;
        let mut items = show::inbox(
            &known,
            &self.around(None).await?,
            &self.half_sent().await?,
            &self.wishes_for_owner().await?,
            &self.after_the_yes(&known, &linked).await?,
        );
        let talks = self.store.threads(SPACE).await?.into_iter();
        let now = now();
        let more = show::More {
            leads: self.store.leads_to_start(SPACE).await?,
            proposals: self.store.open_proposals(SPACE).await?,
            drafts: self.store.drafts(SPACE).await?,
            left_runs: self.store.left_by_plugins(SPACE).await?.len(),
            kinds: linked.standing(),
            threads: (talks.filter(|one| threads::needs_a_tap(one, now))).collect(),
        };
        let kinds = linked.for_access();
        let mut earlier = vec![];
        if !kinds.is_empty() {
            // A stopped rule normally leaves a one-time question. Never offer a tap the artifact type cannot take.
            for (there, unavailable) in linked.unavailable() {
                if !there.links.iter().any(|link| {
                    link.confirmed
                        && known.tasks.iter().any(|task| {
                            task.id == link.task
                                && matches!(task.plan.stage, Stage::OnItsWay | Stage::Done)
                        })
                }) {
                    continue;
                }
                let Some(kind) = kinds.get(&there.id) else {
                    continue;
                };
                for one in self.store.rules_here(SPACE, &there.id, kind, now).await? {
                    let Some(detail) = unavailable.get(&one.rule.action) else {
                        continue;
                    };
                    let Some(task) = known.tasks.iter().find(|task| task.id == one.task) else {
                        continue;
                    };
                    if !matches!(one.access, store::RuleAccess::Ended(_))
                        || one.asked_owner
                        || one
                            .rule
                            .choice
                            .allows(
                                orchard_core::artifact::Asker::Orchard,
                                &Default::default(),
                                &one.fields,
                                one.standing,
                                None,
                            )
                            .is_err()
                    {
                        continue;
                    }
                    items.push(InboxItem {
                        id: format!("{}:stopped:{}:{}", task.id, there.id, one.rule.action),
                        section: Section::NeedsYou,
                        kind: InboxKind::Action,
                        title: there.title.clone(),
                        detail: detail.clone(),
                        why: one.access.asks_once().map(str::to_owned),
                        at: show::moment(there.changed_at),
                        artifact_id: Some(there.id.clone()),
                        ..show::item(task)
                    });
                }
            }
            for one in self.store.waiting_for_access(SPACE, &kinds).await? {
                let Some(task) = known.tasks.iter().find(|task| task.id == one.task) else {
                    continue;
                };
                let Some(title) = linked.title(&one.artifact) else {
                    continue;
                };
                if let Some(shown) = one.earlier
                    && !task.plan.held
                {
                    earlier.push(crate::types::EarlierPublication {
                        link_id: one.link,
                        task_id: one.task,
                        artifact_id: one.artifact,
                        title: title.into(),
                        task: task.title.clone(),
                        comment: one.comment,
                        change: one.change,
                        shown,
                    });
                    continue;
                }
                items.push(InboxItem {
                    id: format!("{}:access:{}", task.id, one.link),
                    section: Section::NeedsYou,
                    kind: InboxKind::Action,
                    title: title.into(),
                    detail: "Needs permission for this task.".into(),
                    artifact_id: Some(one.artifact),
                    ..show::item(task)
                });
            }
        }
        let mut inbox = show::needs(&known, items, more);
        inbox.earlier = (!earlier.is_empty()).then_some(earlier);
        Ok((known, inbox))
    }

    async fn titles(&self) -> Reply<Titles> {
        let proposed = self.store.proposed_tasks(SPACE).await?.into_iter();
        let drafted = self.store.drafted_tasks(SPACE).await?.into_iter();
        let others = self.store.titled_by_others(SPACE).await?.into_iter();
        let proposed = proposed.map(|task| (task, WrittenBy::Lead));
        let drafted = drafted.map(|task| (task, WrittenBy::Tool));
        let others = others.map(|task| (task, WrittenBy::Others));
        Ok(Titles(proposed.chain(drafted).chain(others).collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(task: &str, kind: InboxKind, section: Section) -> InboxItem {
        InboxItem {
            id: format!("{task}:{kind:?}"),
            section,
            kind,
            title: "Which one?".into(),
            detail: "/home/drew/bells is not there".into(),
            task_id: task.into(),
            project: "Bells".into(),
            at: String::new(),
            change_id: None,
            phase_id: None,
            request_id: None,
            artifact_id: None,
            action_id: None,
            questions: None,
            unreviewed: None,
            why: None,
            step: None,
            is_design: None,
        }
    }

    #[test]
    fn a_rollout_notice_opens_the_task_at_its_question() {
        let notice = item("t", InboxKind::Rollout, Section::NeedsYou);
        assert_eq!(place_of(&notice), "tasks/t");
    }

    #[test]
    fn a_yes_leads_to_the_text_that_it_is_about() {
        let about = |kind, is_design| {
            let one = InboxItem {
                is_design,
                ..item("t", kind, Section::NeedsYou)
            };
            let what = asked(&one, false).unwrap().0;
            (place_of(&one), what.contains("approve the design"))
        };
        let brief = ("tasks/t?show=brief".to_owned(), false);
        assert_eq!(about(InboxKind::AcceptBrief, None), brief);
        // Where nobody designs, the brief has kept the name that it always had in the address.
        let plain = ("tasks/t?show=design".to_owned(), false);
        assert_eq!(about(InboxKind::ApproveDesign, None), plain);
        let design = ("tasks/t?show=design".to_owned(), true);
        assert_eq!(about(InboxKind::ApproveDesign, Some(true)), design);
    }

    /// Orchard's notes can name folders of the owner's.
    #[test]
    fn only_a_worker_or_the_lead_is_quoted() {
        use InboxKind::*;
        for kind in [
            Stopped,
            Continue,
            AcceptBrief,
            ApproveDesign,
            Start,
            Branch,
            PullRequest,
            ToOpen,
            ToSettle,
            ToMerge,
        ] {
            let (_, said) = asked(&item("t1", kind, Section::NeedsYou), false).unwrap();
            assert_eq!(said, None, "{kind:?}");
        }
        let question = item("t1", Question, Section::NeedsYou);
        let several = InboxItem {
            questions: Some(3),
            ..item("t1", Question, Section::NeedsYou)
        };
        let (what, said) = asked(&several, false).unwrap();
        assert!(what.contains("the questions") && said.is_none(), "{what}");
        for (by_lead, by) in [(false, WrittenBy::Worker), (true, WrittenBy::Lead)] {
            let (_, said) = asked(&question, by_lead).unwrap();
            assert_eq!(said, Some(words(by, "Which one?")));
        }
    }

    #[test]
    fn a_text_is_one_short_line_and_hides_nothing() {
        let said = |text: &str| words(WrittenBy::Worker, text).text;
        assert_eq!(
            said(" Which\n\n clock\t\u{7}counts? "),
            "Which clock counts?"
        );
        // Words that only a model would see, and a line that reads backwards.
        let tags: String = "approve"
            .chars()
            .map(|c| char::from_u32(0xe0000 + c as u32).unwrap())
            .collect();
        assert_eq!(said(&format!("Do{tags}ne\u{202e}")), "Done");
        assert_eq!(said(&"ä".repeat(LONGEST)), "ä".repeat(LONGEST));
        let cut = said(&"ä ".repeat(LONGEST));
        assert_eq!(cut.chars().count(), LONGEST);
        assert!(cut.ends_with('…'));
        assert_eq!(said(&"ä".repeat(100_000)).chars().count(), LONGEST);
    }
}
