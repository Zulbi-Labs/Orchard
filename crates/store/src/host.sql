-- What only the Host needs, beside the tables in schema.sql.

-- One tool call of a run, and what it made. The Host names the call first. The triggers below
-- then write down what the call made, in the transaction that makes it, so a receipt exists
-- exactly if the change does. A run has one call at a time, so the unfinished one is the one
-- that makes something. `extra` is what the Host adds to the answer, as JSON.
CREATE TABLE IF NOT EXISTS calls (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    call TEXT NOT NULL CHECK (call <> ''),
    tool TEXT NOT NULL,
    extra TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(extra)),
    save INTEGER,
    result TEXT,
    request TEXT,
    feedback TEXT,
    PRIMARY KEY (space, phase, generation, call),
    FOREIGN KEY (space, phase, generation) REFERENCES workers (space, phase, generation),
    FOREIGN KEY (space, phase, save) REFERENCES saves (space, phase, number),
    FOREIGN KEY (space, result) REFERENCES results (space, id),
    FOREIGN KEY (space, request) REFERENCES requests (space, id)
) STRICT;

CREATE TRIGGER IF NOT EXISTS calls_save AFTER INSERT ON saves BEGIN
    UPDATE calls SET save=new.number WHERE space=new.space AND phase=new.phase
        AND generation=new.generation AND save IS NULL AND request IS NULL AND feedback IS NULL
        AND tool IN ('save_progress','request_help','finish_phase','finish','wait_for');
END;

-- Evidence belongs to a save, so its receipt names that one.
CREATE TRIGGER IF NOT EXISTS calls_evidence AFTER INSERT ON evidence BEGIN
    UPDATE calls SET save=new.save WHERE space=new.space AND phase=new.phase
        AND save IS NULL AND tool='attach_evidence'
        AND generation=(SELECT max(generation) FROM workers
            WHERE space=new.space AND phase=new.phase);
END;

CREATE TRIGGER IF NOT EXISTS calls_result AFTER INSERT ON results BEGIN
    UPDATE calls SET result=new.id WHERE space=new.space AND phase=new.phase
        AND generation=new.generation AND save=new.save AND tool='finish_phase';
END;

CREATE TRIGGER IF NOT EXISTS calls_question AFTER INSERT ON requests BEGIN
    UPDATE calls SET request=new.id WHERE space=new.space AND phase=new.phase
        AND generation=new.generation AND request IS NULL AND tool='request_help';
END;

-- The project's Lead works on questions of other phases.
CREATE VIEW IF NOT EXISTS lead_calls AS
SELECT c.*, r.id AS about FROM requests r
JOIN tasks t ON t.space=r.space AND t.id=r.task
JOIN phases p ON p.space=t.space AND p.project=t.project AND p.task IS NULL
JOIN workers w ON w.space=p.space AND w.phase=p.id AND w.state='active'
JOIN calls c ON c.space=w.space AND c.phase=w.phase AND c.generation=w.generation
WHERE c.request IS NULL AND c.tool IN ('answer_question','pass_up');

CREATE TRIGGER IF NOT EXISTS calls_answer AFTER INSERT ON answers
WHEN new.kind='interpretation' BEGIN
    UPDATE calls SET request=new.request WHERE rowid IN (SELECT c.rowid FROM calls c
        JOIN lead_calls l USING(space,phase,generation,call)
        WHERE l.space=new.space AND l.about=new.request AND l.tool='answer_question');
END;

-- Only a Lead that passes a question up writes a note on it.
CREATE TRIGGER IF NOT EXISTS calls_pass_up AFTER UPDATE OF lead_note ON requests
WHEN new.lead_note IS NOT NULL AND old.with_lead=1 AND new.with_lead=0 BEGIN
    UPDATE calls SET request=new.id WHERE rowid IN (SELECT c.rowid FROM calls c
        JOIN lead_calls l USING(space,phase,generation,call)
        WHERE l.space=new.space AND l.about=new.id AND l.tool='pass_up');
END;

