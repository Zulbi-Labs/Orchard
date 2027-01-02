//! Pull requests that somebody besides the owner wants to open: what an agent asks for, and the right that
//! the owner can give for it. Everything goes the way of the owner's own tap in [`super::sending`], which
//! says what would be sent. See decision 014.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use orchard_core::{
    artifact::{Value, Values, Who, shown as in_words},
    effective::{Effective, Place},
    loose_words::{apart, seen},
    may_create::{Begins, Bound, Right, Then, Whose, Work},
    needs_person::Action,
    point::Stage,
};
use orchard_runner::{Account, Held, SignIn};
use orchard_store::{
    self as store, CreateRule, GH, NewWish, Old, OneChange, ProjectView, RulesFor, SendingState,
    SendingView, Stops, TaskView, ToCreate, WishState, WishView, Wished,
};

use super::{
    Orchard, Reply, SPACE,
    agents_outside::NOT_YOURS,
    artifacts::is_of_gh,
    fault, lock,
    owner::{did, outdated, tap},
    runner,
    runs::now,
    sending::{
        Accepting, LONGEST_TEXT, LONGEST_TITLE, New, Of, Ready, address, author_of, becomes,
        begins, blocked, named, new_sending, one_line, place_of_kinds, signed, title_problem,
        waits_for_below, went_to,
    },
    show,
    who_may::{of_core, who},
    worker::{holder, over},
};
use crate::{
    by_use::Token,
    desk::{CreateAnswer, CreateArtifact, InputAsText, Worker},
    types::{WishState as WishIs, *},
};

/// How often Orchard tries before the owner hears why it does not work. It tries about once a minute.
const TRIES: u32 = 3;

/// How often each accepted result was tried in vain, by its ID. Whoever holds it is the only one that
/// opens anything without a tap.
pub(super) type Tries = tokio::sync::Mutex<HashMap<String, u32>>;

pub(super) fn by(by: store::WishBy) -> WishBy {
    match by {
        store::WishBy::Agent => WishBy::Agent,
        store::WishBy::Lead => WishBy::Lead,
        store::WishBy::Rule => WishBy::Rule,
    }
}

/// Stands for the place and for how it is opened there.
fn how(to: &store::UpstreamView, new: Option<&New>) -> String {
    let opens = new.and_then(|new| Some((&new.known, new.creates.as_ref()?)));
    let opens = opens.map(|(known, creates)| (&known.kind.name, known.shown(creates)));
    let at = (&to.host, &to.repository, &to.branch);
    serde_json::json!([at, to.opens, opens]).to_string()
}

fn because(old: Old) -> &'static str {
    match old {
        Old::Dropped => "The task was dropped since.",
        Old::LeftOut => "The design does not have this change any more.",
        Old::NotAccepted => "The result that it was for was sent back or taken back.",
        Old::OtherRun => "Somebody worked on it since.",
        Old::OtherCommit => "What was accepted in the end has another commit.",
        Old::Replaced => "Another request for this task took its place.",
    }
}

/// For a page that also says that it did not finish, and what is at GitHub already.
fn stopped(why: Stops) -> &'static str {
    match why {
        Stops::Place(why) => why,
        Stops::Declined => "You stopped it.",
        Stops::RuleEnded => "You took back the right that sent it, or gave another one.",
        Stops::Paused => "This project was paused.",
        Stops::NeedsPerson => "You chose that this always needs a person here.",
        Stops::Dropped => "You dropped this task.",
        Stops::CameBack(why) => why.says(),
        Stops::Elsewhere => "This project's work goes somewhere else now.",
        Stops::Changed => "The result that it was for does not count any more.",
    }
}

const OTHER_WAY: &str = "Where it goes or how it is opened there is different since.";

/// The words of an agent, as they can be sent. None of them does anything on GitHub.
fn read(input: &[InputAsText], creates: Option<&Effective>) -> Reply<Values> {
    let refuse = |why: String| Err(Refusal::new(Problem::Invalid, why));
    let mut all = Values::new();
    for InputAsText { name, value } in input {
        if let Some((fixed, true)) = begins(creates, name) {
            let title = creates.and_then(|one| one.fixed.iter().find(|(it, _)| it.name == *name));
            let titles = title.map(|(it, _)| &it.value_titles);
            let fixed = titles.map_or_else(String::new, |titles| in_words(fixed, titles));
            return refuse(format!(
                "The owner chose that `{name}` is always “{fixed}” there. Leave it out."
            ));
        }
        let of_agent = apart(&seen(value));
        let (value, most) = match &**name {
            "title" => (Value::Text(one_line(&of_agent)), LONGEST_TITLE),
            "text" => (Value::Text(of_agent.trim().to_owned()), LONGEST_TEXT),
            "draft" => match value.trim().parse() {
                Ok(draft) => (Value::YesNo(draft), 0),
                Err(_) => return refuse("`draft` has to be `true` or `false`.".into()),
            },
            _ => return refuse(format!("There is no input `{name}`.")),
        };
        if let Value::Text(text) = &value {
            if text.is_empty() {
                return refuse(format!(
                    "`{name}` is empty. Leave it out if Orchard's own is fine."
                ));
            }
            if text.chars().count() > most {
                return refuse(format!("`{name}` can have {most} characters at most."));
            }
        }
        if all.insert(name.clone(), value).is_some() {
            return refuse(format!("`{name}` is there twice."));
        }
    }
    Ok(all)
}

fn text<'a>(input: &'a Values, name: &str) -> Option<&'a String> {
    match input.get(name) {
        Some(Value::Text(text)) => Some(text),
        _ => None,
    }
}

fn actions(all: &[ActsThen]) -> Vec<Then> {
    all.iter()
        .filter(|one| one.asks.is_none())
        .map(|one| Then {
            action: one.action.clone(),
            shown: one.shown.clone(),
            title: one.title.clone(),
        })
        .collect()
}

fn bound_of(sends: &Sends, account: Option<Account>) -> Bound {
    let becomes = sends.becomes.as_ref();
    let (account, signed_in) = account.map_or_else(Default::default, |one| (one.id, one.name));
    Bound {
        host: sends.host.clone(),
        repository: sends.repository.clone(),
        base: sends.base.clone(),
        public: sends.public,
        internal: sends.internal,
        author: sends.author.clone(),
        account,
        signed_in,
        by_itself: becomes.map_or_else(Vec::new, |one| actions(&one.by_itself)),
    }
}

/// What the owner chose for it, which the sentence has to say.
fn begins_there(creates: &Effective) -> Begins {
    let whose = |name| match begins(Some(creates), name) {
        None => Whose::Orchard,
        Some((_, false)) => Whose::Owner,
        Some((_, true)) => Whose::OnlyOwner,
    };
    Begins {
        title: whose("title"),
        text: whose("text"),
        draft_is_fixed: begins(Some(creates), "draft").is_some_and(|(_, fixed)| fixed),
    }
}

/// Each right that fits this place. What the owner fixed at the artifact type is no choice here, and one that
/// begins as a draft there is one.
fn choices(bound: &Bound, creates: &Effective) -> Vec<Right> {
    let fixed = |name| begins(Some(creates), name).filter(|(_, fixed)| *fixed);
    let draft = begins(Some(creates), "draft");
    let draft = draft.map(|(value, fixed)| (*value == Value::YesNo(true), fixed));
    let may_be = |is: bool| draft.is_none_or(|(starts, fixed)| starts == is || is && !fixed);
    let no_words = fixed("title").is_some() && fixed("text").is_some();
    let mut all = Vec::new();
    for who in [Who::Lead, Who::Worker, Who::ByItself] {
        for draft_is in [true, false] {
            for words in [false, true] {
                if may_be(draft_is) && !(words && no_words) {
                    let right = Right {
                        who,
                        draft: draft_is,
                        words,
                        bound: bound.clone(),
                    };
                    all.push(right.without_what_waits());
                }
            }
        }
    }
    all
}

