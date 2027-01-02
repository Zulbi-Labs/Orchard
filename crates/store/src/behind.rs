// Decides: rights, start, data
//! An approved association with a flag does not give a rollout right.
use crate::{
    OfKind, Store,
    action_rules::kind_allowed,
    artifacts::values,
    contained,
    flag_ends::{Observation, evidence, observation},
    values::{from_json, json},
};
use orchard_core::{
    artifact::{Contains, Type, Value},
    behind::{self, Reach, Variants},
};
use serde::{Deserialize, Serialize};
use sqlx::{Result, Row, SqliteConnection, sqlite::SqliteRow};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize)]
pub struct Binding {
    pub change: Option<String>,
    pub variant: Option<String>,
    pub flag: Source,
    pub place: Source,
}
#[derive(Serialize, Deserialize)]
pub struct Source {
    pub id: String,
    link: String,
    pub name: String,
    pub title: String,
}

pub struct Exposure {
    pub binding: Binding,
    pub reach: Reach,
    pub audience: Option<String>,
    pub live: Contains,
    pub shown: String,
}

fn source(
    rows: &[SqliteRow],
    kinds: &BTreeMap<String, OfKind>,
    name: &str,
    flag: bool,
) -> Result<std::result::Result<Source, String>> {
    let mut found = Vec::new();
    for row in rows {
        if row.try_get::<&str, _>("theirs")? == name
            || row.try_get::<Option<&str>, _>("link")? == Some(name)
        {
            found.push(row);
        }
    }
    let what = if flag { "the flag" } else { "the deployment" };
    let [row] = found.as_slice() else {
        return Ok(Err(format!("Confirm one link for {what} on this task.")));
    };
    let id: String = row.try_get("id")?;
    let deployment: bool = row.try_get("deployment")?;
    let works = kinds.get(&id).is_some_and(|kind| {
        if flag {
            kind.share.is_some()
                || kind.fields.iter().any(|field| {
                    (field.name == "off_for_everyone" && field.of == Type::YesNo)
                        || (field.name == "audience" && field.of == Type::Text)
                })
        } else {
            deployment
        }
    });
    if !works {
        return Ok(Err(format!("Check the artifact type for {what}.")));
    }
    Ok(Ok(Source {
        id,
        link: row.try_get("link_id")?,
        name: name.into(),
        title: row.try_get("title")?,
    }))
}

pub(crate) async fn bindings(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    revision: i64,
    kinds: &BTreeMap<String, OfKind>,
) -> Result<std::result::Result<Vec<Binding>, String>> {
    let design: String =
        sqlx::query_scalar("SELECT text FROM revisions WHERE space=? AND task=? AND number=?")
            .bind(space)
            .bind(task)
            .bind(revision)
            .fetch_one(&mut *tx)
            .await?;
    let declarations = match behind::named(&design) {
        Ok(all) if all.is_empty() => return Ok(Ok(vec![])),
        Ok(all) => all,
        Err(why) => return Ok(Err(why)),
    };
    let rows = sqlx::query(
        "SELECT a.id,a.link,a.theirs,a.title,l.id AS link_id,
        a.kind IN (SELECT kind FROM deployment_kinds WHERE space=a.space) AS deployment
        FROM artifact_links l JOIN artifacts a ON a.space=l.space AND a.id=l.artifact
        WHERE l.space=? AND l.task=? AND l.ended IS NULL AND l.confirmed",
    )
    .bind(space)
    .bind(task)
    .fetch_all(&mut *tx)
    .await?;
    let mut all = vec![];
    for one in declarations {
        let flag = match source(&rows, kinds, &one.flag, true)? {
            Ok(one) => one,
            Err(why) => return Ok(Err(why)),
        };
        let place = match source(&rows, kinds, &one.place, false)? {
            Ok(one) => one,
            Err(why) => return Ok(Err(why)),
        };
        if flag.id == place.id {
            return Ok(Err(
                "Use different links for the flag and the deployment.".into()
            ));
        }
        all.push(Binding {
            change: one.change,
            variant: one.variant,
            flag,
            place,
        });
    }
    Ok(Ok(all))
}

pub(crate) async fn approve(
    tx: &mut SqliteConnection,
    space: &str,
    task: &str,
    publication: i64,
    bindings: &[Binding],
) -> Result<()> {
    for one in bindings {
        let line: String = sqlx::query_scalar(
            "SELECT id FROM lines WHERE space=? AND task=? AND out_by IS NULL
            AND (?3 IS NULL OR name=?3)",
        )
        .bind(space)
        .bind(task)
        .bind(&one.change)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO change_flags(space,task,publication,line,binding) VALUES (?,?,?,?,?)",
        )
        .bind(space)
        .bind(task)
        .bind(publication)
        .bind(line)
        .bind(json(one))
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO flag_sources(space,artifact,is_flag) VALUES (?,?,1)
            ON CONFLICT(space,artifact) DO UPDATE SET is_flag=1",
        )
        .bind(space)
        .bind(&one.flag.id)
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

