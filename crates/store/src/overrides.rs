//! What is different for the owner at one artifact type, as one text. What it means is up to whoever reads it.

use sqlx::{Result, Row, SqliteConnection, sqlite::SqliteRow};

use crate::{
    Store,
    commands::{Refusal, Tap, Tapped, Touches},
    values::json,
};

/// The one that counts for an artifact type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverrideView {
    pub kind: String,
    /// Goes up with each change, also when there was none in between.
    pub number: i64,
    pub text: String,
    /// The files of the artifact type at the last yes that was for both.
    pub files: String,
    pub grants_rest: bool,
    pub by: String,
    /// In Unix milliseconds.
    pub at: i64,
}

/// With this in a query, `kind` says an artifact type for which something may happen by itself.
pub(crate) const BY_ITSELF: &str = "SELECT o.kind FROM kind_overrides o, json_tree(o.text) j
    WHERE o.space=?1 AND o.ended_at IS NULL AND NOT o.grants_rest AND j.key='may' AND j.value='by_itself'";

impl Store {
    pub async fn overrides(&self, space: &str) -> Result<Vec<OverrideView>> {
        let rows = sqlx::query(
            "SELECT * FROM kind_overrides WHERE space=? AND ended_at IS NULL ORDER BY kind",
        )
        .bind(space)
        .fetch_all(&self.0)
        .await?;
        let read = |row: &SqliteRow| {
            Ok(OverrideView {
                kind: row.try_get("kind")?,
                number: row.try_get("number")?,
                text: row.try_get("text")?,
                files: row.try_get("files")?,
                grants_rest: row.try_get("grants_rest")?,
                by: row.try_get("set_by")?,
                at: row.try_get("set_at")?,
            })
        };
        rows.iter().map(read).collect()
    }

    /// The owner's yes to exactly this text, or to none any more. `after` is the number of the one on
    /// screen, and 0 if there was none.
    pub async fn set_override(
        &self,
        tap: Tap<'_>,
        kind: &str,
        text: Option<&str>,
        files: &str,
        after: i64,
        now: i64,
    ) -> Result<Tapped<()>> {
        let what = json(&("set override", kind, text, files, after));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        if counts(&mut tx, tap.space, kind).await?.unwrap_or(0) != after {
            return Ok(Refusal::Outdated.into());
        }
        sqlx::query(
            "UPDATE kind_overrides SET ended_by=?, ended_at=?
            WHERE space=? AND kind=? AND ended_at IS NULL",
        )
        .bind(tap.owner)
        .bind(now)
        .bind(tap.space)
        .bind(kind)
        .execute(&mut *tx)
        .await?;
        if let Some(text) = text {
            sqlx::query(
                "INSERT INTO kind_overrides(space,kind,number,text,files,set_by,set_at)
                SELECT ?1,?2,coalesce(max(number),0)+1,?3,?4,?5,?6 FROM kind_overrides
                WHERE space=?1 AND kind=?2",
            )
            .bind(tap.space)
            .bind(kind)
            .bind(text)
            .bind(files)
            .bind(tap.owner)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        }
        tap.record(&mut tx, &what, kind, None).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }

    /// The owner says that this is where the artifact is now, so what is different there counts.
    pub async fn confirm_place(
        &self,
        tap: Tap<'_>,
        artifact: &str,
        place: &str,
    ) -> Result<Tapped<()>> {
        let what = json(&("confirm place", artifact, place));
        let mut tx = self.write().await?;
        if let Some(earlier) = tap.earlier(&mut tx, &what, Touches::NoWork).await? {
            return Ok(earlier.into());
        }
        let done = sqlx::query(
            "UPDATE artifacts SET place_before=NULL, in_a_row=0
            WHERE space=? AND id=? AND place=? AND place_before IS NOT NULL",
        )
        .bind(tap.space)
        .bind(artifact)
        .bind(place)
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() != 1 {
            return Ok(Refusal::Outdated.into());
        }
        sqlx::query(
            "UPDATE rollouts SET asked_at=0 WHERE space=?1 AND ended IS NULL
            AND (artifact=?2 OR id IN (SELECT rollout FROM log_readers WHERE space=?1 AND artifact=?2))",
        )
        .bind(tap.space)
        .bind(artifact)
        .execute(&mut *tx)
        .await?;
        tap.record(&mut tx, &what, artifact, None).await?;
        tx.commit().await?;
        Ok(Tapped::Done(()))
    }
}

/// The number of the one that counts.
pub(crate) async fn counts(
    tx: &mut SqliteConnection,
    space: &str,
    kind: &str,
) -> Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT number FROM kind_overrides WHERE space=? AND kind=? AND ended_at IS NULL",
    )
    .bind(space)
    .bind(kind)
    .fetch_optional(tx)
    .await
}

/// The owner agreed to new files with this beside them, so that yes is for both.
pub(crate) async fn agreed_with(
    tx: &mut SqliteConnection,
    space: &str,
    kind: &str,
    files: &str,
    shown: Option<i64>,
) -> Result<bool> {
    if counts(tx, space, kind).await? != shown {
        return Ok(false);
    }
    // Never rebind a grant to changed terms, even on a return to the original files.
    // Owner-only limits, hidden actions and fixed inputs keep applying.
    sqlx::query("UPDATE action_rules SET grants_rest=1
        WHERE space=?2 AND kind=?3 AND ended_at IS NULL AND who<>'owner'
        AND ?1<>(SELECT digest FROM kind_yes WHERE space=?2 AND kind=?3 ORDER BY number DESC LIMIT 1)")
        .bind(files).bind(space).bind(kind).execute(&mut *tx).await?;
    sqlx::query(
        "UPDATE kind_overrides SET grants_rest=grants_rest OR files<>?1, files=?1
        WHERE space=?2 AND kind=?3 AND ended_at IS NULL",
    )
    .bind(files)
    .bind(space)
    .bind(kind)
    .execute(tx)
    .await?;
    Ok(true)
}

/// A resting grant matches no action or create command. Keep its original digest in history.
pub(crate) fn grant_digest(row: &SqliteRow) -> Result<String> {
    if row.try_get::<bool, _>("grants_rest")? {
        return Ok(String::new());
    }
    row.try_get("digest")
}