/// What the owner says yes to beside a design.
#[derive(Default)]
pub(super) struct Drafts {
    bound: Bound,
    kind: String,
    digest: String,
    says: String,
    shown: String,
}

impl Drafts {
    pub(super) fn right(&self) -> store::DraftRight<'_> {
        store::DraftRight {
            bound: &self.bound,
            kind: &self.kind,
            digest: &self.digest,
            says: &self.says,
        }
    }
}

/// How an artifact type opens a new one in a project now, with everything that a right is bound to.
struct Opens {
    kind: String,
    digest: String,
    creates: Effective,
    bound: Bound,
}

fn mark(kind: &str, digest: &str, bound: &Bound) -> String {
    let actions: Vec<_> = bound
        .by_itself
        .iter()
        .map(|one| (&one.action, &one.shown))
        .collect();
    crate::hash(&serde_json::json!([kind, digest, bound.account, actions]).to_string())
}

impl Opens {
    fn shown(&self) -> String {
        mark(&self.kind, &self.digest, &self.bound)
    }

    /// Why the right of the owner is about something else, if it is.
    fn differs_from(&self, rule: &CreateRule) -> Option<String> {
        ((&self.kind, &self.digest) != (&rule.kind, &rule.digest)).then(|| {
            "How a pull request is opened there has changed since you allowed this.".to_owned()
        })
    }
}

/// For an agent that asks for what was sent already. What GitHub said about a failure is for the
/// owner, because those are words of others.
fn how_it_went(task: String, change: Option<&OneChange>) -> CreateAnswer {
    let sending = change.and_then(|change| change.line.sending.as_ref());
    let what = sending.map(|one| &one.what);
    let number = match sending.map(|one| &one.state) {
        Some(SendingState::Opened { number, .. }) => Some(*number),
        _ => None,
    };
    let half = matches!(
        sending.map(|one| &one.state),
        Some(SendingState::Half { .. })
    );
    let link = number.zip(what);
    CreateAnswer {
        task,
        state: number.map_or("sending", |_| "opened").into(),
        why: half.then(|| "It stopped halfway. Orchard or the owner goes on with it.".into()),
        artifact: sending.and_then(|one| one.artifact.clone()),
        link: link.map(|(number, what)| address(&what.host, &what.repository, number)),
    }
}

fn can_still_open(line: &store::LineView) -> bool {
    if line.is_out || line.is_merged {
        return false;
    }
    let Some(sent) = &line.sending else {
        return true;
    };
    match sent.state {
        SendingState::Opened {
            stood: store::Stood::Open,
            ..
        } => sent.artifact.is_none(),
        SendingState::Opened {
            stood: store::Stood::Merged,
            ..
        } => sent.accepted.is_none(),
        SendingState::Opened {
            stood: store::Stood::Closed,
            ..
        }
        | SendingState::Sending
        | SendingState::Half { .. } => true,
    }
}

impl Orchard {
    /// Who opens one in this project now, and what stands for that in a wish.
    async fn how_now(&self, project: &ProjectView) -> Reply<(String, Option<New>)> {
        let to = named(project)?;
        let new = becomes(&self.all_kinds().await?, to)?;
        Ok((how(to, new.as_ref()), new))
    }

    /// Keeps what an agent wants to open. Nothing leaves here.
    pub(super) async fn wish_for(
        &self,
        worker: &Worker,
        call: &str,
        wanted: CreateArtifact,
    ) -> Reply<CreateAnswer> {
        let worker = holder(worker);
        let task = self.task_for(&worker, wanted.task).await?;
        let view = self.task_view(&task).await?;
        if view.review.is_some() {
            return Err(blocked(
                "This task only reads what somebody else wrote, so nothing of it can be opened.",
            ));
        }
        // A worker asks for the change that it builds.
        let own = view
            .phases
            .iter()
            .position(|phase| phase.id == worker.phase);
        let own = own.and_then(|own| view.summary.phases[own].line.as_deref());
        let change = match (own, wanted.change.as_deref().map(str::trim)) {
            (None, Some(name)) => {
                let mut named = view.named();
                let one = named.find(|one| one.name.as_deref() == Some(name));
                view.change(one.map(|one| &*one.id))
                    .filter(|_| one.is_some())
            }
            (own, _) => view.change(own),
        };
        let project = self.project_view(&view.summary.project).await?;
        let (how, new) = self.how_now(&project).await?;
        let creates = new.as_ref().and_then(|new| new.creates.as_ref());
        let input = read(&wanted.input, creates)?;
        let why = seen(wanted.why.trim());
        let new = NewWish {
            call,
            task: &task,
            change: wanted.change.as_deref().map(str::trim),
            input: &input,
            why: &why,
            how: &how,
        };
        let wish = match self.store.wish_to_create(&worker, new, now()).await? {
            Wished::There(wish) => *wish,
            Wished::Fenced => return Err(over()),
            Wished::NotTheirs => return Err(Refusal::new(Problem::Invalid, NOT_YOURS)),
            Wished::NoResult => {
                return Err(blocked(
                    "There is nothing to open: no step that builds handed in anything yet.",
                ));
            }
            Wished::WhichChange(names) => {
                return Err(Refusal::new(
                    Problem::Invalid,
                    match names.is_empty() {
                        true => "The design of this task names no changes, so leave `change` out."
                            .into(),
                        false => format!(
                            "This task has several changes, each with a pull request of its own. Say \
                             in `change` which one: {}.",
                            names.join(", ")
                        ),
                    },
                ));
            }
            Wished::IsSent => return Ok(how_it_went(task, change.as_ref())),
            Wished::Refused(_) => {
                return Err(blocked(
                    "This task takes nothing any more, so nobody was asked.",
                ));
            }
        };
        fault::point("wish kept");
        self.changed();
        self.create_soon();
        let (state, why) = match wish.state {
            WishState::Sent => return Ok(how_it_went(task, change.as_ref())),
            WishState::Declined => ("declined", Some("The owner does not want it.")),
            WishState::Old(old) => ("old", Some(because(old))),
            WishState::PutAway => ("old", Some("The owner put it away.")),
            WishState::Waits => ("waits", None),
            WishState::Asks => ("asks", None),
        };
        Ok(CreateAnswer {
            task,
            state: state.into(),
            why: why.map(str::to_owned),
            artifact: None,
            link: None,
        })
    }

    /// Why nobody can send this one any more. The store knows about the work, and the Host about the way.
    async fn is_old(&self, wish: &WishView, project: &ProjectView) -> Reply<Option<String>> {
        if let WishState::Old(old) = wish.state {
            return Ok(Some(because(old).into()));
        }
        Ok(match self.how_now(project).await {
            Ok((how, _)) => (how != wish.how).then(|| OTHER_WAY.into()),
            Err(refusal) => Some(refusal.message),
        })
    }

    /// The one that the owner can send now with their own tap. With `accepting`, also one that only
    /// waits until these files are accepted.
    pub(super) async fn wish_to_send(
        &self,
        view: &OneChange,
        project: &ProjectView,
        accepting: Option<&str>,
    ) -> Reply<Option<WishView>> {
        let wish = self.store.wish(SPACE, &view.line.id).await?;
        let Some(wish) = wish.filter(|wish| match wish.state {
            WishState::Asks => true,
            WishState::Waits => accepting.is_some() && accepting == wish.files.as_deref(),
            _ => false,
        }) else {
            return Ok(None);
        };
        let old = self.is_old(&wish, project).await?;
        Ok(old.is_none().then_some(wish))
    }