-- Runs that called one of Orchard's tools, also if it was refused.
CREATE TABLE IF NOT EXISTS reached (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    PRIMARY KEY (space, phase, generation),
    FOREIGN KEY (space, phase, generation) REFERENCES workers (space, phase, generation)
) STRICT;

CREATE TABLE IF NOT EXISTS feedback (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    content TEXT NOT NULL CHECK (json_valid(content)),
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (space, id),
    FOREIGN KEY (space, phase, generation) REFERENCES workers (space, phase, generation)
) STRICT;

CREATE TRIGGER IF NOT EXISTS feedback_insert AFTER INSERT ON feedback BEGIN
    INSERT INTO changes (space, project) SELECT space, coalesce(project, '') FROM phases
        WHERE space = new.space AND id = new.phase;
END;

-- Accepted commits on their way to the owner's repository. `at` is set once the branch is there.
-- Until then `problem` says why not. `branch` is the name of it, and the owner's choice is written
-- here before git is touched. So a Host that died in between goes on with the same name.
CREATE TABLE IF NOT EXISTS given (
    space TEXT NOT NULL,
    result TEXT NOT NULL,
    branch TEXT NOT NULL,
    at TEXT,
    problem TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (space, result),
    FOREIGN KEY (space, result) REFERENCES results (space, id)
) STRICT;

-- The last accepted commit of each phase that got to the owner's repository, and the branch it is
-- on. The next one goes to the same place.
CREATE VIEW IF NOT EXISTS last_given AS
SELECT r.space, r.phase, r.files, g.branch FROM results r
JOIN given g ON g.space = r.space AND g.result = r.id
WHERE g.at IS NOT NULL AND NOT EXISTS (
    SELECT 1 FROM results n JOIN given h ON h.space = n.space AND h.result = n.id
    WHERE n.space = r.space AND n.phase = r.phase AND n.generation > r.generation
    AND h.at IS NOT NULL);

-- Processes of a worker that could not be stopped at the first try. Some are no longer in its
-- group, so only this finds them again after a restart.
CREATE TABLE IF NOT EXISTS left_running (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    process INTEGER NOT NULL,
    started TEXT NOT NULL,
    PRIMARY KEY (space, phase, generation, process, started),
    FOREIGN KEY (space, phase, generation) REFERENCES workers (space, phase, generation)
) STRICT;

-- Folders of runs that hold something no save could take. The Host moved each one aside as it
-- was, to a place that follows from the run.
CREATE TABLE IF NOT EXISTS kept (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    PRIMARY KEY (space, phase, generation),
    FOREIGN KEY (space, phase, generation) REFERENCES workers (space, phase, generation)
) STRICT;

-- Until version 76 a program of another product could start agents, a plugin. Nothing adds to the tables
-- about them any more, and they stay for what the earlier runs were.

-- Runs that a plugin looked after. One without a row is Orchard's own. `run` is the name that every
-- call to the plugin carried. `go_at` was written before the plugin was told to go, so from then on
-- its agent may run. `after` is how far its lines are in the log. `room` is there if a closed room of
-- it was about to begin, and names the start of the computer in which that was. `steered` is 1 if
-- somebody wrote to its agent in the plugin's product, and 0 if the plugin said at the end that nobody
-- did. Without a value nobody knows.
CREATE TABLE IF NOT EXISTS plugin_runs (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    plugin TEXT NOT NULL CHECK (plugin <> ''),
    run TEXT NOT NULL UNIQUE CHECK (run <> ''),
    go_at TEXT,
    after TEXT CHECK (after <> ''),
    room TEXT CHECK (room <> ''),
    steered INTEGER CHECK (steered IN (0, 1)),
    PRIMARY KEY (space, phase, generation),
    FOREIGN KEY (space, phase, generation) REFERENCES runs (space, phase, generation)
) STRICT;

CREATE TRIGGER IF NOT EXISTS plugin_runs_steered AFTER UPDATE OF steered ON plugin_runs
WHEN new.steered IS NOT old.steered BEGIN
    INSERT INTO changes (space, project, task) SELECT space, project, task
        FROM phase_owners WHERE space = new.space AND phase = new.phase;
