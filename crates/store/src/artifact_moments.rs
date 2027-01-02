//! What happened to a task, for the artifact types of what is linked to it. The schema writes each moment in
//! the same step as what happened, so none is lost. An artifact type can answer with drafts for the owner.

use orchard_core::{artifact::Values, needs_person::Action};
use sqlx::{
    Result, Row,
    sqlite::{SqliteConnection, SqliteRow},
};

use crate::{
    OfKind, Store,
    action_rules::what_it_is,
    artifact_actions::{ActionWords, MOST_WANTED},
    artifacts::values_json,
    values::{json, new_id},
};

/// How often a program is asked about one moment if it gives no answer, and how long the first wait
/// is. Each one after it is five times as long.
const TRIES: i64 = 5;
const FIRST_WAIT: i64 = 60_000;

/// A moment that an artifact type did not hear of yet, and that is still true.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MomentView {
    pub number: i64,
    pub name: String,
    pub at: i64,
    pub kind: String,
    pub artifact: String,
    pub theirs: String,
    pub version: String,
    pub task: String,
    pub task_title: String,
    /// ID and name.
    pub phase: Option<(String, String)>,
    /// The commit of the result that it is about.
    pub commit: Option<String>,
}

/// What an artifact type proposes, in the words that the owner will read.
#[derive(Clone, Debug)]
pub struct KindProposes {
    pub action: String,
    pub input: Values,
    pub words: ActionWords,
    pub why: String,
}

impl Store {
    /// The oldest first. Those of an archived project wait until it is back. `counts` does not say
    /// that, because what does not count is forgotten.
    pub async fn moments(&self, space: &str, now: i64) -> Result<Vec<MomentView>> {
        let rows = sqlx::query(
            "SELECT m.number, m.name, m.at, a.kind, a.id AS artifact, a.theirs, a.version,
                t.id AS task, t.title, p.id AS phase, p.name AS phase_name, r.files
            FROM moments_now m JOIN artifacts a ON a.space=m.space AND a.id=m.artifact
            JOIN tasks t ON t.space=m.space AND t.id=m.task
            LEFT JOIN phases p ON p.space=m.space AND p.id=m.phase
            LEFT JOIN results r ON r.space=m.space AND r.id=m.result
            WHERE m.space=? AND m.told=0 AND m.counts=1 AND m.not_before<=? AND a.reading>0
            AND NOT EXISTS (SELECT 1 FROM archived_projects j
                WHERE j.space=t.space AND j.project=t.project)
            ORDER BY m.number",
        )
        .bind(space)
        .bind(now)
        .fetch_all(&self.0)
        .await?;
        rows.iter().map(view).collect()
    }

    /// The artifact type does not want to hear of these.
    pub async fn forget_moments(&self, space: &str, numbers: &[i64]) -> Result<()> {
        let gone = sqlx::query(
            "DELETE FROM artifact_moments WHERE space=? AND told=0
            AND number IN (SELECT value FROM json_each(?))",
        );
        self.change(gone.bind(space).bind(json(&numbers))).await?;
        Ok(())
    }

    /// Call this before the program is asked. The try counts from here, so a Host that dies during one
    /// does not repeat it for ever. False if nobody may ask now, or any more.
    pub async fn begin_moment(&self, space: &str, number: i64, now: i64) -> Result<bool> {
        let mut tx = self.write().await?;
        let tries: Option<i64> = sqlx::query_scalar(
            "UPDATE artifact_moments SET tries=tries+1 WHERE space=? AND number=? AND told=0
            AND not_before<=? RETURNING tries",
        )
        .bind(space)
        .bind(number)
        .bind(now)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(tries) = tries else {
            return Ok(false);
        };
        rest(&mut tx, number, tries, TRIES, now).await?;
        tx.commit().await?;
        Ok(tries <= TRIES)
    }

    /// Its program gave no answer. After the last try nobody asks again.
    pub async fn moment_failed(&self, space: &str, number: i64, now: i64) -> Result<()> {
        let mut tx = self.write().await?;
        let tries: Option<i64> = sqlx::query_scalar(
            "SELECT tries FROM artifact_moments WHERE space=? AND number=? AND told=0",
        )
        .bind(space)
        .bind(number)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(tries) = tries {
            rest(&mut tx, number, tries, TRIES - 1, now).await?;
        }
        tx.commit().await
    }

    /// Nobody can say that its program gave no answer, so that try does not count.
    pub async fn moment_was_not_told(&self, space: &str, number: i64) -> Result<()> {
        let again = sqlx::query(NOT_TOLD).bind(space).bind(number);
        self.change(again).await?;
        Ok(())
    }