    /// The same for the page of the task, also if it only waits or is out of date.
    pub(super) async fn wish_on_page(
        &self,
        view: &OneChange,
        project: &ProjectView,
    ) -> Reply<Option<Wish>> {
        let Some(wish) = self.store.wish(SPACE, &view.line.id).await? else {
            return Ok(None);
        };
        if let WishState::Sent | WishState::Declined | WishState::PutAway = wish.state {
            return Ok(None);
        }
        let old = self.is_old(&wish, project).await?;
        let state = match (&old, wish.state) {
            (Some(_), _) => WishIs::Old,
            (None, WishState::Waits) => WishIs::Waits,
            (None, _) => WishIs::Asks,
        };
        let allowed = match state {
            WishIs::Old => false,
            WishIs::Asks => self.is_covered(&view.line.id).await?,
            WishIs::Waits => {
                let rule = self.store.create_rule(SPACE, &project.id).await?;
                let no = self.store.no_to_wish(SPACE, &view.line.id).await?;
                let rests = self.store.asks_before_opening(SPACE, &wish.line).await?;
                let kept = self.store.kept_at_task(SPACE, &view.summary.id).await?;
                let mut kept = kept.iter();
                let is_kept = kept.any(|one| matches!(one.action, Action::Push | Action::Open));
                wish.problem.is_empty()
                    && !rests
                    && !wish.is_left
                    && no.is_none()
                    && !is_kept
                    && rule.is_some_and(|rule| wish.by.may(rule.right.who))
            }
        };
        Ok(Some(Wish {
            id: wish.id,
            by: by(wish.by),
            state,
            at: show::moment(wish.at),
            why: Some(wish.why).filter(|why| !why.is_empty()),
            problem: old.or(Some(wish.problem)).filter(|why| !why.is_empty()),
            allowed: allowed.then_some(true),
        }))
    }

    async fn opening_rule(
        &self,
        project: &str,
        task: &str,
        design: bool,
    ) -> Reply<Option<CreateRule>> {
        Ok(if design {
            self.store.draft_rule(SPACE, task).await?
        } else {
            self.store.create_rule(SPACE, project).await?
        })
    }

    pub(super) async fn opening_on_task(
        &self,
        project: &ProjectView,
        view: &TaskView,
        grants: &mut super::needs_person::Grants,
    ) -> Reply<()> {
        let current = self.how_now(project).await.ok().and_then(|(_, new)| new);
        let task = &view.summary.id;
        let mut pending = BTreeSet::new();
        let can_open = view.lines.iter().any(can_still_open);
        for design in [true, false] {
            let Some(rule) = self.opening_rule(&project.id, task, design).await? else {
                continue;
            };
            if let Some(creates) = current.as_ref().and_then(|new| opens_by(new, &rule)) {
                grants.opening(
                    rule.right.who,
                    design,
                    as_draft(&rule.right, None, Some(creates)),
                );
                break;
            }
            if can_open && let Some(to) = &project.upstream {
                grants.unchecked_opening();
                pending.insert((rule.kind, place_of_kinds(&to.host, &to.repository)));
            }
        }
        for line in view.lines.iter().filter(|line| can_still_open(line)) {
            if let Some(sent) = &line.sending
                && matches!(
                    sent.state,
                    SendingState::Half { .. } | SendingState::Sending
                )
                && let Some(name) = sent.what.confirms.as_ref().or(sent.what.opens.as_ref())
            {
                pending.insert((
                    name.clone(),
                    place_of_kinds(&sent.what.host, &sent.what.repository),
                ));
            }
        }
        if can_open && let (Some(new), Some(to)) = (&current, &project.upstream) {
            pending.insert((
                new.known.kind.name.clone(),
                place_of_kinds(&to.host, &to.repository),
            ));
        }
        for (name, place) in pending {
            let known = current
                .as_ref()
                .filter(|new| new.known.kind.name == name)
                .map(|new| new.known.of_kind_in(Place::At(&place)));
            for row in self
                .store
                .unchecked_after_opening(SPACE, task, &name, &place, known.as_ref())
                .await?
            {
                grants.unchecked_following(&row.action);
            }
        }
        let Some(new) = current else { return Ok(()) };
        // The same rules apply to every new request at this destination. A link
        // made by hand says nothing about which changes can still open their own.
        if view.review.is_none()
            && !matches!(view.summary.plan.stage, Stage::Done | Stage::Dropped)
            && view.lines.iter().any(can_still_open)
        {
            let to = named(project)?;
            let place = place_of_kinds(&to.host, &to.repository);
            let kind = new.known.of_kind_in(Place::At(&place));
            let whose = &[Who::ByItself, Who::Lead, Who::Worker];
            let rules = self.after_opening(task, &new, &kind, whose).await?;
            grants.artifact(
                "a new pull request",
                &new.known.kind.name,
                &kind,
                rules.iter().map(|rule| (rule, rule.actions(&kind))),
            );
        }
        Ok(())
    }

    async fn after_opening(
        &self,
        task: &str,
        new: &New,
        kind: &store::OfKind,
        whose: &[Who],
    ) -> Reply<Vec<store::RuleView>> {
        let rules = self
            .store
            .without_asking(
                SPACE,
                RulesFor::Task(task, None),
                (&new.known.kind.name, kind),
                whose,
            )
            .await?;
        Ok(rules
            .into_iter()
            .filter_map(|(rule, needs, access)| {
                (needs.always.is_none() && access == store::RuleAccess::Allowed).then_some(rule)
            })
            .collect())
    }

    async fn selected_rule(&self, one: &ToCreate) -> Reply<Option<CreateRule>> {
        let rule = self
            .opening_rule(&one.project, &one.task, one.rule.is_design())
            .await?;
        Ok(rule.filter(|rule| rule.number == one.rule.number()))
    }

    /// Before and after acceptance use the same way of opening, including a hidden one.
    pub(super) async fn opening(
        &self,
        one: &ToCreate,
        project: &ProjectView,
    ) -> Reply<Option<AcceptanceKind>> {
        let current = self.how_now(project).await.ok();
        self.opening_with(one, current.as_ref()).await
    }

    async fn opening_with(
        &self,
        one: &ToCreate,
        current: Option<&(String, Option<New>)>,
    ) -> Reply<Option<AcceptanceKind>> {
        if one.needs_owner() || !one.opens_with(current.map(|(how, _)| how.as_str())) {
            return Ok(None);
        }
        let Some(rule) = self.selected_rule(one).await? else {
            return Ok(None);
        };
        let Some((how, Some(new))) = current else {
            return Ok(None);
        };
        let Some(creates) = opens_by(new, &rule) else {
            return Ok(None);
        };
        let wish = self.store.wish(SPACE, &one.line).await?;
        let wish = wish
            .as_ref()
            .filter(|wish| one.wish.as_ref() == Some(&wish.id) && &wish.how == how);
        Ok(Some(if as_draft(&rule.right, wish, Some(creates)) {
            AcceptanceKind::Draft
        } else {
            AcceptanceKind::Open
        }))
    }

    pub(super) async fn openings(
        &self,
        task: &str,
        project: &ProjectView,
        due: Option<&ToCreate>,
    ) -> Reply<(Option<AcceptanceKind>, Vec<super::who_may::Following>)> {
        let current = self.how_now(project).await.ok();
        let by_rule = match due {
            Some(one) => self.opening_with(one, current.as_ref()).await?,
            None => None,
        };
        let Some(to) = project.upstream.as_ref() else {
            return Ok((by_rule, vec![]));
        };
        let place = place_of_kinds(&to.host, &to.repository);
        let new = current.as_ref().and_then(|(_, new)| new.as_ref());
        let name = due
            .filter(|one| !one.needs_owner())
            .map(|one| one.kind.as_str())
            .or_else(|| new.map(|new| new.known.kind.name.as_str()));
        let Some(name) = name else {
            return Ok((by_rule, vec![]));
        };
        let then = self.following_at(task, name, &place, new).await?;
        Ok((by_rule, then))
    }

