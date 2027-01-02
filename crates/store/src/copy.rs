//! A copy of the data of an earlier version, because nothing brings an upgrade back.

use std::path::Path;

use sqlx::{
    ConnectOptions, Connection, Error, Result, Row, SqliteConnection,
    sqlite::{SqliteConnectOptions, SqliteRow},
};

use crate::{FOR_OTHERS, Worker};

/// A run that nobody has seen end.
pub struct NotStopped {
    pub worker: Worker,
    /// Empty for a thread.
    pub phase: String,
    /// The title of its task, or the project's name for a Lead.
    pub of: Option<String>,
    pub plugin: Option<String>,
}

/// The number of the data in this file. `None` if there is no data. Data from before there were
/// numbers has 0.
pub async fn data_number(file: &Path) -> Result<Option<i64>> {
    if !file.try_exists()? {
        return Ok(None);
    }
    let mut data = there(file).connect().await?;
    let number: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&mut data)
        .await?;
    // An empty file has 0 too.
    let is_empty: bool = sqlx::query_scalar("SELECT NOT EXISTS(SELECT 1 FROM sqlite_master)")
        .fetch_one(&mut data)
        .await?;
    data.close().await?;
    Ok((!is_empty).then_some(number))
}

/// A moment in Unix seconds as the owner's clock shows it, for whoever has no [`crate::Store`] open.
pub async fn on_the_clock(at: i64) -> Result<String> {
    read_clock(
        "SELECT strftime('%Y-%m-%d %H:%M', ?, 'unixepoch', 'localtime')",
        Some(at),
    )
    .await
}

/// This moment with its seconds.
pub async fn now_on_the_clock() -> Result<String> {
    read_clock(
        "SELECT strftime('%Y-%m-%d %H:%M:%S', 'now', 'localtime')",
        None,
    )
    .await
}

async fn read_clock(question: &'static str, at: Option<i64>) -> Result<String> {
    let mut clock = SqliteConnectOptions::new()
        .in_memory(true)
        .connect()
        .await?;
    let question = sqlx::query_scalar(question);
    let question = match at {
        Some(at) => question.bind(at),
        None => question,
    };
    question.fetch_one(&mut clock).await
}

/// Every run in this file whose agent may still work, the oldest first.
pub async fn not_stopped(file: &Path) -> Result<Vec<NotStopped>> {
    type Row = (String, String, i64, String, Option<String>, Option<String>);
    let mut data = there(file).connect().await?;
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT w.space, w.phase, w.generation, p.name, coalesce(t.title, j.name), o.plugin
        FROM workers w JOIN phases p ON p.space=w.space AND p.id=w.phase
        LEFT JOIN tasks t ON t.space=p.space AND t.id=p.task
        LEFT JOIN projects j ON j.space=p.space AND j.id=p.project
        LEFT JOIN plugin_runs o USING(space,phase,generation)
        WHERE w.stopped=0 ORDER BY w.rowid",
    )
    .fetch_all(&mut data)
    .await?;
    data.close().await?;
    let run = |(space, phase, generation, name, of, plugin)| NotStopped {
        worker: Worker {
            space,
            phase,
            generation,
        },
        phase: name,
        of,
        plugin,
    };
    Ok(rows.into_iter().map(run).collect())
}

/// A run in this data.
pub struct RunThere {
    pub worker: Worker,
    /// The data says that its folder was moved aside, as it was.
    pub kept: bool,
    /// The data says what became of the edits that it had not saved.
    pub settled: bool,
    /// They are in Git, and its task shows them.
    pub saved: bool,
}

/// Every run in this file, the oldest first.
pub async fn runs_there(file: &Path) -> Result<Vec<RunThere>> {
    let mut data = there(file).connect().await?;
    // A copy of an older version can be from before folders were kept.
    let knows: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type='table' AND name='kept')",
    )
    .fetch_one(&mut data)
    .await?;
    let sql = match knows {
        true => {
            "SELECT w.space, w.phase, w.generation, EXISTS (SELECT 1 FROM kept k WHERE
                k.space=w.space AND k.phase=w.phase AND k.generation=w.generation),
                r.aside_files IS NOT NULL, r.aside_ref IS NOT NULL
            FROM workers w LEFT JOIN runs r USING (space,phase,generation) ORDER BY w.rowid"
        }
        false => {
            "SELECT w.space, w.phase, w.generation, 0, r.aside_files IS NOT NULL,
                r.aside_ref IS NOT NULL
            FROM workers w LEFT JOIN runs r USING (space,phase,generation) ORDER BY w.rowid"
        }
    };
    type Row = (String, String, i64, bool, bool, bool);
    let rows: Vec<Row> = sqlx::query_as(sql).fetch_all(&mut data).await?;
    data.close().await?;
    let run = |(space, phase, generation, kept, settled, saved)| RunThere {
        worker: Worker {
            space,
            phase,
            generation,
        },
        kept,
        settled,
        saved,
    };
    Ok(rows.into_iter().map(run).collect())
}

