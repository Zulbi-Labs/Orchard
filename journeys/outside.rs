//! An artifact type that exists only in these journeys: a letter that people correct and sign. No
//! program runs. The case itself says what a look saw.

use orchard_core::{
    RunFor,
    artifact::{
        Contained, Contains, DraftOf, Entry, Event, Field, How, Look, Reading, Signed, Type, Value,
        Values, When,
    },
};
use orchard_store::{
    About, CanAct, Kept, LinkIds, NewLink, OfEvent, OfKind, Seen, Store, Tap, Tapped, TaskNews,
};
use sqlx::Result;
use std::sync::atomic::{AtomicU64, Ordering};

static TAPS: AtomicU64 = AtomicU64::new(0);

/// What a remark says, who wrote it, and the draft it is about.
#[derive(Clone, Debug)]
pub struct Remark {
    pub id: String,
    pub by: Option<&'static str>,
    pub text: String,
    pub draft: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct Letter {
    pub draft: i64,
    pub signed: bool,
    /// Nobody may have counted them yet.
    pub mistakes: Option<i64>,
    pub pages: i64,
    /// In somebody's words, so it is held.
    pub to: Option<&'static str>,
    pub remarks: Vec<Remark>,
    pub more: bool,
    /// Whether it has a change of somebody in it, if anybody can say that.
    pub contains: Option<Vec<(&'static str, Contains)>>,
    /// Where it lies, if anybody said so.
    pub place: Option<&'static str>,
    /// When it was last changed, if its source says that.
    pub at: Option<i64>,
}

impl Letter {
    pub fn remark(mut self, id: &str, by: &'static str, text: &str) -> Self {
        self.remarks.push(Remark {
            id: id.into(),
            by: Some(by),
            text: text.into(),
            draft: None,
        });
        self
    }

    pub fn look(&self) -> Look {
        let entry = |one: &Remark| Entry {
            id: one.id.clone(),
            sort: "remark".into(),
            text: one.text.clone(),
            about: one.draft.map(|draft| format!("draft-{draft}")),
        };
        let signed = |one: &Remark| Signed {
            by_id: one.by.map(Into::into),
            by: one.by.map(Into::into),
            ..Signed::default()
        };
        let mut fields = vec![
            ("signed", Value::YesNo(self.signed)),
            ("pages", Value::Number(self.pages as f64)),
        ];
        fields.extend((self.to).map(|to| ("to", Value::Text(to.into()))));
        fields.extend((self.mistakes).map(|n| ("mistakes", Value::Number(n as f64))));
        Look {
            title: "A letter".into(),
            link: None,
            acts_as: None,
            reading: Reading {
                version: format!("draft-{}", self.draft),
                source_at: self.at,
                fields: (fields.into_iter())
                    .map(|(name, value)| (name.to_owned(), value))
                    .collect(),
                entries: self.remarks.iter().map(entry).collect(),
                more: self.more,
            },
            signed: self.remarks.iter().map(signed).collect(),
            data: "null".into(),
            parts: None,
            contains: self.contains.as_ref().map(|all| {
                let one = |&(version, is): &(&str, Contains)| Contained {
                    is,
                    ..Contained::cannot_tell(version, "Kim looked.")
                };
                all.iter().map(one).collect()
            }),
            place: self.place.map(Into::into),
            measured: None,
            logs: None,
            details: None,
            why_failed: None,
        }
    }
}

pub fn as_the_kind_has_it(action: &str, digest: &str) -> CanAct {
    CanAct {
        accepts_words: false,
        effect: if action == "merge" {
            orchard_core::effective::Effect::Merge
        } else {
            orchard_core::effective::Effect::Change
        },
        digest: digest.into(),
        runs: action.into(),
        fixed: Values::new(),
        who: None,
        later: None,
        may_differ: false,
    }
}

/// `digest` stands for the files of the artifact type.
pub fn letters(digest: &str) -> OfKind {
    let field = |name: &str, of, per_version| Field {
        name: name.into(),
        of,
        per_version,
    };
    let event = |name: &str, when, suggests| OfEvent {
        event: Event {
            name: name.into(),
            when,
        },
        says: format!("It is {name}"),
        suggests,
    };
    OfKind {
        digest: digest.into(),
        fields: vec![
            field("signed", Type::YesNo, false),
            field("pages", Type::Number, false),
            field("to", Type::Text, false),
            field("mistakes", Type::Number, true),
        ],
        events: vec![
            event(
                "signed",
                When::Becomes("signed".into(), Value::YesNo(true)),
                How::Wake,
            ),
            event("wrong", When::RisesTo("mistakes".into(), 1.0), How::Wake),
            event("drafted", When::Changes("version".into()), How::Batch),
            event("longer", When::Changes("pages".into()), How::Observe),
            event("readdressed", When::Changes("to".into()), How::Batch),
            event("remarked", When::Entry("remark".into()), How::Wake),
        ],
        sets: [("address", vec!["to"]), ("sign", vec!["signed"])]
            .map(|(action, sets)| (action.into(), sets.into_iter().map(Into::into).collect()))
            .into(),
        acts: ["send", "print", "address", "sign", "remark"]
            .map(|action| (action.into(), as_the_kind_has_it(action, digest)))
            .into(),
        settings: Values::new(),
        share: None,
        rollout_inputs: None,
        review: false,
        over: 0,
        draft: None,
        checks: None,
        merge: None,
    }
}

/// The same artifact type for places where a letter can be unfinished, which is what Orchard calls a draft.
pub fn unfinished_letters(digest: &str) -> OfKind {
    let mut kind = letters(digest);
    let more = [
        ("unfinished", Type::YesNo),
        ("ever_unfinished", Type::YesNo),
        ("unfinished_again", Type::Number),
    ];
    kind.fields.extend(more.map(|(name, of)| Field {
        name: name.into(),
        of,
        per_version: false,
    }));
    let finish = as_the_kind_has_it("finish", digest);
    kind.acts.insert("finish".into(), finish);
    kind.sets.insert("finish".into(), vec!["unfinished".into()]);
    kind.draft = Some(DraftOf {
        field: "unfinished".into(),
        ever: "ever_unfinished".into(),
        again: "unfinished_again".into(),
        ends: "finish".into(),
    });
    kind
}

/// A tap of the owner that nobody made before.
pub fn tap(space: &str) -> Tap<'_> {
    Tap::new(space, "drew", Box::leak(request().into_boxed_str()))
}

pub fn request() -> String {
    let number = TAPS.fetch_add(1, Ordering::Relaxed);
    format!("outside {} {number}", std::process::id())
}

pub fn letter<'a>(theirs: &'a str, task: &'a str) -> NewLink<'a> {
    NewLink {
        place: None,
        kind: "letter",
        theirs,
        title: "A letter",
        link: None,
        task,
        about: About {
            role: "What this task writes",
            wants: &[],
            phase: None,
        },
    }
}

pub async fn task_of(store: &Store, space: &str, phase: &str) -> Result<String> {
    match store.place(space, phase).await? {
        Some(RunFor::Task { task, .. }) => Ok(task),
        other => panic!("{phase} is of no task: {other:?}"),
    }
}

/// The owner links it to a task.
pub async fn link(store: &Store, space: &str, new: NewLink<'_>) -> Result<LinkIds> {
    match store.link_artifact(tap(space), new, 1).await? {
        Tapped::Done(ids) => Ok(ids),
        other => panic!("not linked: {other:?}"),
    }
}

/// One whole look at it. How much news that made.
pub async fn see(store: &Store, space: &str, id: &str, now: i64, letter: &Letter) -> Result<usize> {
    see_as(store, (space, id), now, &letters("files"), &letter.look()).await
}

pub async fn see_as(
    store: &Store,
    (space, id): (&str, &str),
    now: i64,
    kind: &OfKind,
    said: &Look,
) -> Result<usize> {
    let look = store.begin_look(space, id, now).await?.unwrap();
    if kind.merge.is_some() {
        store
            .observe_merge(
                space,
                id,
                orchard_store::Observation::Reading(look, said, kind.merge.as_ref()),
            )
            .await?;
    }
    match (store.keep_look(space, id, look, kind, Seen::Reading(said), now)).await? {
        Kept::Kept { news, .. } => Ok(news),
        Kept::Older => Ok(0),
        Kept::Late => panic!("nobody else looked"),
    }
}

/// The next free letter for this phase, linked to its task and read once.
pub async fn followed(store: &Store, space: &str, phase: &str, first: &Letter) -> Result<LinkIds> {
    let task = task_of(store, space, phase).await?;
    let ids = link(store, space, letter(&request(), &task)).await?;
    let news = see(store, space, &ids.artifact, 1, first).await?;
    assert_eq!(news, 0, "the first look is no news");
    Ok(ids)
}

/// One more draft of a letter that only this phase has. It is linked the first time.
pub async fn draft(store: &Store, space: &str, phase: &str) -> Result<()> {
    let task = task_of(store, space, phase).await?;
    let theirs = format!("of {phase}");
    let mut new = letter(&theirs, &task);
    new.about.phase = Some(phase);
    let id = link(store, space, new).await?.artifact;
    let reading = store.artifact(space, &id).await?.unwrap().artifact.reading;
    let one = |draft| Letter {
        draft,
        ..Letter::default()
    };
    if reading == 0 {
        see(store, space, &id, 1, &one(1)).await?;
    }
    let news = see(store, space, &id, 1, &one(reading.max(1) + 1)).await?;
    assert_eq!(news, 1);
    Ok(())
}

/// The only thing that is linked to the task of this phase.
pub async fn news(store: &Store, space: &str, phase: &str) -> Result<TaskNews> {
    let task = task_of(store, space, phase).await?;
    let mut all = store.news_of_task(space, &task).await?;
    assert_eq!(all.len(), 1);
    Ok(all.remove(0))
}

/// The owner ticks Change while approving a design that leaves no work to do.
pub async fn grant_at_the_end(
    store: &Store,
    raw: &sqlx::SqlitePool,
    task: &str,
    shown: orchard_store::Approve<'_>,
    last: &str,
) -> Result<()> {
    let ids = link(store, "home", letter("one", task)).await?;
    see(
        store,
        "home",
        &ids.artifact,
        1,
        &Letter {
            draft: 1,
            signed: true,
            ..Default::default()
        },
    )
    .await?;
    assert!(matches!(
        store
            .agree_to_kind(tap("home"), "letter", "files", &Default::default(), None)
            .await?,
        Tapped::Done(_)
    ));
    let kind = letters("files");
    let access = store
        .proposed_access("home", &ids.artifact, task, &kind)
        .await?
        .unwrap();
    assert_eq!(access.change, Some(false));
    let links = orchard_store::ApprovalLinks {
        reviews: None,
        now: 0,
        places: Default::default(),
        behind: None,
        limits: None,
        kinds: [(ids.artifact.clone(), kind.clone())].into(),
        choices: vec![orchard_store::LinkChoice {
            link: ids.link.clone(),
            shown: access.shown,
            comment: access.comment,
            change: Some(true),
        }],
    };
    let publication = shown.publication + 1;
    let approved = store
        .approve_after(tap("home"), task, shown, &links, "[]", |_| {
            std::future::ready(true)
        })
        .await?;
    assert!(matches!(approved, Tapped::Done(_)), "{approved:?}");
    let access = async || store.link_access("home", &ids.artifact, task, &kind).await;
    assert!(access().await?.is_none());
    let active: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM link_access WHERE link=? AND active)")
            .bind(&ids.link)
            .fetch_one(raw)
            .await?;
    let undo = orchard_store::Undoes {
        publication,
        ..Default::default()
    };
    let opened = store.reopen(tap("home"), last, undo, "Again").await?;
    assert!(matches!(opened, Tapped::Done(_)), "{opened:?}");
    assert_eq!(access().await?.unwrap().change, Some(false));
    assert!(!active);
    Ok(())
}