    pub(super) async fn following_resume(
        &self,
        task: &str,
        project: &ProjectView,
        what: &store::NewSending,
    ) -> Reply<Vec<super::who_may::Following>> {
        if what.onto.is_some() || what.draft {
            return Ok(vec![]);
        }
        let new = self.how_now(project).await.ok().and_then(|(_, new)| new);
        let name = what
            .confirms
            .as_ref()
            .or(what.opens.as_ref())
            .or_else(|| new.as_ref().map(|new| &new.known.kind.name));
        let Some(name) = name else { return Ok(vec![]) };
        let place = place_of_kinds(&what.host, &what.repository);
        self.following_at(task, name, &place, new.as_ref()).await
    }

    async fn following_at(
        &self,
        task: &str,
        name: &str,
        place: &str,
        new: Option<&New>,
    ) -> Reply<Vec<super::who_may::Following>> {
        let current = new
            .filter(|new| new.known.kind.name == name)
            .map(|new| (new, new.known.of_kind_in(Place::At(place))));
        let mut then = Vec::new();
        for row in self
            .store
            .unchecked_after_opening(
                SPACE,
                task,
                name,
                place,
                current.as_ref().map(|(_, kind)| kind),
            )
            .await?
        {
            let title = match row.action.as_str() {
                "merge" => "merge it".to_owned(),
                other => format!("run {}", super::rollouts::quoted(other)),
            };
            then.push(super::who_may::Following {
                title,
                rule: None,
                fact: AcceptanceAction {
                    action: row.action,
                    shown: crate::hash(&serde_json::json!([name, place, row.identity]).to_string()),
                    conditions: vec![],
                },
            });
        }
        if let Some((new, kind)) = current {
            let rules = self
                .after_opening(task, new, &kind, &[Who::ByItself])
                .await?;
            let fields = new.known.fields_in(Place::At(place));
            for action in rules {
                let title = new
                    .known
                    .action_in(Place::At(place), &action.action)
                    .map(|a| a.title)
                    .unwrap_or_else(|| action.action.clone());
                then.push(super::who_may::follows_rule(&action, &title, &fields));
            }
        }
        then.sort_by(|a, b| a.fact.action.cmp(&b.fact.action));
        Ok(then)
    }

    async fn is_covered(&self, change: &str) -> Reply<bool> {
        let due = self.store.to_create(SPACE).await?;
        Ok(due.iter().any(|one| covers(one, change)))
    }

    /// Those that wait for a decision of the owner. One that a right covers does not, and one that is out
    /// of date only says so on the page of its task.
    pub(super) async fn wishes_for_owner(&self) -> Reply<Vec<WishView>> {
        let mut all = self.store.wishes_that_ask(SPACE).await?;
        if all.is_empty() {
            return Ok(Vec::new());
        }
        let due = self.store.to_create(SPACE).await?;
        all.retain(|(_, wish)| !due.iter().any(|one| covers(one, &wish.line)));
        fault::point("wishes read");
        let active = self.store.projects(SPACE).await?;
        let mut fresh = Vec::new();
        let mut projects = BTreeMap::new();
        for (project, wish) in all {
            if !projects.contains_key(&project) {
                // It can have been archived or deleted since the wishes were read.
                let Some(view) = active.iter().find(|one| one.id == project) else {
                    continue;
                };
                let how = self.how_now(view).await.ok().map(|(how, _)| how);
                projects.insert(project.clone(), how);
            }
            if projects[&project].as_ref() == Some(&wish.how) {
                fresh.push(wish);
            }
        }
        Ok(fresh)
    }

    pub(super) async fn decline_a_wish(
        &self,
        owner: &str,
        task: &str,
        no: DeclineWish,
    ) -> Reply<()> {
        let tap = tap(owner, &no.request_id);
        did(self.store.decline_wish(tap, task, &no.wish).await?)?;
        self.changed();
        Ok(())
    }

    /// It decides nothing, so only one that nobody can send any more can go this way.
    pub(super) async fn put_a_wish_away(
        &self,
        owner: &str,
        task: &str,
        away: PutWishAway,
    ) -> Reply<()> {
        let tap = tap(owner, &away.request_id);
        let project = self.task_view(task).await?.summary.project;
        let now = self.how_now(&self.project_view(&project).await?).await;
        let how = now.ok().map(|(how, _)| how);
        let put = self
            .store
            .put_wish_away(tap, task, &away.wish, how.as_deref());
        did(put.await?)?;
        self.changed();
        Ok(())
    }

    pub(super) async fn let_the_rule_count(
        &self,
        owner: &str,
        task: &str,
        again: LetRuleCount,
    ) -> Reply<()> {
        let tap = tap(owner, &again.request_id);
        let what = (&*again.no, again.rule);
        did(self.store.let_rule_count(tap, task, what).await?)?;
        self.changed();
        Ok(())
    }

    /// The no of the owner that holds for this change, with the right that it holds against.
    pub(super) async fn no_on_page(&self, change: &str, project: &str) -> Reply<Option<SaidNo>> {
        let Some(no) = self.store.no_to_wish(SPACE, change).await? else {
            return Ok(None);
        };
        let rule = self.store.create_rule(SPACE, project).await?;
        Ok(Some(SaidNo {
            id: no.id,
            by: no.by,
            at: show::moment(no.at),
            rule: rule.as_ref().map(|rule| rule.number),
            says: rule.map(|rule| rule.says),
        }))
    }

    /// Whose account opens one there. `None` if the place does not say it.
    async fn account_at(
        &self,
        to: &store::UpstreamView,
        held: Option<&Held>,
    ) -> Reply<Option<Account>> {
        let (sign_in, place) = (self.sign_in_at(to, held)?, self.place_of(to)?);
        runner(move || sign_in.account(&place)).await
    }

    /// The one that counts now, or the one that is held for a sending.
    fn sign_in_at(&self, to: &store::UpstreamView, held: Option<&Held>) -> Reply<SignIn> {
        let own = || self.sign_in_for(&to.host);
        let sign_in = held.map(|held| held.sign_in.clone()).or_else(own);
        sign_in.ok_or_else(|| blocked("GitHub's program gh is not installed."))
    }

    /// The one token for all that a right sends. The push and the opening have it, and it is asked who
    /// it is before each of them. It is only in memory and in the environment of those programs.
    pub(super) async fn hold(&self, project: &str, one: &SendingView) -> Reply<Held> {
        let to = went_to(&one.what);
        let (sign_in, place) = (self.sign_in_at(&to, None)?, self.place_of(&to)?);
        let held = runner(move || sign_in.hold(&place)).await?;
        self.tokens.know(Token::new(&held.token));
        drop(self.still_allowed(project, one, Some(&held)).await?);
        fault::point("create held");
        Ok(held)
    }

    /// Nothing goes on with another token if this one stopped working, so the owner decides.
    pub(super) async fn ends_without(&self, held: &Held, one: &SendingView) -> Reply<()> {
        let (sign_in, place) = (held.sign_in.clone(), self.place_of(&went_to(&one.what))?);
        if runner(move || Ok(sign_in.still_works(&place))).await? {
            return Ok(());
        }
        let ended = self.store.rule_ended(SPACE, (&one.id, one.tries), "");
        Ok(ended.await?)
    }