END;

-- The models that a tool or a plugin named for a run, each once and in that order. One that answers
-- again after another one moves to the end. `answered` is 0 for
-- one that was only asked for.
CREATE TABLE IF NOT EXISTS run_models (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    model TEXT NOT NULL CHECK (model <> ''),
    answered INTEGER NOT NULL CHECK (answered IN (0, 1)),
    PRIMARY KEY (space, phase, generation, model, answered),
    FOREIGN KEY (space, phase, generation) REFERENCES runs (space, phase, generation)
) STRICT;

CREATE TRIGGER IF NOT EXISTS run_models_insert AFTER INSERT ON run_models BEGIN
    INSERT INTO changes (space, project, task) SELECT space, project, task
        FROM phase_owners WHERE space = new.space AND phase = new.phase;
END;

-- A program that starts agents, as the owner attached it. The ID belongs to the folder and the name
-- together, so another plugin never gets the sign-in that is kept under it. `agreed` is what the
-- owner saw that it is, runs and gets, as JSON. It is never started as anything else.
CREATE TABLE IF NOT EXISTS plugins (
    space TEXT NOT NULL,
    id TEXT NOT NULL CHECK (id <> ''),
    folder TEXT NOT NULL CHECK (folder <> ''),
    name TEXT NOT NULL,
    agreed TEXT,
    agreed_at TEXT CHECK ((agreed IS NULL) = (agreed_at IS NULL)),
    PRIMARY KEY (space, id),
    UNIQUE (space, folder, name)
) STRICT;

-- What the owner confirmed. `theirs` is the plugin's own ID for who is signed in, who pays and
-- where the data goes. If one of these changes it is another account. `shown` is all that the plugin
-- said about it then, as JSON, so that a change is noticed.
CREATE TABLE IF NOT EXISTS plugin_accounts (
    space TEXT NOT NULL,
    account TEXT NOT NULL,
    plugin TEXT NOT NULL,
    theirs TEXT NOT NULL CHECK (theirs <> ''),
    pays TEXT NOT NULL,
    reach TEXT NOT NULL,
    shown TEXT NOT NULL,
    confirmed_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    -- 0 once the owner took it back, until they confirm it again. The row stays, because it says whose
    -- the earlier runs are.
    holds INTEGER NOT NULL DEFAULT 1 CHECK (holds IN (0, 1)),
    PRIMARY KEY (space, account),
    UNIQUE (space, plugin, theirs),
    FOREIGN KEY (space, account) REFERENCES accounts (space, id),
    FOREIGN KEY (space, plugin) REFERENCES plugins (space, id)
) STRICT;

-- Each yes that the owner took back: to the plugin itself, or to one of its accounts. `allowed` is all
-- that they had said yes to. Nothing changes it later.
CREATE TABLE IF NOT EXISTS taken_back (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    plugin TEXT NOT NULL,
    account TEXT,
    allowed TEXT NOT NULL,
    allowed_at TEXT NOT NULL,
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    by TEXT NOT NULL,
    FOREIGN KEY (space, plugin) REFERENCES plugins (space, id),
    FOREIGN KEY (space, account) REFERENCES plugin_accounts (space, account)
) STRICT;

-- Each time the owner accepted that nobody can prove that everything of a run on this account has
-- ended, or took that back. Confirming the account again after a change takes it back too. The one
-- with the highest number holds, whatever the clock says.
CREATE TABLE IF NOT EXISTS accepted_risks (
    space TEXT NOT NULL,
    account TEXT NOT NULL,
    number INTEGER NOT NULL CHECK (number > 0),
    accepts INTEGER NOT NULL CHECK (accepts IN (0, 1)),
    at TEXT NOT NULL,
    PRIMARY KEY (space, account, number),
    FOREIGN KEY (space, account) REFERENCES plugin_accounts (space, account)
) STRICT;

-- The runs that were there when the owner took it back. For them it still counts.
CREATE TABLE IF NOT EXISTS covered_runs (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    accepted_at TEXT NOT NULL,
    PRIMARY KEY (space, phase, generation),
    FOREIGN KEY (space, phase, generation) REFERENCES runs (space, phase, generation)
) STRICT;