/// Writes everything in this file into a new one, also what SQLite keeps beside it so far, and
/// reads the new one to see that it is whole. It needs nothing beside it.
pub async fn copy_data(file: &Path, to: &Path) -> Result<()> {
    let name = to.to_str().ok_or_else(|| {
        Error::Configuration(format!("{} is no name for a database", to.display()).into())
    })?;
    let mut data = there(file).connect().await?;
    sqlx::query("VACUUM INTO ?")
        .bind(name)
        .execute(&mut data)
        .await?;
    let number: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&mut data)
        .await?;
    data.close().await?;

    let mut copy = there(to).read_only(true).connect().await?;
    let found: String = sqlx::query_scalar("PRAGMA integrity_check(1)")
        .fetch_one(&mut copy)
        .await?;
    let copied: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&mut copy)
        .await?;
    copy.close().await?;
    if found != "ok" || copied != number {
        let why = format!("The copy of the database is not whole: {found}");
        return Err(Error::Configuration(why.into()));
    }
    Ok(())
}

/// Something that the owner allowed once, and that then acts without another tap of theirs.
struct Allowed {
    table: &'static str,
    /// What ending it needs. A copy of an older version can be from before one of them.
    columns: &'static [&'static str],
    ends: &'static str,
}

/// All of them. Whoever adds a table or a column with such a yes adds it here too, or going back brings
/// it back after the owner took it away. The end is the one that the owner's own tap has, so the older
/// Orchard knows it.
const ALLOWED: [Allowed; 27] = [
    Allowed {
        table: "task_limits",
        columns: &["changed", "revision"],
        ends: "UPDATE task_limits SET changed='An older copy was restored.', revision=lower(hex(randomblob(16)))",
    },
    // Before the accounts, which would end it for another reason.
    Allowed {
        table: "limit_choices",
        columns: &["ended"],
        ends: "UPDATE limit_choices SET ended='taken_back' WHERE ended IS NULL",
    },
    Allowed {
        table: "review_rights",
        columns: &["ended"],
        ends: "UPDATE review_rights SET ended=CAST(unixepoch('subsec')*1000 AS INTEGER) WHERE ended IS NULL",
    },
    // With its tries, and with an answer that lets a phase go on.
    Allowed {
        table: "beforehand",
        columns: &["ended"],
        ends: "UPDATE beforehand SET ended='taken_back' WHERE ended IS NULL",
    },
    Allowed {
        table: "interrupts",
        columns: &["started", "ended"],
        ends: "UPDATE interrupts SET ended='gone_back' WHERE started IS NULL AND ended IS NULL",
    },
    Allowed {
        table: "link_access",
        columns: &[],
        ends: "DELETE FROM link_access",
    },
    Allowed {
        table: "earlier_publications",
        columns: &[],
        ends: "DELETE FROM earlier_publications",
    },
    // Also those that open something new. What one of them began needs that it still counts.
    Allowed {
        table: "action_rules",
        columns: &["ended_by", "ended_at"],
        ends: "UPDATE action_rules SET ended_by='Orchard',
            ended_at=CAST(unixepoch('subsec')*1000 AS INTEGER) WHERE ended_at IS NULL",
    },
    // What was moved since is only in the newer data. No look from before may count as one after the end,
    // also if the clock was set back since that look. The same for one that ended like that before.
    Allowed {
        table: "rollouts",
        columns: &["ended", "ended_by", "ended_at"],
        ends: "UPDATE rollouts SET ended='over', ended_by='Orchard',
            ended_at=max(CAST(unixepoch('subsec')*1000 AS INTEGER),asked_at)
            WHERE ended IS NULL OR (ended='over' AND ended_by='Orchard')",
    },
    Allowed {
        table: "logs_go_to",
        columns: &["ended_by", "ended_at"],
        ends: "UPDATE logs_go_to SET ended_by='Orchard',
            ended_at=CAST(unixepoch('subsec')*1000 AS INTEGER) WHERE ended_at IS NULL",
    },
    // It can have a rule in it, and that would count again with the next yes to the artifact type.
    Allowed {
        table: "kind_overrides",
        columns: &["ended_by", "ended_at"],
        ends: "UPDATE kind_overrides SET ended_by='Orchard',
            ended_at=CAST(unixepoch('subsec')*1000 AS INTEGER) WHERE ended_at IS NULL",
    },
    Allowed {
        table: "kind_yes",
        columns: &["ended_by", "ended_at"],
        ends: "UPDATE kind_yes SET ended_by='Orchard',
            ended_at=CAST(unixepoch('subsec')*1000 AS INTEGER) WHERE ended_at IS NULL",
    },
    Allowed {
        table: "news_people",
        columns: &[],
        ends: "DELETE FROM news_people",
    },
    Allowed {
        table: "who_accepts",
        columns: &["ended_by", "ended_at"],
        ends: "UPDATE who_accepts SET ended_by='Orchard',
            ended_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE ended_at IS NULL",
    },
    Allowed {
        table: "projects",
        columns: &["lead_starts_itself"],
        ends: "UPDATE projects SET lead_starts_itself=0 WHERE lead_starts_itself=1",
    },
    Allowed {
        table: "accounts",
        columns: &["balanced"],
        ends: "UPDATE accounts SET balanced=0 WHERE balanced=1",
    },
    // One that is used up stays so.
    Allowed {
        table: "accounts",
        columns: &["budget"],
        ends: "UPDATE accounts SET budget='not_set' WHERE budget IN ('no_limit','left')",
    },
    Allowed {
        table: "plugins",
        columns: &["agreed", "agreed_at"],
        ends: "UPDATE plugins SET agreed=NULL, agreed_at=NULL WHERE agreed IS NOT NULL",
    },
    // What they accepted about its risk ends when they confirm it again.
    Allowed {
        table: "plugin_accounts",
        columns: &["holds"],
        ends: "UPDATE plugin_accounts SET holds=0 WHERE holds=1",
    },
    // Each start of Orchard gives those that count a new token.
    Allowed {
        table: "readers",
        columns: &["ended_by", "ended_at"],
        ends: "UPDATE readers SET ended_by='Orchard',
            ended_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE ended_at IS NULL",
    },
    // The owner can have changed what these run. They start with Orchard.
    Allowed {
        table: "checks",
        columns: &["state"],
        ends: "UPDATE checks SET state='cancelled', output='' WHERE state IN ('waiting','running')",
    },
    // It goes on once by itself, also where the older Orchard looks at nothing else.
    Allowed {
        table: "sendings",
        columns: &["allowed_by", "rule_ended"],
        ends: "UPDATE sendings SET rule_ended=1 WHERE allowed_by IS NOT NULL
            AND state IN ('half','sending')",
    },
    // A draft before the yes to the work. It can be open already, and this copy knows nothing of it.
    Allowed {
        table: "draft_rights",
        columns: &["ended_by", "ended_at"],
        ends: "UPDATE draft_rights SET ended_by='Orchard',
            ended_at=CAST(unixepoch('subsec')*1000 AS INTEGER) WHERE ended_at IS NULL",
    },
    Allowed {
        table: "sendings",
        columns: &["by_design", "rule_ended"],
        ends: "UPDATE sendings SET rule_ended=1 WHERE by_design IS NOT NULL
            AND state IN ('half','sending')",
    },
    // Something else can be there since, and this copy never read it.
    Allowed {
        table: "draft_yeses",
        columns: &["ended"],
        ends: "UPDATE draft_yeses SET ended='older_copy' WHERE ended IS NULL",
    },
    Allowed {
        table: "merge_yes",
        columns: &["ended"],
        ends: "UPDATE merge_yes SET ended='older_copy' WHERE ended IS NULL",
    },
    // Later runs of the newer data went on in them, and nobody can take that out again.
    Allowed {
        table: "conversations",
        columns: &["state"],
        ends: "UPDATE conversations SET state='leaves' WHERE state='kept'",
    },
];