    /// How one is opened in this project now. It asks GitHub who can read it there, and who is signed in.
    async fn opens_now(
        &self,
        project: &ProjectView,
        held: Option<&Held>,
        at: RulesFor<'_>,
    ) -> Reply<(Opens, tokio::sync::OwnedMutexGuard<()>)> {
        let to = named(project)?;
        let of_kind = |new: New| new.creates.map(|creates| (new.known, creates));
        let new = becomes(&self.all_kinds().await?, to)?.and_then(of_kind);
        let Some((known, _)) = new else {
            return Err(blocked(match to.opens.as_deref() {
                Some(GH) => {
                    "GitHub's program gh opens pull requests here, as you chose it. Only an artifact type \
                     can do it without your tap, because you agreed to what its program does."
                }
                _ => {
                    "No artifact type opens pull requests here. Only one that you agreed to can do \
                     it without your tap."
                }
            }));
        };
        if known.kind.token.as_ref().is_some_and(|one| !is_of_gh(one)) {
            return Err(blocked(format!(
                "{} has its token from another program than gh, so nobody can tell which account would \
                 open one. It needs your tap.",
                known.kind.title
            )));
        }
        let (sign_in, place) = (self.sign_in_at(to, held)?, self.place_of(to)?);
        let said = runner(move || sign_in.look_at(&place)).await?;
        let Some(account) = self.account_at(to, held).await? else {
            return Err(blocked(format!(
                "{} does not say which account your sign-in in gh is, so nobody but you can open one \
                 with it.",
                to.host
            )));
        };
        let there = place_of_kinds(&to.host, &to.repository);
        let author = author_of(project).await?;
        // The remote reads can take a while. Only the final local read and the write share a turn.
        let turn = self.owner_turn.clone().lock_owned().await;
        let new = becomes(&self.all_kinds().await?, to)?.and_then(of_kind);
        let Some((now, creates)) =
            new.filter(|(now, _)| now.digest == known.digest && now.kind.name == known.kind.name)
        else {
            return Err(outdated("How a pull request is opened there has changed."));
        };
        let by_itself = self.acts_then(&now, vec![Place::At(&there)], at).await?;
        Ok((
            Opens {
                kind: known.kind.name.clone(),
                digest: now.shown(&creates),
                bound: Bound {
                    host: to.host.clone(),
                    repository: to.repository.clone(),
                    base: to.branch.clone(),
                    public: said.public,
                    internal: said.internal,
                    author,
                    account: account.id,
                    signed_in: account.name,
                    by_itself: actions(&by_itself),
                },
                creates,
            },
            turn,
        ))
    }

    pub(super) async fn show_may_create(&self, project: &str) -> Reply<MayCreate> {
        let view = self.project_view(project).await?;
        let rule = self.store.create_rule(SPACE, project).await?;
        let opens = self
            .opens_now(&view, None, RulesFor::Project(project))
            .await
            .map(|(opens, _)| opens);
        let paused = view.pause.now.is_some();
        let kept = self.kept_in(project).await?;
        // The push comes first.
        let kept = [Action::Push, Action::Open].map(|one| kept.get(&one).cloned());
        let kept = kept.into_iter().flatten().next();
        let now = rule.as_ref().map(|rule| {
            let rests = match &opens {
                Err(refusal) => Some(refusal.message.clone()),
                Ok(opens) => (opens.differs_from(rule))
                    .or_else(|| rule.right.speaks_against(nothing_against(&opens.bound))),
            };
            MayCreateNow {
                shown: mark(
                    &rule.kind,
                    &rule.digest,
                    &rule.right.clone().without_what_waits().bound,
                ),
                number: rule.number,
                who: who(rule.right.who),
                draft: rule.right.draft,
                words: rule.right.words,
                says: rule.says.clone(),
                by: rule.by.clone(),
                at: show::moment(rule.at),
                rests: rests.or_else(|| paused.then(|| "This project is paused.".into())),
                kept: kept.clone(),
            }
        });
        let shown = |opens: &Opens, right: &Right| mark(&opens.kind, &opens.digest, &right.bound);
        let (choices, begins, why): (Vec<_>, _, _) = match &opens {
            Ok(opens) => {
                let all = choices(&opens.bound, &opens.creates).into_iter();
                (
                    all.map(|one| (shown(opens, &one), one)).collect(),
                    begins_there(&opens.creates),
                    None,
                )
            }
            Err(refusal) => (vec![], Begins::default(), Some(refusal.message.clone())),
        };
        let has_lead = view.lead.is_some();
        let choices = choices
            .into_iter()
            .filter(|(_, one)| has_lead || one.who != Who::Lead);
        Ok(MayCreate {
            number: rule.map_or(0, |rule| rule.number),
            choices: choices
                .map(|(shown, one)| CreateChoice {
                    says: one.says(&begins),
                    shown,
                    who: who(one.who),
                    draft: one.draft,
                    words: one.words,
                })
                .collect(),
            now,
            why,
        })
    }

    /// The owner gives the right or takes it back. What they say yes to is made here again, so that it is
    /// about the place, its readers and the author of now.
    pub(super) async fn keep_may_create(
        &self,
        owner: &str,
        project: &str,
        set: SetMayCreate,
    ) -> Reply<MayCreate> {
        let tap = tap(owner, &set.request_id);
        let chosen = set.who.filter(|who| *who != WhoMay::Owner);
        let Some(chosen) = chosen else {
            // This always works, also if nobody can ask GitHub.
            let ended = self
                .store
                .set_create_rule(tap, project, None, set.number, now());
            did(ended.await?)?;
            self.changed();
            return self.show_may_create(project).await;
        };
        let (Some(draft), Some(words), Some(says)) = (set.draft, set.words, set.says) else {
            let why = "`draft`, `words` and `says` belong to this choice.";
            return Err(Refusal::new(Problem::Invalid, why));
        };
        let mut right = Right {
            who: of_core(chosen),
            draft,
            words,
            bound: Bound::default(),
        };
        let (mut kind, mut digest, mut turn) = Default::default();
        fault::point("create right ready");
        if !self.store.was_made(tap).await? {
            let view = self.project_view(project).await?;
            let (opens, guard) = self
                .opens_now(&view, None, RulesFor::Project(project))
                .await?;
            turn = Some(guard);
            let begins = begins_there(&opens.creates);
            let same = |one: &Right| {
                let shown = mark(&opens.kind, &opens.digest, &one.bound);
                set.shown.as_ref() == Some(&shown)
                    && (one.who, one.draft, one.words) == (right.who, draft, words)
                    && one.says(&begins) == says
            };
            let all = choices(&opens.bound, &opens.creates);
            right = (all.into_iter().find(same))
                .ok_or_else(|| outdated("What this allows has changed since."))?;
            (kind, digest) = (opens.kind, opens.digest);
        }
        let new = Some((&right, &*says, &*kind, &*digest));
        let set = self
            .store
            .set_create_rule(tap, project, new, set.number, now());
        did(set.await?)?;
        drop(turn);
        self.changed();
        self.create_soon();
        self.show_may_create(project).await
    }

    /// Whether the newest design names a change that nobody works on yet.
    async fn adds_a_change(&self, view: &TaskView) -> Reply<bool> {
        let Some(Ok(now)) = self.changes_for_approval(view).await? else {
            return Ok(false);
        };
        Ok(now.lines.contains(&None) || !now.back.is_empty())
    }