    /// Keep what an artifact type proposed, each as a draft for the owner. The same one for the same version is
    /// not made twice, also if the owner said no to it. If the reason or the version is another one by
    /// now, nothing is kept, and the artifact type is asked again if the moment still counts.
    pub async fn keep_proposals(
        &self,
        space: &str,
        moment: &MomentView,
        proposed: &[KindProposes],
        kind: &OfKind,
        now: i64,
    ) -> Result<()> {
        let mut tx = self.write().await?;
        let still: Option<bool> = sqlx::query_scalar(
            "SELECT m.counts=1 AND a.version=? AND a.gone=0 AND NOT EXISTS
                (SELECT 1 FROM archived_projects j WHERE j.space=t.space AND j.project=t.project)
            FROM moments_now m JOIN artifacts a ON a.space=m.space AND a.id=m.artifact
            JOIN tasks t ON t.space=m.space AND t.id=m.task
            WHERE m.space=? AND m.number=? AND m.told=0",
        )
        .bind(&moment.version)
        .bind(space)
        .bind(moment.number)
        .fetch_optional(&mut *tx)
        .await?;
        if still != Some(true) {
            let again = sqlx::query(NOT_TOLD).bind(space).bind(moment.number);
            again.execute(&mut *tx).await?;
            return tx.commit().await;
        }
        let name: String = sqlx::query_scalar("SELECT kind FROM artifacts WHERE space=? AND id=?")
            .bind(space)
            .bind(&moment.artifact)
            .fetch_one(&mut *tx)
            .await?;
        let mut kept = false;
        for one in proposed {
            let does = what_it_is((&name, kind), &one.action, &one.input).into_iter();
            let does: Vec<_> = does.map(Action::name).collect();
            let input = values_json(&one.input);
            let id = new_id(&mut tx, "x").await?;
            let new = sqlx::query(
                "INSERT INTO artifact_actions(space,id,artifact,action,input,version,digest,words,
                    state,by,moment,task,why,at,does)
                SELECT ?1,?2,?3,?4,?5,?6,?7,?8,'asks','kind',?9,?10,?11,?12,?14
                WHERE NOT EXISTS (SELECT 1 FROM artifact_actions x WHERE x.space=?1
                    AND x.artifact=?3 AND x.action=?4 AND x.input=?5 AND x.version=?6
                    AND (x.state='asks' OR x.moment IS NOT NULL AND x.state<>'outdated'))
                AND (SELECT count(*) FROM artifact_actions x WHERE x.space=?1 AND x.artifact=?3
                    AND x.state='asks')<?13",
            )
            .bind(space)
            .bind(id)
            .bind(&moment.artifact)
            .bind(&one.action)
            .bind(input)
            .bind(&moment.version)
            .bind(&kind.digest)
            .bind(json(&one.words))
            .bind(moment.number)
            .bind(&moment.task)
            .bind(&one.why)
            .bind(now)
            .bind(i64::try_from(MOST_WANTED).unwrap_or(i64::MAX))
            .bind(json(&does))
            .execute(&mut *tx)
            .await?;
            kept |= new.rows_affected() > 0;
        }
        // Only a draft needs to know later whether its reason still counts.
        let over = match kept {
            true => "UPDATE artifact_moments SET told=1 WHERE number=?",
            false => "DELETE FROM artifact_moments WHERE number=?",
        };
        let over = sqlx::query(over).bind(moment.number);
        over.execute(&mut *tx).await?;
        tx.commit().await
    }
}

const NOT_TOLD: &str = "UPDATE artifact_moments SET tries=max(tries-1,0), not_before=0
    WHERE space=? AND number=? AND told=0";

/// Lets the moment wait for its next try, or forgets it after more than `most` of them.
async fn rest(
    tx: &mut SqliteConnection,
    number: i64,
    tries: i64,
    most: i64,
    now: i64,
) -> Result<()> {
    if tries > most {
        let gone = sqlx::query("DELETE FROM artifact_moments WHERE number=?");
        gone.bind(number).execute(tx).await?;
        return Ok(());
    }
    let wait = FIRST_WAIT * 5_i64.pow(u32::try_from(tries - 1).unwrap_or(0).min(4));
    sqlx::query("UPDATE artifact_moments SET not_before=? WHERE number=?")
        .bind(now + wait)
        .bind(number)
        .execute(tx)
        .await?;
    Ok(())
}

fn view(row: &SqliteRow) -> Result<MomentView> {
    let phase: Option<String> = row.try_get("phase")?;
    Ok(MomentView {
        number: row.try_get("number")?,
        name: row.try_get("name")?,
        at: row.try_get("at")?,
        kind: row.try_get("kind")?,
        artifact: row.try_get("artifact")?,
        theirs: row.try_get("theirs")?,
        version: row.try_get("version")?,
        task: row.try_get("task")?,
        task_title: row.try_get("title")?,
        phase: phase.zip(row.try_get("phase_name")?),
        commit: row.try_get("files")?,
    })
}