/// Ends everything in this copy that would act by itself because the owner allowed it once. What became
/// of it after the copy was made is only in the newer data: it can be used up, or the owner took it back.
/// All of it or nothing.
///
/// `newer` is that data. It also says which accepted work the owner still wants.
pub async fn end_what_was_allowed(file: &Path, newer: &Path) -> Result<()> {
    // Nobody may be able to read it any more, and that is a reason to go back.
    let newer = accepted_in(newer).await.unwrap_or_default();
    let mut copy = there(file).connect().await?;
    let mut tx = copy.begin().await?;
    for one in &ALLOWED {
        let has: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info(?)")
            .bind(one.table)
            .fetch_all(&mut *tx)
            .await?;
        let is_there = |column: &&str| has.iter().any(|name| name == column);
        if !has.is_empty() && one.columns.iter().all(is_there) {
            sqlx::query(one.ends).execute(&mut *tx).await?;
        }
    }
    open_again(&mut tx, &newer).await?;
    tx.commit().await?;
    copy.close().await
}

/// A result that the owner accepted, and whose branch belongs into their repository.
struct Accepted {
    space: String,
    result: String,
    files: String,
    decided_at: String,
    phase: String,
    task: String,
    position: i64,
    arrived: bool,
    /// The task is dropped, its project is put away, or its design left this change out. Then Orchard adds
    /// nothing.
    rests: bool,
}

impl Accepted {
    /// Whether this is the same yes in other data. Data that went back gives the same names again to
    /// other work.
    fn is(&self, other: &Self) -> bool {
        let of =
            |one: &Self| [&one.space, &one.result, &one.files, &one.decided_at].map(String::clone);
        of(self) == of(other)
    }
}

async fn accepted_in(file: &Path) -> Result<Vec<Accepted>> {
    let mut data = there(file).connect().await?;
    let all = accepted(&mut data).await?;
    data.close().await?;
    Ok(all)
}