    /// What the owner can allow with the approval of a design: a draft of its work, by itself. Without a
    /// `task` it is for each one of a list.
    async fn drafts_there(
        &self,
        project: &ProjectView,
        task: Option<&TaskView>,
    ) -> Reply<(Drafts, tokio::sync::OwnedMutexGuard<()>)> {
        if let Some(view) = task {
            let is_open = |one: &SendingView| {
                let stood = store::Stood::Open;
                one.of_design
                    && matches!(one.state, SendingState::Opened { stood: is, .. } if is == stood)
            };
            let is_sent =
                |change: &store::LineView| change.sending.as_ref().is_some_and(|one| !is_open(one));
            // A no holds for its own change whatever they allow now, and the right is for the others.
            let (mut none_left, mut said_no) = (view.named().count() > 0, false);
            for change in view.named() {
                let no = self.store.no_to_wish(SPACE, &change.id).await?.is_some();
                none_left &= no || is_sent(change);
                said_no |= no;
            }
            if none_left && !self.adds_a_change(view).await? {
                return Err(blocked(if said_no {
                    "You said no to a pull request of this task, so each one of it waits for you."
                } else {
                    "Something was sent for this task already, so what comes after it waits for you."
                }));
            }
        }
        let at = RulesFor::Project(&project.id);
        let (mut opens, turn) = self.opens_now(project, None, at).await?;
        if let Some((Value::YesNo(false), true)) = begins(Some(&opens.creates), "draft") {
            return Err(blocked(
                "You chose that a pull request there is never a draft, so each one waits for you.",
            ));
        }
        // Nothing acts at a draft, and the yes after it names what does then.
        opens.bound.by_itself.clear();
        let begins = begins_there(&opens.creates);
        let shown = opens.shown();
        let right = Right {
            who: Who::ByItself,
            draft: true,
            words: false,
            bound: opens.bound,
        };
        let drafts = Drafts {
            says: right.says_drafts(&begins, task.is_none()),
            bound: right.bound,
            kind: opens.kind,
            digest: opens.digest,
            shown,
        };
        Ok((drafts, turn))
    }

    /// For the page that approves a design, or a list of them. It says nothing if no pull request ever
    /// comes of it.
    pub(super) async fn show_may_draft(
        &self,
        project: &str,
        task: Option<&TaskView>,
    ) -> Reply<MayDraft> {
        let project = self.project_view(project).await?;
        let only_reads = |view: &TaskView| {
            view.review.is_some() || view.phases.iter().all(|phase| phase.read_only)
        };
        if project.upstream.is_none() || task.is_some_and(only_reads) {
            return Ok(MayDraft::default());
        }
        let kept = match task {
            Some(view) => self
                .store
                .kept_at_task(SPACE, &view.summary.id)
                .await?
                .iter()
                .find(|one| matches!(one.action, Action::Push | Action::Open))
                .map(super::needs_person::kept),
            None => {
                let all = self.kept_in(&project.id).await?;
                all.get(&Action::Push)
                    .or_else(|| all.get(&Action::Open))
                    .cloned()
            }
        };
        if let Some(one) = kept {
            return Ok(MayDraft {
                kept: Some(one),
                ..MayDraft::default()
            });
        }
        let rule = self.store.create_rule(SPACE, &project.id).await?;
        let others = rule.filter(|rule| rule.right.who == Who::ByItself);
        Ok(match self.drafts_there(&project, task).await {
            Ok((drafts, _)) => MayDraft {
                says: Some(drafts.says),
                shown: Some(drafts.shown),
                why: None,
                after_yes: others.map(|_| true),
                kept: None,
            },
            Err(refusal) => MayDraft {
                why: Some(refusal.message),
                ..MayDraft::default()
            },
        })
    }

    /// What the owner said yes to with an approval, made here again, and the turn in which nothing of it can
    /// change. A tap that was made before only needs the same words.
    pub(super) async fn drafts_of(
        &self,
        made_before: bool,
        (project, task): (&str, Option<&TaskView>),
        yes: Option<&YesToDrafts>,
    ) -> Reply<(Option<Drafts>, tokio::sync::OwnedMutexGuard<()>)> {
        let own_turn = || self.owner_turn.clone().lock_owned();
        let Some(yes) = yes else {
            return Ok((None, own_turn().await));
        };
        if made_before {
            let same = Drafts {
                says: yes.says.clone(),
                ..Drafts::default()
            };
            return Ok((Some(same), own_turn().await));
        }
        let project = self.project_view(project).await?;
        let other = "What Orchard would open by itself has changed since. Look at it again.";
        if project.upstream.is_none() {
            return Err(outdated(other));
        }
        let (drafts, turn) = self.drafts_there(&project, task).await?;
        if (&drafts.says, &drafts.shown) != (&yes.says, &yes.shown) {
            return Err(outdated(other));
        }
        Ok((Some(drafts), turn))
    }

    /// Opens what a right of the owner covers. This keeps nobody waiting.
    pub(super) fn create_soon(&self) {
        self.spawn(|orchard| async move { orchard.create_by_rules().await });
    }

    pub(super) async fn create_by_rules(&self) {
        let mut tries = self.creating.lock().await;
        match self.store.ask_what_is_left(SPACE).await {
            Ok(true) => self.changed(),
            Ok(false) => {}
            Err(error) => eprintln!("Nobody asked again about a pull request: {error}"),
        }
        let due = match self.store.to_create(SPACE).await {
            Ok(due) => due,
            Err(error) => {
                eprintln!("Nobody looked for pull requests to open: {error}");
                return;
            }
        };
        tries.retain(|result, _| due.iter().any(|one| one.result == *result));
        for one in due {
            if self.is_closing() {
                return;
            }
            // The owner sends this one with the tap that accepted it.
            if owner_sends(&lock(&self.accepting), &one) {
                continue;
            }
            fault::point("create chosen");
            let Err(refusal) = self.create_one(&one).await else {
                tries.remove(&one.result);
                continue;
            };
            let count = tries.entry(one.result.clone()).or_default();
            *count += 1;
            if (*count >= TRIES || fault::waited())
                && let Err(no) = self.ask_owner(&one, &refusal.message).await
            {
                eprintln!("Nobody asked about a pull request: {}", no.message);
            }
        }
        if let Err(refusal) = self.go_on_by_rules().await {
            eprintln!("A pull request did not go on: {}", refusal.message);
        }
    }

    /// What a right would open for these tasks that came back is with the owner after this, if anybody can ask about it now,
    /// and nothing leaves.
    /// What nobody can ask now asks after the tap.
    pub(super) async fn only_ask_to_open(&self, tasks: &[&str]) -> Reply<()> {
        for one in self.store.to_create(SPACE).await? {
            let is_of_these = one.came_back.is_some() && tasks.contains(&&*one.task);
            // The owner sends this one with the tap that accepted it.
            if is_of_these
                && !owner_sends(&lock(&self.accepting), &one)
                && let Err(refusal) = self.create_one(&one).await
            {
                eprintln!("A right could not ask: {}", refusal.message);
            }
        }
        Ok(())
    }

    /// It waits for the owner from now on, with the reason.
    async fn ask_owner(&self, one: &ToCreate, why: &str) -> Reply<()> {
        let project = self.project_view(&one.project).await?;
        let Ok((how, _)) = self.how_now(&project).await else {
            return Ok(());
        };
        let wish = self.store.wish(SPACE, &one.line).await?;
        let wish = wish.filter(|wish| wish.state == WishState::Asks && wish.how == how);
        let id = wish.as_ref().map(|wish| &*wish.id);
        let asked = self
            .store
            .wait_for_owner(SPACE, one, id, (&how, why), now());
        if asked.await? {
            self.changed();
        }
        Ok(())
    }

    async fn change_to_send(&self, one: &ToCreate) -> Reply<Option<OneChange>> {
        let view = self.task_view(&one.task).await?;
        let Some(view) = view.change(Some(&one.line)) else {
            return Ok(None);
        };
        if one.rule.is_design() {
            if one.needs.is_some()
                || matches!(view.summary.plan.stage, Stage::Dropped | Stage::Done)
            {
                return Ok(None);
            }
        } else if !show::may_go_on(&view.summary, &one.line) {
            return Ok(None);
        }
        Ok(Some(view))
    }