/// The same final step that the owner sees, even if a later step was switched off.
pub(crate) async fn needs_owner(
    tx: &mut SqliteConnection,
    space: &str,
    phase: &str,
) -> Result<bool> {
    let steps: Vec<(String, bool)> = sqlx::query_as(
        "SELECT f.phase, f.accepted OR f.left_out FROM phases p
        JOIN change_flags b ON b.space=p.space AND b.line=p.line
        JOIN phase_facts f ON f.space=p.space AND f.line=p.line
        WHERE p.space=? AND p.id=? AND b.publication=(
            SELECT max(number) FROM publications WHERE space=b.space AND task=b.task)",
    )
    .bind(space)
    .bind(phase)
    .fetch_all(tx)
    .await?;
    Ok(orchard_core::accept::finishes(
        phase,
        steps.iter().map(|(id, over)| (id.as_str(), *over)),
    ))
}

async fn reading(
    tx: &mut SqliteConnection,
    space: &str,
    source: &Source,
    kind: Option<&OfKind>,
) -> Result<Option<SqliteRow>> {
    let Some(kind) = kind else { return Ok(None) };
    if !kind_allowed(tx, space, &source.id, &kind.digest).await? {
        return Ok(None);
    }
    sqlx::query(concat!(
        "SELECT a.fields,a.version,a.contains,a.digest,l.deploy_after,",
        evidence!(),
        " FROM artifacts a JOIN artifact_links l ON l.space=a.space AND l.artifact=a.id
        WHERE a.space=? AND a.id=? AND l.id=? AND l.ended IS NULL AND l.confirmed AND a.digest=?"
    ))
    .bind(space)
    .bind(&source.id)
    .bind(&source.link)
    .bind(&kind.digest)
    .fetch_optional(tx)
    .await
}

// A list can be read before the writer is taken. Bind its audience to the same
// confirmed links and source versions at the point where the result is accepted.
async fn stamp(tx: &mut SqliteConnection, space: &str, binding: &Binding) -> Result<String> {
    let mut readings = Vec::new();
    for source in [&binding.flag, &binding.place] {
        let row: Option<String> = sqlx::query_scalar(
            "SELECT json_array(a.digest,a.version,a.gone,a.why,a.fields,a.contains)
             FROM artifacts a JOIN artifact_links l ON l.space=a.space AND l.artifact=a.id
             WHERE a.space=? AND a.id=? AND l.id=? AND l.ended IS NULL AND l.confirmed",
        )
        .bind(space)
        .bind(&source.id)
        .bind(&source.link)
        .fetch_optional(&mut *tx)
        .await?;
        readings.push(row);
    }
    Ok(crate::drafted::mark(&json(&(binding, readings))))
}

pub(crate) async fn reviewed(
    tx: &mut SqliteConnection,
    space: &str,
    result: &str,
    effects: &str,
) -> Result<bool> {
    let Some(line) = crate::lines::of_result(tx, space, result).await? else {
        return Ok(false);
    };
    let Some((number, binding)) = Store::flag_in(tx, space, &line).await? else {
        return Ok(false);
    };
    let expected = format!("{result}@{number}@{}", stamp(tx, space, &binding).await?);
    let Ok(list) = serde_json::from_str::<Vec<serde_json::Value>>(effects) else {
        return Ok(false);
    };
    Ok(list.iter().any(|item| {
        item["kind"] == "exposure"
            && item["target"].as_str().is_some_and(|id| {
                id.strip_prefix(&expected)
                    .is_some_and(|rest| rest.starts_with('@'))
            })
    }))
}

impl Store {
    pub async fn flags_in_design(
        &self,
        space: &str,
        task: &str,
        revision: i64,
        kinds: &BTreeMap<String, OfKind>,
    ) -> Result<std::result::Result<Vec<Binding>, String>> {
        bindings(&mut *self.0.begin().await?, space, task, revision, kinds).await
    }

    pub async fn flag_of_change(&self, space: &str, line: &str) -> Result<Option<(i64, Binding)>> {
        Self::flag_in(&mut *self.0.begin().await?, space, line).await
    }