async fn accepted(data: &mut SqliteConnection) -> Result<Vec<Accepted>> {
    // No project could be put away before there was this view.
    let can_be_away: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name='archived_projects')",
    )
    .fetch_one(&mut *data)
    .await?;
    let away = match can_be_away {
        true => {
            "EXISTS (SELECT 1 FROM archived_projects j WHERE j.space=p.space AND j.project=p.project)"
        }
        false => "0",
    };
    // Nor could a design leave a change out before there was this column.
    let can_be_out: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pragma_table_info('lines') WHERE name='out_by')
            AND EXISTS (SELECT 1 FROM pragma_table_info('phases') WHERE name='line')",
    )
    .fetch_one(&mut *data)
    .await?;
    let out = match can_be_out {
        true => {
            "EXISTS (SELECT 1 FROM lines l WHERE l.space=p.space AND l.id=p.line
                AND l.out_by IS NOT NULL)"
        }
        false => "0",
    };
    let sql = format!(
        "SELECT r.space, r.id AS result, r.files, r.decided_at, r.phase, p.task, p.position,
            g.at IS NOT NULL AS arrived, {away} OR {out} OR EXISTS (SELECT 1 FROM drops d
                WHERE d.space=p.space AND d.task=p.task AND d.taken_up IS NULL) AS rests
        FROM results r JOIN phases p ON p.space=r.space AND p.id=r.phase
        LEFT JOIN given g ON g.space=r.space AND g.result=r.id
        WHERE r.decision='accepted' AND r.superseded=0 AND p.read_only=0"
    );
    let rows = sqlx::query(&sql).fetch_all(data).await?;
    let read = |row: &SqliteRow| {
        Ok(Accepted {
            space: row.try_get("space")?,
            result: row.try_get("result")?,
            files: row.try_get("files")?,
            decided_at: row.try_get("decided_at")?,
            phase: row.try_get("phase")?,
            task: row.try_get("task")?,
            position: row.try_get("position")?,
            arrived: row.try_get("arrived")?,
            rests: row.try_get("rests")?,
        })
    };
    rows.iter().map(read).collect()
}

