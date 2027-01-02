//! The only start for a tap or a rule, including an answer to a proposal.
use orchard_core::{artifact::Values, needs_person::Action};
use sqlx::{Result, SqliteConnection};

use super::{MergeBy, merge_gate};
use crate::{
    OfKind,
    action_rules::what_it_is,
    artifact_actions::{ActionBy, ActionWords},
    artifacts::values_json,
    commands::Refusal,
    values::{json, new_id},
};

pub(crate) struct Start<'a> {
    pub space: &'a str,
    pub artifact: &'a str,
    pub kind: (&'a str, &'a OfKind),
    pub version: &'a str,
    pub action: &'a str,
    pub input: &'a Values,
    pub runs: Option<&'a str>,
    pub words: &'a ActionWords,
    pub operation: &'a str,
    pub owner: &'a str,
    pub proposal: Option<&'a str>,
    pub again_of: Option<&'a str>,
    pub rule: Option<(&'a str, &'a str)>,
}

impl Start<'_> {
    pub(crate) async fn begin(
        self,
        tx: &mut SqliteConnection,
        by: MergeBy,
        now: i64,
    ) -> Result<Result<String, Refusal>> {
        let confirmed = matches!(by, MergeBy::Confirmed);
        if let Some(no) = merge_gate(
            tx,
            (self.space, self.artifact),
            self.kind,
            (self.action, self.input),
            by,
        )
        .await?
        {
            return Ok(Err(no));
        }
        self.save(tx, now, confirmed).await
    }

    async fn save(
        self,
        tx: &mut SqliteConnection,
        now: i64,
        confirmed: bool,
    ) -> Result<Result<String, Refusal>> {
        let input = values_json(self.input);
        let does = what_it_is(self.kind, self.action, self.input)
            .into_iter()
            .map(Action::name)
            .collect::<Vec<_>>();
        let merge_send = (confirmed || does.contains(&Action::Merge.name())).then_some("waiting");
        let (task, rule) = self.rule.unzip();
        let kind = self.kind.1;
        let id = if let Some(draft) = self.proposal {
            // Only words that the owner wrote anew change the author.
            let done=sqlx::query(
                "UPDATE artifact_actions SET state='running', by=iif(?16 IS NOT NULL OR input=?1,by,'owner'),
                    input=?1, digest=?2, words=?3, operation=?4, decided_by=?5, decided_at=?6,
                    again_of=?7, runs=?13, settings=?14, does=?15, rule=coalesce(?16,rule), merge_send=?17
                 WHERE space=?8 AND id=?9 AND state='asks' AND artifact=?10 AND action=?11 AND version=?12")
                .bind(input).bind(&kind.digest).bind(json(self.words)).bind(self.operation)
                .bind(self.owner).bind(now).bind(self.again_of).bind(self.space).bind(draft)
                .bind(self.artifact).bind(self.action).bind(self.version).bind(self.runs)
                .bind(values_json(&kind.settings)).bind(json(&does)).bind(rule).bind(merge_send)
                .execute(&mut *tx).await?;
            if done.rows_affected() != 1 {
                return Ok(Err(Refusal::Outdated));
            }
            draft.to_owned()
        } else {
            let id = new_id(tx, "x").await?;
            let who = if rule.is_some() {
                ActionBy::Rule
            } else {
                ActionBy::Owner
            };
            sqlx::query(
                "INSERT INTO artifact_actions(space,id,artifact,action,input,version,digest,
                    words,operation,state,by,task,at,decided_by,rule,decided_at,runs,settings,does,again_of,merge_send)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,'running',?10,?11,?12,?13,?14,?12,?15,?16,?17,?18,?19)")
                .bind(self.space).bind(&id).bind(self.artifact).bind(self.action).bind(input)
                .bind(self.version).bind(&kind.digest).bind(json(self.words)).bind(self.operation)
                .bind(who.name()).bind(task).bind(now).bind(self.owner).bind(rule).bind(self.runs)
                .bind(values_json(&kind.settings)).bind(json(&does)).bind(self.again_of).bind(merge_send)
                .execute(&mut *tx).await?;
            id
        };
        // Reallowing identical files gives a different permission.
        sqlx::query(
            "UPDATE artifact_actions SET permission=(SELECT number FROM kind_yes
            WHERE space=?1 AND kind=?3 AND ended_at IS NULL) WHERE space=?1 AND id=?2",
        )
        .bind(self.space)
        .bind(&id)
        .bind(self.kind.0)
        .execute(&mut *tx)
        .await?;
        if merge_send.is_none() {
            super::count_attempt(tx, self.space, self.artifact, rule.is_some()).await?;
        }
        Ok(Ok(id))
    }
}