    async fn flag_in(
        tx: &mut SqliteConnection,
        space: &str,
        line: &str,
    ) -> Result<Option<(i64, Binding)>> {
        let row: Option<(i64, String)> = sqlx::query_as(
            "SELECT publication,binding FROM change_flags b WHERE space=? AND line=?
            AND publication=(SELECT max(number) FROM publications WHERE space=b.space AND task=b.task)",
        )
        .bind(space)
        .bind(line)
        .fetch_optional(tx)
        .await?;
        row.map(|(n, b)| Ok((n, from_json(&b)?))).transpose()
    }

    /// Resolve the proposed design against the same line mapping as approval. The first
    /// named change can inherit the work of the previously unnamed one.
    pub async fn proposed_flag(
        &self,
        space: &str,
        task: &str,
        revision: i64,
        line: &str,
        kinds: &BTreeMap<String, OfKind>,
    ) -> Result<Option<Binding>> {
        let mut tx = self.0.begin().await?;
        let Ok(mut all) = bindings(&mut tx, space, task, revision, kinds).await? else {
            return Ok(None);
        };
        if all.is_empty() || all[0].change.is_none() {
            return Ok(all.pop());
        }
        let Ok(names) = crate::lines::named(&mut tx, space, (task, revision)).await? else {
            return Ok(None);
        };
        let name = names
            .lines
            .iter()
            .zip(&names.changes)
            .find(|(id, _)| id.as_deref() == Some(line))
            .map(|(_, change)| &change.name);
        Ok(all.into_iter().find(|one| one.change.as_ref() == name))
    }

    /// A new link must not redirect even the read before a tap.
    pub async fn flag_to_read(&self, space: &str, binding: &Binding) -> Result<Option<String>> {
        sqlx::query_scalar(
            "SELECT artifact FROM artifact_links WHERE space=? AND id=? AND artifact=?
            AND ended IS NULL AND confirmed",
        )
        .bind(space)
        .bind(&binding.flag.link)
        .bind(&binding.flag.id)
        .fetch_optional(&self.0)
        .await
    }

    pub async fn exposure(
        &self,
        space: &str,
        approved: (i64, Binding),
        commit: &str,
        kinds: &BTreeMap<String, OfKind>,
    ) -> Result<Exposure> {
        let (publication, binding) = approved;
        let mut tx = self.0.begin().await?;
        let kind = kinds.get(&binding.flag.id);
        let flag = reading(&mut tx, space, &binding.flag, kind).await?;
        let place = reading(&mut tx, space, &binding.place, kinds.get(&binding.place.id)).await?;
        let mut reach = Reach::Unknown;
        let mut audience = None;
        if let (Some(row), Some(kind)) = (&flag, kind)
            && observation(row)? == Observation::Present
            && !row.try_get::<&str, _>("version")?.is_empty()
        {
            let fields = values(row.try_get("fields")?)?;
            let explicit = kind
                .fields
                .iter()
                .any(|field| field.name == "off_for_everyone");
            let share = kind.share.as_ref().filter(|_| !explicit);
            let shares = match fields.get("variant_shares") {
                Some(Value::Text(text)) => {
                    serde_json::from_str::<BTreeMap<String, Option<f64>>>(text).ok()
                }
                _ => None,
            };
            let variants = if let Some(all) = &shares {
                Variants::Shares(all)
            } else if kind
                .fields
                .iter()
                .any(|f| matches!(f.name.as_str(), "variant" | "variant_shares"))
            {
                Variants::Labelled
            } else {
                Variants::Whole
            };
            (reach, audience) =
                behind::audience(&fields, share, binding.variant.as_deref(), variants);
        }
        let mut live = Contains::CannotTell;
        if let Some(row) = &place
            && observation(row)? == Observation::Present
            && row.try_get::<i64, _>("flag_look")? > row.try_get::<i64, _>("deploy_after")?
            && let Some(answer) = contained::of(row)?
                .unwrap_or_default()
                .into_iter()
                .find(|one| one.version == commit)
        {
            live = answer.is;
        }
        let version = |row: &SqliteRow| -> Result<(String, String)> {
            Ok((row.try_get("digest")?, row.try_get("version")?))
        };
        let shown = json(&(
            publication,
            &binding,
            commit,
            flag.as_ref().map(version).transpose()?,
            place.as_ref().map(version).transpose()?,
            match reach {
                Reach::Off => "off",
                Reach::SomePeople => "may_reach",
                Reach::Unknown => "unknown",
                Reach::UnnamedVariant => "unnamed_variant",
            },
            &audience,
            live.name(),
        ));
        let shown = format!(
            "{publication}@{}@{}",
            stamp(&mut tx, space, &binding).await?,
            crate::drafted::mark(&shown)
        );
        Ok(Exposure {
            binding,
            reach,
            audience,
            live,
            shown,
        })
    }
}