-- Runs whose place was given away because of that, and not because nothing was left of them. Or the owner
-- looked for the agent of just this run, and said so. Only that is still added.
CREATE TABLE IF NOT EXISTS unproven_ends (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    accepted_at TEXT NOT NULL,
    why TEXT NOT NULL,
    PRIMARY KEY (space, phase, generation),
    FOREIGN KEY (space, phase, generation) REFERENCES runs (space, phase, generation)
) STRICT;

-- Runs of a plugin whose agent may still be working. Two of one task never do that side by side.
CREATE VIEW IF NOT EXISTS unsettled AS
SELECT p.space, p.task, p.id AS phase FROM plugin_runs r
    JOIN workers w ON w.space = r.space AND w.phase = r.phase AND w.generation = r.generation
    JOIN phases p ON p.space = r.space AND p.id = r.phase
WHERE r.go_at IS NOT NULL AND w.stopped = 0;

-- What each run was on. `let_go` is the only answer to whether an agent of it can have run.
CREATE VIEW IF NOT EXISTS ran_on AS
SELECT r.space, r.phase, r.generation, p.plugin, p.run, p.after, p.room,
    r.process_group IS NOT NULL OR p.go_at IS NOT NULL AS let_go
FROM runs r LEFT JOIN plugin_runs p USING (space, phase, generation);

CREATE TRIGGER IF NOT EXISTS kept_insert AFTER INSERT ON kept BEGIN
    INSERT INTO changes (space, project, task)
        SELECT space, project, task FROM phase_owners
        WHERE space = new.space AND phase = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS given_insert AFTER INSERT ON given BEGIN
    INSERT INTO changes (space, task) SELECT p.space, p.task FROM phases p
        JOIN results r ON r.space = p.space AND r.phase = p.id
        WHERE r.space = new.space AND r.id = new.result;
END;

CREATE TRIGGER IF NOT EXISTS given_update AFTER UPDATE ON given BEGIN
    INSERT INTO changes (space, task) SELECT p.space, p.task FROM phases p
        JOIN results r ON r.space = p.space AND r.phase = p.id
        WHERE r.space = new.space AND r.id = new.result;
END;

-- A connected tool: any tool that the owner lets read, and nothing else. It belongs to no run.
-- `token` is the SHA-256 of what the tool shows, which is new with each start of the Host. `sees` has
-- one word today. Another one, such as for chosen projects, opens nothing for a Host that does not
-- know it. A row stays after it ended, and then it never counts again. `may_draft` is a tap of its own,
-- because the owner first let the tool only read. `choice` goes up with it, so a late tap never counts.
CREATE TABLE IF NOT EXISTS readers (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    name TEXT NOT NULL CHECK (name <> ''),
    token TEXT NOT NULL UNIQUE CHECK (length(token) = 64),
    sees TEXT NOT NULL CHECK (sees <> ''),
    allowed_by TEXT NOT NULL,
    allowed_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ended_by TEXT,
    ended_at TEXT CHECK ((ended_by IS NULL) = (ended_at IS NULL)),
    may_draft INTEGER NOT NULL DEFAULT 0 CHECK (may_draft IN (0, 1)),
    choice INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (space, id)
) STRICT;

-- A new task that a connected tool wrote down for the owner. It is no task, and a run reads it only
-- once the owner gave it to a Lead, see `given_drafts`. `project` is only what the tool named: the owner can take another one. The
-- text goes when the draft ends. The row stays, so that the same `call` never leaves a second one and
-- a `task` can say where it comes from.
CREATE TABLE IF NOT EXISTS drafts (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    reader TEXT NOT NULL,
    call TEXT NOT NULL CHECK (call <> ''),
    project TEXT NOT NULL,
    title TEXT NOT NULL,
    outcome TEXT NOT NULL,
    design TEXT NOT NULL,
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    opened_at TEXT,
    ended TEXT CHECK (ended IN ('used', 'thrown_away', 'too_old', 'tool_gone')),
    ended_at TEXT CHECK ((ended IS NULL) = (ended_at IS NULL)),
    task TEXT CHECK ((ended IS 'used') = (task IS NOT NULL)),
    UNIQUE (space, reader, call),
    CHECK ((ended IS NULL) = (title <> '')),
    FOREIGN KEY (space, reader) REFERENCES readers (space, id),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id)
) STRICT;