/// Orchard adds accepted work to the owner's repository by itself, also long after the tap if something
/// was in the way. So work that did not arrive, and that the owner does not want any more, is opened
/// again here as [`crate::Store::reopen`] does it. Only to ask for the same yes once more would leave
/// the phases after it accepted, and those looked at the old work.
async fn open_again(tx: &mut SqliteConnection, newer: &[Accepted]) -> Result<()> {
    // The copy can be from before a task had more than one change, and then all of its steps are of one.
    let has_lines: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pragma_table_info('phases') WHERE name='line')",
    )
    .fetch_one(&mut *tx)
    .await?;
    let same_line = match has_lines {
        true => "AND line IS (SELECT o.line FROM phases o WHERE o.space=?1 AND o.id=?4)",
        false => "AND ?4=?4",
    };
    for owed in accepted(tx).await? {
        // What rested already when the copy was made still needs a tap before anything arrives.
        let is_wanted = |now: &Accepted| now.is(&owed) && (owed.rests || !now.rests);
        if owed.arrived || newer.iter().any(is_wanted) {
            continue;
        }
        let Accepted {
            space,
            phase,
            task,
            position,
            ..
        } = owed;
        for sql in [
            "UPDATE results SET superseded=1 WHERE space=?1 AND phase IN
                (SELECT id FROM phases WHERE space=?1 AND task=?2 AND position>=?3",
            "UPDATE requests SET state='closed' WHERE space=?1 AND state='open' AND phase IN
                (SELECT id FROM phases WHERE space=?1 AND task=?2 AND position>?3",
            "UPDATE phases SET redo_after=(SELECT coalesce(max(w.generation),0) FROM workers w
                    WHERE w.space=phases.space AND w.phase=phases.id)
                WHERE (space=?1 AND task=?2 AND position>?3",
        ] {
            sqlx::query(&format!("{sql} {same_line})"))
                .bind(&space)
                .bind(&task)
                .bind(position)
                .bind(&phase)
                .execute(&mut *tx)
                .await?;
        }
        for sql in [
            "UPDATE plans SET done=NULL WHERE space=? AND task=? AND done IS NOT NULL",
            "UPDATE initiatives SET version=version+1, confirmed=NULL, confirmed_by=NULL,
                opened_again=CAST(unixepoch('subsec')*1000 AS INTEGER)
            WHERE (space,id) IN (SELECT space, initiative FROM members WHERE space=? AND task=?)
            AND confirmed IS NOT NULL",
        ] {
            sqlx::query(sql)
                .bind(&space)
                .bind(&task)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query(
            "UPDATE runs SET detail=?1 WHERE space=?2 AND phase=?3 AND generation=(SELECT
                max(generation) FROM runs WHERE space=?2 AND phase=?3)",
        )
        .bind(OPENED_AGAIN)
        .bind(&space)
        .bind(&phase)
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

const OPENED_AGAIN: &str = "You accepted this work, and Orchard had not added its branch to your \
    repository yet. Since then you opened it again, dropped the task, put the project away or left \
    this change out, or nobody can tell. So this phase is open again, with the phases after it.";

/// Changes nothing about how the file is kept.
fn there(file: &Path) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(file)
        .busy_timeout(FOR_OTHERS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;

    /// One row of each, and what says that it still counts.
    const COUNTS: [(&str, &str); 26] = [
        (
            "INSERT INTO review_rights(space,task,publication,builder,revision,pause,starts_with,draft,kind_yes,reviewers,since,starts,rounds,answer,owner,at)
            VALUES ('s','t',1,'p',1,0,1,1,1,'[\"writer\"]',0,1,1,0,'owner',1)",
            "SELECT count(*) FROM review_rights WHERE ended IS NULL",
        ),
        (
            "INSERT INTO task_limits(space,task,workflow) VALUES ('s','t','[]')",
            "SELECT count(*) FROM task_limits WHERE changed IS NULL",
        ),
        (
            "INSERT INTO link_access(space,link,action,scope,owner,at) VALUES ('s','l','change','was','owner',1)",
            "SELECT count(*) FROM link_access",
        ),
        (
            "INSERT INTO earlier_publications(space,link,through,kind_number) VALUES ('s','l',1,1)",
            "SELECT count(*) FROM earlier_publications",
        ),
        // Its accounts have nothing that could end, so nothing else ends it.
        (
            "INSERT INTO limit_choices(space,account,step,onto,at,by)
            VALUES ('s','none','reset','none',1,'Drew')",
            "SELECT count(*) FROM limit_choices WHERE ended IS NULL",
        ),
        (
            "INSERT INTO beforehand(space,task,at,by,account,publication,revision,plan)
            VALUES ('s','t',1,'Drew','a',1,1,0)",
            "SELECT count(*) FROM beforehand WHERE ended IS NULL",
        ),
        (
            "INSERT INTO interrupts(space,phase,generation,message,by) VALUES ('s','x',1,1,'Drew')",
            "SELECT count(*) FROM interrupts WHERE ended IS NULL",
        ),
        (
            "INSERT INTO action_rules(space,project,number,kind,action,who,choice,says,digest,set_by,
                set_at)
            VALUES ('s','p',1,'k','merge','by_itself','{}','','','Drew',1)",
            "SELECT count(*) FROM action_rules WHERE ended_at IS NULL",
        ),
        (
            "INSERT INTO rollouts(space,id,task,publication,newest,artifact,numbers,schedule,says,
                digest,set_by,set_at,share,since,read_to,asked_at)
            VALUES ('s','o','t',1,1,'f','[]','','','','Drew',1,10,1,1,1)",
            "SELECT count(*) FROM rollouts WHERE ended IS NULL",
        ),
        (
            "INSERT INTO logs_go_to(space,project,artifact,provider,at,by)
            VALUES ('s','p','l','codex',1,'owner')",
            "SELECT count(*) FROM logs_go_to WHERE ended_at IS NULL",
        ),
        (
            "INSERT INTO kind_overrides(space,kind,number,text,files,set_by,set_at)
            VALUES ('s','k',1,'{}','','Drew',1)",
            "SELECT count(*) FROM kind_overrides WHERE ended_at IS NULL",
        ),
        (
            "INSERT INTO kind_yes(space,kind,digest,files,at,by) VALUES ('s','k','','{}',1,'Drew')",
            "SELECT count(*) FROM kind_yes WHERE ended_at IS NULL",
        ),
        (
            "INSERT INTO news_people(space,kind,person,name,everyone,since)
            VALUES ('s','k','','',1,0)",
            "SELECT count(*) FROM news_people",
        ),
        (
            "INSERT INTO who_accepts(space,project,number,workflow,snapshot,phases,set_by)
            VALUES ('s','p',1,'w','{}','[]','Drew')",
            "SELECT count(*) FROM who_accepts WHERE ended_at IS NULL",
        ),
        (
            "INSERT INTO projects(space,id,name,repo,git,base,checks,lead_account,lead_starts_itself)
            VALUES ('s','p','','','','','[]','a',1)",
            "SELECT count(*) FROM projects WHERE lead_starts_itself=1",
        ),
        (
            "INSERT INTO accounts(space,id,name,kind,balanced) VALUES ('s','a','','codex',1)",
            "SELECT count(*) FROM accounts WHERE balanced=1",
        ),
        (
            "INSERT INTO accounts(space,id,name,kind,budget) VALUES ('s','b','','codex','no_limit')",
            "SELECT count(*) FROM accounts WHERE budget IN ('no_limit','left')",
        ),
        (
            "INSERT INTO plugins(space,id,folder,name,agreed,agreed_at)
            VALUES ('s','g','/g','','{}','then')",
            "SELECT count(*) FROM plugins WHERE agreed IS NOT NULL",
        ),
        (
            "INSERT INTO plugin_accounts(space,account,plugin,theirs,pays,reach,shown)
            VALUES ('s','a','g','x','','','')",
            "SELECT count(*) FROM plugin_accounts WHERE holds=1",
        ),
        (
            "INSERT INTO readers(space,id,name,token,sees,allowed_by)
            VALUES ('s','r','notes',hex(randomblob(32)),'every_project','Drew')",
            "SELECT count(*) FROM readers WHERE ended_at IS NULL",
        ),
        (
            "INSERT INTO checks(space,project,files,name) VALUES ('s','p','c','tests')",
            "SELECT count(*) FROM checks WHERE state IN ('waiting','running')",
        ),
        (
            "INSERT INTO sendings(space,id,task,result,kind,host,repository,public,base,branch,parent,
                files,author,title,text,credit,at,sent_by,commit_id,state,line,allowed_by)
            VALUES ('s','w','t','r','github','','',0,'','','','','','','','',1,'owner','','half','t-1',1)",
            "SELECT count(*) FROM sendings WHERE rule_ended=0 AND allowed_by IS NOT NULL",
        ),
        (
            "INSERT INTO sendings(space,id,task,result,kind,host,repository,public,base,branch,parent,
                files,author,title,text,credit,at,sent_by,commit_id,state,line,by_design)
            VALUES ('s','d','u','r','github','','',0,'','','','','','','','',1,'owner','','half','u-1',1)",
            "SELECT count(*) FROM sendings WHERE rule_ended=0 AND by_design IS NOT NULL",
        ),
        (
            "INSERT INTO draft_rights(space,task,publication,revision,pause,kind,digest,binds,says,
                set_by,set_at)
            VALUES ('s','t',1,1,0,'k','','{}','','Drew',1)",
            "SELECT count(*) FROM draft_rights WHERE ended_at IS NULL",
        ),
        (
            "INSERT INTO draft_yeses(space,artifact,version,again,by,who,names,at)
            VALUES ('s','a','v',0,'owner','Drew','[]',1)",
            "SELECT count(*) FROM draft_yeses WHERE ended IS NULL",
        ),
        (
            "INSERT INTO merge_yes(space,task,sending,artifact,result,design,head,base,difference,
                evidence,terms,comparison,who,at)
            VALUES ('s','t','w','a','r',1,'head','main','files','checked','squash','{}','owner',1)",
            "SELECT count(*) FROM merge_yes WHERE ended IS NULL",
        ),
    ];

    #[tokio::test]
    async fn an_existing_draft_yes_never_becomes_a_merge_confirmation() -> Result<()> {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("orchard.db");
        Store::open(&file).await?.close().await;
        let mut data = there(&file).foreign_keys(false).connect().await?;
        sqlx::raw_sql(
            "DROP TRIGGER IF EXISTS merge_yes_left_queue;
            DROP TRIGGER IF EXISTS merge_yes_reopened;
            DROP TRIGGER IF EXISTS merge_yes_new_design;
            DROP TRIGGER IF EXISTS merge_yes_dropped;
            DROP TRIGGER IF EXISTS merge_yes_new_sending;
            DROP TRIGGER IF EXISTS merge_yes_new_head;
            DROP TABLE IF EXISTS merge_yes;
            INSERT INTO draft_yeses(space,artifact,version,again,by,who,names,at)
            VALUES ('s','a','v',0,'owner','owner','[]',1);
            PRAGMA user_version=98;",
        )
        .execute(&mut data)
        .await?;
        data.close().await?;
        let store = Store::open(&file).await?;
        let counts: (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM draft_yeses), (SELECT count(*) FROM merge_yes)",
        )
        .fetch_one(&store.0)
        .await?;
        assert_eq!(counts, (1, 0));
        Ok(())
    }

    #[tokio::test]
    async fn a_merge_confirmation_is_for_one_sending_and_ends_when_work_reopens() -> Result<()> {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("orchard.db");
        Store::open(&file).await?.close().await;
        let mut db = there(&file).foreign_keys(false).connect().await?;
        let add =
            "INSERT INTO merge_yes(space,task,sending,artifact,result,design,head,base,difference,
            evidence,terms,comparison,who,at)
            VALUES ('s','t',?1,?2,?3,1,'head','main','files','checked','squash','{}','owner',1)";
        for (sent, artifact, result, fits) in [
            ("one", "a", "r1", true),
            ("two", "a", "r2", false),
            ("one", "b", "r1", false),
            ("two", "b", "r2", true),
        ] {
            let kept = sqlx::query(add)
                .bind(sent)
                .bind(artifact)
                .bind(result)
                .execute(&mut db)
                .await;
            assert_eq!(kept.is_ok(), fits, "{sent} {artifact} {kept:?}");
        }
        let open = "SELECT sending FROM merge_yes WHERE ended IS NULL ORDER BY sending";
        let current = sqlx::query_scalar::<_, String>(open)
            .fetch_all(&mut db)
            .await?;
        assert_eq!(current, ["one", "two"]);
        sqlx::raw_sql(
            "INSERT INTO results(space,id,phase,generation,save,files,publication,summary,gaps)
            VALUES ('s','r1','p',1,1,'files',1,'','[]');
            UPDATE results SET superseded=1 WHERE id='r1';",
        )
        .execute(&mut db)
        .await?;
        let current = sqlx::query_scalar::<_, String>(open)
            .fetch_all(&mut db)
            .await?;
        assert_eq!(current, ["two"]);
        sqlx::query(
            "INSERT INTO publications(space,task,number,revision,by)
            VALUES ('s','t',2,2,'owner')",
        )
        .execute(&mut db)
        .await?;
        assert!(
            sqlx::query_scalar::<_, String>(open)
                .fetch_all(&mut db)
                .await?
                .is_empty()
        );
        Ok(())
    }

    async fn counting(data: &mut SqliteConnection) -> Vec<(&'static str, i64)> {
        let mut all = vec![];
        for (_, counts) in COUNTS {
            let found = sqlx::query_scalar(counts).fetch_one(&mut *data).await;
            all.push((counts, found.unwrap()));
        }
        all
    }

    #[tokio::test]
    async fn nothing_that_the_owner_allowed_once_counts_in_a_copy() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("orchard.db");
        Store::open(&file).await.unwrap().0.close().await;
        // Each row stands for itself here.
        let mut data = there(&file).foreign_keys(false).connect().await.unwrap();
        let yes =
            "INSERT INTO publications(space,task,number,revision,by) VALUES ('s','t',1,1,'Drew')";
        for one in [yes, LINES].into_iter().chain(COUNTS.map(|(one, _)| one)) {
            sqlx::query(one).execute(&mut data).await.unwrap();
        }
        // A budget that is used up is no yes.
        let spent =
            "INSERT INTO accounts(space,id,name,kind,budget) VALUES ('s','c','','codex','spent')";
        sqlx::query(spent).execute(&mut data).await.unwrap();
        assert!(
            counting(&mut data)
                .await
                .iter()
                .all(|(_, count)| *count == 1)
        );

        end_what_was_allowed(&file, &dir.path().join("none"))
            .await
            .unwrap();
        let left = counting(&mut data).await;
        assert!(left.iter().all(|(_, count)| *count == 0), "{left:?}");
        let budgets = "SELECT budget FROM accounts ORDER BY id";
        let budgets: Vec<String> = sqlx::query_scalar(budgets)
            .fetch_all(&mut data)
            .await
            .unwrap();
        assert_eq!(budgets, ["not_set", "not_set", "spent"]);
    }

    /// The task `t` has a second change, which has nothing to do with the first one.
    const LINES: &str = "INSERT INTO lines(space,id,task,number)
        VALUES ('s','t-1','t',1), ('s','t-2','t',2), ('s','u-1','u',1)";
    /// A look since the first time counts as none after the second one.
    #[tokio::test]
    async fn going_back_once_more_moves_the_end_of_a_right_after_every_look() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("orchard.db");
        Store::open(&file).await.unwrap().0.close().await;
        let mut data = there(&file).foreign_keys(false).connect().await.unwrap();
        for (id, ended, by) in [("a", "over", "Orchard"), ("b", "left", "Drew")] {
            let right =
                "INSERT INTO rollouts(space,id,task,publication,newest,artifact,numbers,schedule,
                    says,digest,set_by,set_at,share,since,read_to,asked_at,ended,ended_by,ended_at)
                VALUES ('s',?1,'t',1,1,'f','[]','','','','Drew',1,10,1,1,3,?2,?3,2)";
            let right = sqlx::query(right).bind(id).bind(ended).bind(by);
            right.execute(&mut data).await.unwrap();
        }
        end_what_was_allowed(&file, &dir.path().join("none"))
            .await
            .unwrap();
        let looked = "SELECT id FROM rollouts WHERE asked_at>ended_at";
        let looked: Vec<String> = sqlx::query_scalar(looked)
            .fetch_all(&mut data)
            .await
            .unwrap();
        assert_eq!(looked, ["b"]);
    }

    const PHASES: &str = "INSERT INTO phases(space,id,project,task,position,name,purpose,proof,
            read_only,skills,line)
        VALUES ('s','x','p','t',1,'','','',1,'[]','t-1'), ('s','i','p','t',2,'','','',0,'[]','t-1'),
            ('s','v','p','t',3,'','','',1,'[]','t-1'), ('s','o','p','u',1,'','','',0,'[]','u-1'),
            ('s','w','p','t',4,'','','',1,'[]','t-2')";

    /// A task whose work did not arrive, with a phase before and one after it, and a task whose work did.
    const ACCEPTED: [&str; 10] = [
        LINES,
        PHASES,
        "INSERT INTO workers(space,phase,generation,state,automatic,own_logins)
        VALUES ('s','x',1,'fenced',0,0), ('s','i',1,'fenced',0,0), ('s','v',4,'fenced',0,0)",
        "INSERT INTO runs(space,phase,generation,account,publication,base) VALUES ('s','i',1,'a',1,'')",
        "INSERT INTO results(space,id,phase,generation,save,files,publication,summary,gaps,decision,
            decided_by,decided_at)
        SELECT 's', 'r'||id, id, 1, 1, '', 1, '', '[]', 'accepted', 'Drew', 'then' FROM phases",
        "INSERT INTO given(space,result,branch,at) VALUES ('s','ro','b','then'), ('s','ri','b',NULL)",
        "INSERT INTO requests(space,id,task,phase,generation,publication,kind,blocking,content,with_lead)
        SELECT 's', 'q'||id, 't', id, 1, 1, '', 1, '', 0 FROM phases WHERE id IN ('x','v')",
        "INSERT INTO plans(space,task,done) VALUES ('s','t',1), ('s','u',1)",
        "INSERT INTO initiatives(space,id,project,name,goal,reached_when,confirmed,confirmed_by)
        VALUES ('s','m','p','','','',1,'Drew'), ('s','n','p','','','',1,'Drew')",
        "INSERT INTO members(space,task,project,initiative) VALUES ('s','t','p','m'), ('s','u','p','n')",
    ];

    /// What still holds: the results, the open questions, what is done, the initiatives, what counts again
    /// from a later run on, and whether the owner reads why.
    const HOLDS: &str = "SELECT (SELECT group_concat(id,' ' ORDER BY id) FROM results WHERE superseded=0)
        ||'|'||(SELECT group_concat(id,' ' ORDER BY id) FROM requests WHERE state='open')
        ||'|'||(SELECT group_concat(task,' ' ORDER BY task) FROM plans WHERE done IS NOT NULL)
        ||'|'||(SELECT group_concat(id,' ' ORDER BY id) FROM initiatives WHERE confirmed IS NOT NULL)
        ||'|'||(SELECT coalesce(group_concat(id||redo_after,' ' ORDER BY id),'') FROM phases WHERE redo_after>0)
        ||'|'||(SELECT count(*) FROM runs WHERE detail<>'')";

    #[tokio::test]
    async fn work_that_did_not_arrive_is_open_again_unless_the_newer_data_still_wants_it() {
        let holds = "ri ro rv rw rx|qv qx|t u|m n||0";
        let opened = "ro rw rx|qx|u|n|v4|1";
        // Before a task had several changes, all of its steps were of one.
        let of_one = "ro rx|qx|u|n|v4|1";
        let no_lines = [
            "PRAGMA legacy_alter_table=ON",
            "ALTER TABLE phases RENAME COLUMN line TO of_later",
            // Its triggers asked for no change either.
            "DROP TRIGGER draft_yes_sent_back",
            "DROP TRIGGER access_accepted",
            "DROP TRIGGER access_skipped",
            "DROP TRIGGER access_done",
        ];
        let pause = "INSERT INTO pauses(number,space,project,at,by) VALUES (1,'s','p',1,'Drew')";
        let away = "INSERT INTO archives(pause) VALUES (1)";
        let dropped = "INSERT INTO drops(space,task,at,by,note) VALUES ('s','t',1,'Drew','')";
        let taken_up = "UPDATE drops SET taken_up=2, taken_up_by='Drew'";
        // Another version of the design has no such change any more.
        let left_out = "UPDATE lines SET out_by=2 WHERE id=(SELECT line FROM phases WHERE id='i')";
        let reopened = "UPDATE results SET superseded=1 WHERE id='ri'";
        for (before, since, left) in [
            (vec![], vec![], holds),
            (vec![], vec![pause], holds),
            (vec![], vec![dropped, taken_up], holds),
            (vec![], vec![reopened], opened),
            (vec![], vec![dropped], opened),
            (vec![], vec![pause, away], opened),
            (vec![], vec![left_out], opened),
            // It rested already, so nothing arrives before another tap.
            (vec![dropped], vec![], holds),
            (vec![pause, away], vec![], holds),
            (vec![left_out], vec![], holds),
            (vec![dropped], vec![reopened], opened),
            // This data went back once, and there the same name is for other work.
            (
                vec![],
                vec!["UPDATE results SET files='other' WHERE id='ri'"],
                opened,
            ),
            (
                vec![],
                vec!["UPDATE results SET decided_at='later' WHERE id='ri'"],
                opened,
            ),
            (vec![], vec!["DROP TABLE drops"], opened),
            // From before a project could be put away.
            (vec!["DROP VIEW archived_projects"], vec![], holds),
            (no_lines.to_vec(), vec![], holds),
            (no_lines.to_vec(), vec![reopened], of_one),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let [copy, newer] = ["copy", "newer"].map(|name| dir.path().join(name));
            for (file, more) in [(&copy, &vec![]), (&newer, &since)] {
                Store::open(file).await.unwrap().0.close().await;
                let mut data = there(file).foreign_keys(false).connect().await.unwrap();
                // Each row stands for itself here too.
                let rule = "DROP TRIGGER a_question_is_about_a_yes";
                sqlx::query(rule).execute(&mut data).await.unwrap();
                for sql in ACCEPTED.iter().chain(&before).chain(more) {
                    sqlx::query(sql).execute(&mut data).await.unwrap();
                }
                data.close().await.unwrap();
            }
            end_what_was_allowed(&copy, &newer).await.unwrap();
            let mut data = there(&copy).connect().await.unwrap();
            let now: String = sqlx::query_scalar(HOLDS)
                .fetch_one(&mut data)
                .await
                .unwrap();
            assert_eq!(now, left, "{before:?} {since:?}");
        }
    }

    /// An older copy can be from before one of them. In data of today a name that is wrong would end
    /// nothing, and nobody would hear of it.
    #[tokio::test]
    async fn everything_that_ends_is_there_today() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("orchard.db");
        Store::open(&file).await.unwrap().0.close().await;
        let mut data = there(&file).connect().await.unwrap();
        for Allowed { table, columns, .. } in ALLOWED {
            let has: Vec<String> = sqlx::query_scalar("SELECT name FROM pragma_table_info(?)")
                .bind(table)
                .fetch_all(&mut data)
                .await
                .unwrap();
            assert!(!has.is_empty(), "{table}");
            for column in columns {
                assert!(has.iter().any(|name| name == column), "{table}.{column}");
            }
        }
    }
}