    pub(super) async fn opening_after_pause(
        &self,
        one: &ToCreate,
        project: &ProjectView,
    ) -> Reply<Option<String>> {
        if one.needs_owner() {
            return Ok(None);
        }
        // A withdrawn change or one that needs a person cannot be sent.
        let Some(view) = self.change_to_send(one).await? else {
            return Ok(None);
        };
        let when = match waits_for_below(&view) {
            // The source can reopen it before create_one sees it.
            Err(_) | Ok(true) => " once the change below is ready",
            Ok(false) => "",
        };
        let branch = show::change_branch(&view.summary, &one.line);
        let (how, then) = self.openings(&one.task, project, Some(one)).await?;
        let Some(how) = how else {
            let says = super::who_may::unchecked_opening(&then);
            return Ok(Some(match &project.upstream {
                Some(to) => format!("{branch} in {}{when}. {says}", to.repository),
                None => says,
            }));
        };
        let (what, follows) = match view.line.sending.as_ref().map(|one| &one.state) {
            Some(SendingState::Opened { number, .. }) => {
                (format!("update pull request #{number}"), false)
            }
            Some(SendingState::Sending | SendingState::Half { .. }) | None => {
                if matches!(how, AcceptanceKind::Draft) || one.rule.is_design() {
                    ("open a draft pull request".into(), false)
                } else {
                    ("open a pull request".into(), true)
                }
            }
        };
        let repository = &named(project)?.repository;
        let mut says = format!("Orchard can {what} from {branch} in {repository}{when}.");
        if follows && !then.is_empty() {
            says.push_str(&format!(
                " Orchard may then {}.",
                super::who_may::following_words(&then)
            ));
        }
        Ok(Some(says))
    }

    /// Everything that the owner's own form compares, compared by the right that they gave.
    async fn create_one(&self, one: &ToCreate) -> Reply<()> {
        let of_design = one.rule.is_design();
        let Some(rule) = self.selected_rule(one).await? else {
            return Ok(());
        };
        let Some(view) = self.change_to_send(one).await? else {
            return Ok(());
        };
        match waits_for_below(&view) {
            Ok(true) => return Ok(()),
            Err(why) => return self.ask_owner(one, &why).await,
            Ok(false) => {}
        }
        if of_design {
            return self.draft_one(one, &rule, &view).await;
        }
        let project = self.project_view(&one.project).await?;
        // They hid it, or have to agree to the artifact type again. Both say so elsewhere.
        let Ok((how, _)) = self.how_now(&project).await else {
            return Ok(());
        };
        let wish = self.store.wish(SPACE, &one.line).await?;
        let wish = wish.filter(|wish| wish.state == WishState::Asks && wish.how == how);
        if !one.opens_with(Some(&how))
            || (wish.is_none() && ToCreate::needs_wish(rule.right.who, one.is_new))
        {
            return Ok(());
        }
        if let Some(needs) = &one.needs {
            return self.ask_owner(one, &needs.says()).await;
        }
        let of = Of::Accepted(Some(&one.line));
        let ready = self.ready_to_send(&one.task, of).await?;
        let becomes = ready.shown.sends.becomes.as_ref();
        let becomes = becomes.map(|one| (&one.kind_id, one.shown.as_ref()));
        if becomes != Some((&rule.kind, Some(&rule.digest))) {
            let why = "How a pull request is opened there has changed since you allowed this.";
            return self.ask_owner(one, why).await;
        }
        let what = to_send(&rule.right, wish.as_ref(), &ready);
        let problem = title_problem(&what.title);
        let problem = problem.or_else(|| title_problem(what.request_title.as_ref()?));
        let bound = bound_of(
            &ready.shown.sends,
            self.account_at(named(&project)?, None).await?,
        );
        let against = speaks_against(&rule.right, (&view, &ready), problem.as_deref(), &bound);
        if let Some(why) = against {
            return self.ask_owner(one, &why).await;
        }
        // Last, so that only what would really be opened now is asked for this reason.
        if let Some(because) = one.came_back {
            return self.ask_owner(one, because.says()).await;
        }
        let with = (wish.as_ref().map(|wish| &*wish.id), &*how);
        self.send_it(one, what, (ready.files, ready.chose), with)
            .await
    }

    /// A draft of the work that was just handed in, or the next commit for it. The owner said yes to where
    /// it goes and who can read it, and to nothing about the work itself.
    async fn draft_one(&self, one: &ToCreate, rule: &CreateRule, view: &OneChange) -> Reply<()> {
        let project = self.project_view(&one.project).await?;
        let Ok((how, _)) = self.how_now(&project).await else {
            return Ok(());
        };
        let ready = self
            .ready_to_send(&one.task, Of::Draft(&one.result))
            .await?;
        let at = RulesFor::Task(&one.task, None);
        let (mut opens, turn) = self.opens_now(&project, None, at).await?;
        drop(turn);
        // Nothing of that happens at a draft.
        opens.bound.by_itself.clear();
        let new = store::NewSending {
            // They read nothing about what acts there. Their yes after the draft names that.
            confirms: None,
            ..to_send(&rule.right, None, &ready)
        };
        let problem = title_problem(&new.title);
        let branch = &ready.shown.sends.branch;
        let work = Work {
            programs: &ready.programs,
            programs_unsure: ready.shown.programs_unsure == Some(true),
            other_branch: new.onto.is_none()
                && *branch != show::change_branch(&view.summary, &one.line),
            title_problem: problem.as_deref(),
            ..nothing_against(&opens.bound)
        };
        let against = (opens.differs_from(rule)).or_else(|| rule.right.speaks_against(work));
        if let Some(why) = against {
            return self.ask_owner(one, &why).await;
        }
        let with = (None, &*how);
        self.send_it(one, new, (ready.files, ready.chose), with)
            .await
    }

    async fn send_it(
        &self,
        one: &ToCreate,
        mut new: store::NewSending,
        (files, chose): (orchard_runner::Commit, Option<String>),
        with: (Option<&str>, &str),
    ) -> Reply<()> {
        new.files = files.as_str().into();
        new.chose = chose;
        new.commit = self.commit_of(&one.project, &new).await?.as_str().into();
        fault::point("create ready");
        let sent = self.store.send_by_rule(SPACE, one, &new, with, now());
        // Without one, something is different since. The next look sees it.
        if let Some(sent) = sent.await? {
            fault::point("create recorded");
            self.go_on_sending(one.project.clone(), sent);
        }
        Ok(())
    }

    /// Tries once more with each that a right sent and that did not get to the end. Whatever speaks
    /// against that is for the owner.
    async fn go_on_by_rules(&self) -> Reply<()> {
        for (task, one) in self.store.half_sendings(SPACE).await? {
            let goes_on = one.allowed.as_ref().is_some_and(|by| by.goes_on);
            if !goes_on || !self.can_arrive_for(&one).is_zero() {
                continue;
            }
            let view = self.task_view(&task).await?;
            let shown = (&*one.id, one.tries);
            let may = match self.still_allowed(&view.summary.project, &one, None).await {
                Ok(_) => self.may_finish(&view, &one.id).await,
                Err(no) => Err(no),
            };
            if let Err(refusal) = may {
                let ended = self.store.rule_ended(SPACE, shown, &refusal.message);
                ended.await?;
            } else if let Some(sent) = self.store.send_on_by_rule(SPACE, &task, shown).await? {
                self.go_on_sending(view.summary.project, sent);
            }
            self.changed();
        }
        Ok(())
    }

    /// Right before the commit leaves. Since the token was taken, the looks at the place can have taken
    /// minutes, and what the owner decided in that time counts.
    pub(super) async fn may_push(
        &self,
        project: &str,
        one: &SendingView,
        held: Option<&Held>,
    ) -> Reply<()> {
        fault::point("create pushes");
        self.opener(project, &one.what).await?;
        let turn = self.turn_of_right(project, one, held).await?;
        let may = self.store.may_push(SPACE, (&one.id, one.tries)).await?;
        drop(turn);
        may.map_err(|why| blocked(stopped(why)))
    }

