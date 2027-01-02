//! The owner's yes to an artifact type, and whose words go to an agent without a tap.

use std::collections::BTreeMap;

use sqlx::{Result, Row, SqliteConnection};

use crate::{
    Store,
    board::tick,
    commands::{Refusal, Tap, Tapped, Touches},
    overrides::agreed_with,
    values::{from_json, json},
};

/// The newest yes to one artifact type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KindYes {
    pub kind: String,
    /// All of its files as one text. The program may run only while they are these.
    pub digest: String,
    /// Each file with its hash.
    pub files: BTreeMap<String, String>,
    /// In Unix milliseconds.
    pub at: i64,
    pub by: String,
    /// The owner did not take it back.
    pub holds: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChosenPerson {
    pub kind: String,
    /// As the source knows it. `None` is everybody.
    pub id: Option<String>,
    pub name: String,
}

impl Store {
    /// The newest yes to each artifact type, also if it was taken back.
    pub async fn kind_yeses(&self, space: &str) -> Result<Vec<KindYes>> {
        let rows = sqlx::query(
            "SELECT * FROM kind_yes y WHERE space=? AND number=
                (SELECT max(n.number) FROM kind_yes n WHERE n.space=y.space AND n.kind=y.kind)
            ORDER BY kind",
        )
        .bind(space)
        .fetch_all(&self.0)
        .await?;
        let read = |row: &sqlx::sqlite::SqliteRow| {
            Ok(KindYes {
                kind: row.try_get("kind")?,
                digest: row.try_get("digest")?,
                files: from_json(row.try_get("files")?)?,
                at: row.try_get("at")?,
                by: row.try_get("by")?,
                holds: row.try_get::<Option<i64>, _>("ended_at")?.is_none(),
            })
        };
        rows.iter().map(read).collect()
    }

    /// Orchard may run the program of this artifact type from now on, as long as its files are these.
    pub async fn agree_to_kind(
        &self,
        tap: Tap<'_>,
        kind: &str,
        digest: &str,
        files: &BTreeMap<String, String>,
        shown_override: Option<i64>,
    ) -> Result<Tapped<()>> {
        let what = match shown_override {
            None => json(&("agree to kind", kind, digest)),
            Some(number) => json(&("agree to kind", kind, digest, number)),
        };
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        if !agreed_with(&mut tx, tap.space, kind, digest, shown_override).await? {
            return Ok(Refusal::Outdated.into());
        }
        let at = tick(&mut tx).await?;
        end_yes(&mut tx, tap, kind, at).await?;
        sqlx::query("INSERT INTO kind_yes(space,kind,digest,files,at,by) VALUES (?,?,?,?,?,?)")
            .bind(tap.space)
            .bind(kind)
            .bind(digest)
            .bind(json(files))
            .bind(at)
            .bind(tap.owner)
            .execute(&mut *tx)
            .await?;
        tap.record(&mut tx, &what, kind, None).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// Its program never runs again before the next yes. `at` is when the one on screen was given.
    pub async fn take_back_kind(&self, tap: Tap<'_>, kind: &str, at: i64) -> Result<Tapped<()>> {
        let what = json(&("take back kind", kind, at));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        let stands: Option<i64> = sqlx::query_scalar(
            "SELECT at FROM kind_yes WHERE space=? AND kind=? AND ended_at IS NULL",
        )
        .bind(tap.space)
        .bind(kind)
        .fetch_optional(&mut *tx)
        .await?;
        if stands != Some(at) {
            return Ok(Refusal::Outdated.into());
        }
        let now = tick(&mut tx).await?;
        end_yes(&mut tx, tap, kind, now).await?;
        tap.record(&mut tx, &what, kind, None).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// What this person writes from now on goes to agents without a tap, where the policy of the
    /// account allows it, or not any more. `person` is their ID and name. `None` is everybody whom
    /// the source names, also bots and strangers.
    pub async fn choose_person(
        &self,
        tap: Tap<'_>,
        kind: &str,
        person: Option<(&str, &str)>,
        choose: bool,
    ) -> Result<Tapped<()>> {
        let what = json(&("choose person", kind, person, choose));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        let (id, name) = person.unwrap_or_default();
        // A missing ID must never mean everybody.
        if person.is_some() && id.trim().is_empty() {
            return Ok(Refusal::Missing.into());
        }
        let sql = match choose {
            true => {
                "INSERT INTO news_people(space,kind,person,name,everyone,since)
                SELECT ?1,?2,?3,?4,?5,coalesce(max(seq),0) FROM events WHERE true
                ON CONFLICT(space,kind,person) DO NOTHING"
            }
            false => {
                "DELETE FROM news_people WHERE space=?1 AND kind=?2 AND person=?3
                AND ?4 IS NOT NULL AND everyone=?5"
            }
        };
        sqlx::query(sql)
            .bind(tap.space)
            .bind(kind)
            .bind(id)
            .bind(name)
            .bind(person.is_none())
            .execute(&mut *tx)
            .await?;
        tap.record(&mut tx, &what, kind, None).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    pub async fn chosen_people(&self, space: &str) -> Result<Vec<ChosenPerson>> {
        let rows: Vec<(String, String, String, bool)> = sqlx::query_as(
            "SELECT kind, person, name, everyone FROM news_people WHERE space=? ORDER BY kind, name",
        )
        .bind(space)
        .fetch_all(&self.0)
        .await?;
        let people = rows.into_iter().map(|(kind, id, name, everyone)| {
            let id = (!everyone).then_some(id);
            ChosenPerson { kind, id, name }
        });
        Ok(people.collect())
    }
}

async fn end_yes(tx: &mut SqliteConnection, tap: Tap<'_>, kind: &str, at: i64) -> Result<()> {
    let waiting: Vec<String> = sqlx::query_scalar(
        "SELECT x.id FROM artifact_actions x JOIN artifacts a ON a.space=x.space AND a.id=x.artifact
         WHERE x.space=? AND a.kind=? AND x.state='running' AND x.merge_send='waiting'",
    ).bind(tap.space).bind(kind).fetch_all(&mut *tx).await?;
    for id in waiting {
        crate::holds::stop_waiting(
            tx,
            tap.space,
            crate::holds::Stop::One(
                &id,
                "Permission for this artifact type ended before the merge was sent.",
            ),
        )
        .await?;
    }
    sqlx::query(
        "UPDATE kind_yes SET ended_at=?, ended_by=? WHERE space=? AND kind=? AND ended_at IS NULL",
    )
    .bind(at)
    .bind(tap.owner)
    .bind(tap.space)
    .bind(kind)
    .execute(tx)
    .await?;
    Ok(())
}