CREATE INDEX IF NOT EXISTS drafts_by_task ON drafts (space, task) WHERE task IS NOT NULL;

-- A draft that the owner handed to a project's Lead together with this message. From then on it is a
-- part of the conversation: its text stays as long as the message, and nobody else can end it.
CREATE TABLE IF NOT EXISTS given_drafts (
    message INTEGER PRIMARY KEY REFERENCES lead_messages (seq),
    draft INTEGER NOT NULL UNIQUE REFERENCES drafts (number)
) STRICT;

-- The draft whose design a task began with, word for word, because the owner accepted that list of a
-- Lead. A task that the owner made of a draft themselves stands in `drafts.task`.
CREATE TABLE IF NOT EXISTS draft_tasks (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    draft INTEGER NOT NULL REFERENCES drafts (number),
    PRIMARY KEY (space, task),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id)
) STRICT;

-- Those that wait for the owner. One that nobody opened for 30 days is gone from that moment on.
CREATE VIEW IF NOT EXISTS open_drafts AS
SELECT *, strftime('%Y-%m-%dT%H:%M:%fZ', coalesce(opened_at, at), '+30 days') AS goes_at
FROM drafts
WHERE ended IS NULL
    AND number NOT IN (SELECT draft FROM given_drafts)
    AND strftime('%Y-%m-%dT%H:%M:%fZ', coalesce(opened_at, at), '+30 days')
        > strftime('%Y-%m-%dT%H:%M:%fZ', 'now');

-- How important the owner finds a project, an initiative or a task. `about` is its ID. Without a row
-- it has what stands above it. `project` is the one that it belongs to, or itself.
CREATE TABLE IF NOT EXISTS priorities (
    space TEXT NOT NULL,
    about TEXT NOT NULL,
    project TEXT NOT NULL,
    level TEXT NOT NULL CHECK (level IN ('low', 'normal', 'high', 'urgent')),
    PRIMARY KEY (space, about),
    FOREIGN KEY (space, project) REFERENCES projects (space, id)
) STRICT;

CREATE TRIGGER IF NOT EXISTS priorities_insert AFTER INSERT ON priorities BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
END;

CREATE TRIGGER IF NOT EXISTS priorities_delete AFTER DELETE ON priorities BEGIN
    INSERT INTO changes (space, project) VALUES (old.space, old.project);
END;

-- What the owner chose to see first. Without a row it is what holds up others.
CREATE TABLE IF NOT EXISTS homes (
    space TEXT NOT NULL PRIMARY KEY,
    sorted TEXT NOT NULL CHECK (sorted IN ('blocking', 'priority', 'oldest'))
) STRICT;

CREATE TRIGGER IF NOT EXISTS homes_insert AFTER INSERT ON homes BEGIN
    INSERT INTO changes (space) VALUES (new.space);
END;

CREATE TRIGGER IF NOT EXISTS homes_update AFTER UPDATE ON homes BEGIN
    INSERT INTO changes (space) VALUES (new.space);
END;

-- The owner looked at what a Lead answered to this question. It is no decision.
CREATE TABLE IF NOT EXISTS looked_at (
    space TEXT NOT NULL,
    request TEXT NOT NULL,
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (space, request),
    FOREIGN KEY (space, request) REFERENCES requests (space, id)
) STRICT;

CREATE TRIGGER IF NOT EXISTS looked_at_insert AFTER INSERT ON looked_at BEGIN
    INSERT INTO changes (space, project) SELECT t.space, t.project FROM requests r
        JOIN tasks t ON t.space = r.space AND t.id = r.task
        WHERE r.space = new.space AND r.id = new.request;
END;