    /// The same right before Orchard asks for the pull request, because the push can have taken minutes too.
    /// Gives what the owner set for the artifact type that opens it.
    pub(super) async fn may_ask_for(
        &self,
        project: &str,
        one: &SendingView,
        held: Option<&Held>,
    ) -> Reply<Values> {
        fault::point("create opens");
        let opener = self.opener(project, &one.what).await?;
        let turn = self.turn_of_right(project, one, held).await?;
        // This comes last, because from here on it is too late for a no.
        let may = self.store.may_ask(SPACE, (&one.id, one.tries)).await?;
        drop(turn);
        may.map_err(|why| blocked(stopped(why)))?;
        fault::point("create may open");
        Ok(opener.map(|(_, settings)| settings).unwrap_or_default())
    }

    /// Of what a right sends. The owner's own tap goes on without one.
    async fn turn_of_right(
        &self,
        project: &str,
        one: &SendingView,
        held: Option<&Held>,
    ) -> Reply<Option<tokio::sync::OwnedMutexGuard<()>>> {
        Ok(match held {
            Some(_) => Some(self.still_allowed(project, one, held).await?),
            None => None,
        })
    }

    /// The right is still about the same place, readers, author, account and what then happens by itself.
    async fn still_allowed(
        &self,
        project: &str,
        one: &SendingView,
        held: Option<&Held>,
    ) -> Reply<tokio::sync::OwnedMutexGuard<()>> {
        let project = self.project_view(project).await?;
        let task = &*one.task;
        let rule = self.opening_rule(&project.id, task, one.of_design).await?;
        let Some(rule) = rule else {
            return Err(blocked("You took back the right that sent it."));
        };
        let (mut opens, turn) = self
            .opens_now(&project, held, RulesFor::Task(task, None))
            .await?;
        if one.of_design {
            opens.bound.by_itself.clear();
        }
        let against = opens
            .differs_from(&rule)
            .or_else(|| rule.right.speaks_against(nothing_against(&opens.bound)));
        against.map_or(Ok(turn), |why| Err(blocked(why)))
    }
}

fn owner_sends(accepting: &Accepting, one: &ToCreate) -> bool {
    accepting.contains(&one.line)
}

/// Whether it leaves without a word of the owner.
pub(super) fn covers(due: &ToCreate, line: &str) -> bool {
    due.line == line && due.came_back.is_none() && due.needs.is_none()
}

/// Of the work itself, for a question that is only about the place.
fn nothing_against(now: &Bound) -> Work<'_> {
    Work {
        lead_accepted: false,
        checks_accepted: false,
        any_check: true,
        all_passed: true,
        programs: &[],
        programs_unsure: false,
        other_branch: false,
        title_problem: None,
        now,
    }
}

fn opens_by<'a>(new: &'a New, rule: &CreateRule) -> Option<&'a Effective> {
    let creates = new.creates.as_ref()?;
    (new.known.kind.name == rule.kind && new.known.shown(creates) == rule.digest).then_some(creates)
}

fn as_draft(right: &Right, wish: Option<&WishView>, creates: Option<&Effective>) -> bool {
    // The sentence names the wish for a draft only together with their words.
    let wish = wish.filter(|_| right.words);
    let wants = wish.and_then(|wish| wish.input.get("draft")) == Some(&Value::YesNo(true));
    match begins(creates, "draft") {
        Some((Value::YesNo(fixed), true)) => *fixed,
        starts => {
            let starts = matches!(starts, Some((Value::YesNo(true), _)));
            right.draft || wants || starts
        }
    }
}

/// What leaves by a right. The commit never has a word of an agent, and the rest only if the owner said
/// yes to words that they did not read.
fn to_send(right: &Right, wish: Option<&WishView>, ready: &Ready) -> store::NewSending {
    let sends = &ready.shown.sends;
    let creates = ready.creates.as_ref();
    let theirs = |name| {
        let input = &wish.filter(|_| right.words)?.input;
        text(input, name)
    };
    let own = |name| match begins(creates, name) {
        Some((Value::Text(own), _)) => Some(own.clone()),
        _ => None,
    };
    let title = theirs("title").filter(|title| **title != ready.title);
    let words = theirs("text").map(|text| format!("{text}\n\n{}", signed(&sends.credit)));
    let words = words.or_else(|| own("text"));
    let draft = as_draft(right, wish, creates);
    let mut new = new_sending(
        sends,
        (ready.title.clone(), title.cloned()),
        words.unwrap_or_else(|| ready.plain.clone()),
        draft,
    );
    new.stands_on.clone_from(&ready.stands_on);
    new
}

fn speaks_against(
    right: &Right,
    (view, ready): (&OneChange, &Ready),
    title_problem: Option<&str>,
    now: &Bound,
) -> Option<String> {
    let phases = view.summary.phases.iter().zip(&view.phases);
    let shown = &ready.shown;
    let checks = phases
        .clone()
        .find(|(phase, _)| {
            phase
                .result
                .as_ref()
                .is_some_and(|r| r.id == shown.sends.result_id)
        })
        .map_or(&[][..], |(_, full)| &full.checks);
    let results: Vec<_> = phases
        .filter_map(|(phase, full)| Some((phase.result.as_ref()?.decision.as_ref()?, full)))
        .collect();
    right.speaks_against(Work {
        lead_accepted: results.iter().any(|(said, _)| said.lead_said.is_some()),
        checks_accepted: results.iter().any(|(said, _)| said.by_checks),
        any_check: !checks.is_empty(),
        all_passed: shown.sends.not_passed.is_empty()
            && !results.iter().any(|(said, _)| said.despite_checks),
        programs: &ready.programs,
        programs_unsure: shown.programs_unsure == Some(true),
        other_branch: shown.sends.branch != show::change_branch(&view.summary, &view.line.id),
        title_problem,
        now,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_owner_sends_only_the_change_being_accepted() {
        let mut accepting = Accepting::default();
        accepting.begin("first");
        let mut due = ToCreate {
            kind: "pull".into(),
            project: "project".into(),
            task: "task".into(),
            line: "first".into(),
            required_how: None,
            result: "result".into(),
            rule: store::Gives::Project(1),
            wish: None,
            is_new: true,
            came_back: None,
            needs: None,
        };
        assert!(owner_sends(&accepting, &due));
        accepting.begin("first");
        accepting.end("first");
        assert!(owner_sends(&accepting, &due));
        due.line = "second".into();
        assert!(!owner_sends(&accepting, &due));
        accepting.end("first");
        due.line = "first".into();
        assert!(!owner_sends(&accepting, &due));
    }

    fn given(name: &str, value: &str) -> InputAsText {
        InputAsText {
            name: name.into(),
            value: value.into(),
        }
    }

    #[test]
    fn no_word_of_an_agent_does_anything_at_github() {
        let words = "Ring [skip ci]\nfixes #12 and calls @kim\u{202e}";
        let input = read(&[given("title", words), given("text", words)], None).unwrap();
        for name in ["title", "text"] {
            let one = text(&input, name).unwrap();
            assert!(!one.contains("[skip ci]") && !one.contains("@kim"), "{one}");
            assert!(
                !one.contains("fixes #12") && !one.contains('\u{202e}'),
                "{one}"
            );
        }
        assert_eq!(title_problem(text(&input, "title").unwrap()), None);
    }

    #[test]
    fn what_cannot_be_sent_is_refused_before_it_is_kept() {
        let long = "x".repeat(LONGEST_TITLE + 1);
        for (all, why) in [
            (vec![given("title", &long)], "at most"),
            (vec![given("title", " ")], "is empty"),
            (vec![given("draft", "maybe")], "`true` or `false`"),
            (vec![given("base", "main")], "no input `base`"),
            (vec![given("text", "a"), given("text", "b")], "twice"),
        ] {
            let refusal = read(&all, None).unwrap_err();
            assert!(refusal.message.contains(why), "{why}: {}", refusal.message);
        }
    }
}
