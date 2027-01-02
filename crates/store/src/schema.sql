CREATE TABLE IF NOT EXISTS designs (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    revision INTEGER NOT NULL CHECK (revision > 0),
    PRIMARY KEY (space, task)
) STRICT;

CREATE TABLE IF NOT EXISTS implementation_requests (
    id INTEGER PRIMARY KEY,
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    revision INTEGER NOT NULL,
    actor TEXT NOT NULL,
    command TEXT NOT NULL,
    acknowledged INTEGER NOT NULL DEFAULT 0 CHECK (acknowledged IN (0, 1)),
    UNIQUE (space, command),
    UNIQUE (space, task, revision),
    FOREIGN KEY (space, task) REFERENCES designs (space, task)
) STRICT;

-- Sequence numbers are cursors, so they are never reused. SQLite commits writers one at a
-- time, which keeps commit order equal to sequence order. Another backend must ensure that.
CREATE TABLE IF NOT EXISTS events (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    connection TEXT,
    delivery TEXT,
    artifact TEXT NOT NULL,
    kind TEXT NOT NULL,
    revision TEXT NOT NULL,
    key TEXT NOT NULL,
    value TEXT NOT NULL,
    required INTEGER NOT NULL CHECK (required IN (0, 1)),
    author TEXT NOT NULL DEFAULT '',
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE (space, seq),
    UNIQUE (space, connection, delivery),
    CHECK ((connection IS NULL) = (delivery IS NULL))
) STRICT;

CREATE INDEX IF NOT EXISTS events_by_artifact ON events (space, artifact, seq);

-- Every ID the store makes comes from here, so none is used twice, not even for another kind.
CREATE TABLE IF NOT EXISTS ids (
    only INTEGER PRIMARY KEY CHECK (only = 1),
    last INTEGER NOT NULL
) STRICT;

-- One tap of the owner, saved with the change it made. `request` is made by the client. `what`
-- is the whole change, so the same ID cannot carry another one. `about` is what it changed.
CREATE TABLE IF NOT EXISTS commands (
    space TEXT NOT NULL,
    request TEXT NOT NULL CHECK (request <> ''),
    owner TEXT NOT NULL CHECK (trim(owner, ' ' || char(9, 10, 13)) <> ''),
    what TEXT NOT NULL,
    about TEXT NOT NULL,
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (space, request)
) STRICT;

-- `by_use` is only there if the account is paid by use, and is a mark of all its settings. With
-- another one `balanced` ends, because the owner said it of the earlier settings. `choice` goes up
-- whenever `balanced` or `by_use` changes, so a tap that comes late never counts. `keeps` is the percent of
-- its limit below which nothing new starts by itself, or NULL. It permits nothing.
CREATE TABLE IF NOT EXISTS accounts (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('stand_in', 'codex', 'antigravity', 'claude')),
    budget TEXT NOT NULL DEFAULT 'not_set' CHECK (budget IN ('not_set', 'no_limit', 'left', 'spent')),
    balanced INTEGER NOT NULL DEFAULT 0 CHECK (balanced IN (0, 1)),
    by_use TEXT CHECK (by_use IS NULL OR kind IN ('codex', 'claude')),
    choice INTEGER NOT NULL DEFAULT 0,
    sign_outs INTEGER NOT NULL DEFAULT 0,
    signed_out INTEGER CHECK (signed_out IN (0, 1)),
    observed_person TEXT,
    checked_name TEXT,
    keeps INTEGER CHECK (keeps BETWEEN 1 AND 99),
    PRIMARY KEY (space, id)
) STRICT;

-- The models that the owner marked. They stand first wherever one is chosen, and permit nothing.
CREATE TABLE IF NOT EXISTS favorites (
    number INTEGER PRIMARY KEY,
    space TEXT NOT NULL,
    account TEXT NOT NULL,
    model TEXT NOT NULL CHECK (model <> ''),
    UNIQUE (space, account, model),
    FOREIGN KEY (space, account) REFERENCES accounts (space, id)
) STRICT;

-- `checks` is a JSON list of names, each with a program and its arguments, and `true` if it may
-- reach this computer's own network. `lead_questions`
-- counts what the Lead was given since the owner last did something in the project.
CREATE TABLE IF NOT EXISTS projects (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    name TEXT NOT NULL,
    repo TEXT NOT NULL,
    git TEXT NOT NULL,
    base TEXT NOT NULL,
    checks TEXT NOT NULL CHECK (json_valid(checks)),
    lead_account TEXT,
    lead_person TEXT,
    lead_sign_outs INTEGER,
    lead_known_as TEXT,
    lead_starts_itself INTEGER NOT NULL DEFAULT 0 CHECK (lead_starts_itself IN (0, 1)),
    lead_questions INTEGER NOT NULL DEFAULT 0,
    lead_model TEXT,
    lead_effort TEXT,
    -- What the page proposes for new work. It permits nothing.
    agent_account TEXT,
    agent_model TEXT,
    agent_effort TEXT,
    task_limit INTEGER CHECK (task_limit >= 0),
    token_limit INTEGER CHECK (token_limit >= 0),
    reviewed_missing INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (space, id),
    FOREIGN KEY (space, lead_account) REFERENCES accounts (space, id),
    CHECK (lead_account IS NOT NULL OR lead_starts_itself = 0)
) STRICT;

-- The branch outside of this computer that a project's work goes to, as the owner chose it. `opens` is
-- the kind that they chose for its pull requests, or `gh`.
CREATE TABLE IF NOT EXISTS upstreams (
    space TEXT NOT NULL,
    project TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind = 'github'),
    host TEXT NOT NULL,
    repository TEXT NOT NULL,
    branch TEXT NOT NULL,
    opens TEXT,
    PRIMARY KEY (space, project),
    FOREIGN KEY (space, project) REFERENCES projects (space, id)
) STRICT;

-- How the owner tries a result of the project themselves: a JSON list with a program and its arguments,
-- the address that they open, and a line of theirs beside it.
CREATE TABLE IF NOT EXISTS how_to_try (
    space TEXT NOT NULL,
    project TEXT NOT NULL,
    command TEXT NOT NULL CHECK (json_valid(command)),
    opens TEXT NOT NULL CHECK (opens LIKE '/%'),
    note TEXT NOT NULL,
    PRIMARY KEY (space, project),
    FOREIGN KEY (space, project) REFERENCES projects (space, id)
) STRICT;

-- How a project looks, and what its tasks are called. `icon` is one of `orchard_core::identity::ICONS`, and
-- `emoji` takes its place. `tasks` is the last number that one of its tasks got. It only goes up, so no
-- number comes twice.
CREATE TABLE IF NOT EXISTS identities (
    space TEXT NOT NULL,
    project TEXT NOT NULL,
    icon TEXT NOT NULL,
    emoji TEXT CHECK (emoji <> ''),
    color TEXT NOT NULL CHECK (color GLOB '#[0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]'),
    key TEXT NOT NULL,
    tasks INTEGER NOT NULL DEFAULT 0 CHECK (tasks >= 0),
    PRIMARY KEY (space, project),
    UNIQUE (space, key),
    FOREIGN KEY (space, project) REFERENCES projects (space, id),
    FOREIGN KEY (space, key) REFERENCES project_keys (space, key)
) STRICT;

-- Every key that a project has or had, so an old name never leads to a task of another one. It has no
-- foreign key to the project, because a key stays taken when its project is deleted. Then `project` is
-- NULL.
CREATE TABLE IF NOT EXISTS project_keys (
    space TEXT NOT NULL,
    key TEXT NOT NULL CHECK (key GLOB '[A-Z][A-Z0-9]*' AND key NOT GLOB '*[^A-Z0-9]*'
        AND length(key) BETWEEN 2 AND 4),
    project TEXT,
    PRIMARY KEY (space, key)
) STRICT;

-- `snapshot` is the workflow as it was when the task was created. Nothing changes it later. `number` counts
-- the tasks of the project in the order in which they were made. It is NULL only while data from before
-- there were numbers is brought up to date.
CREATE TABLE IF NOT EXISTS tasks (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    project TEXT NOT NULL,
    title TEXT NOT NULL,
    outcome TEXT NOT NULL,
    workflow TEXT NOT NULL,
    snapshot TEXT NOT NULL CHECK (json_valid(snapshot)),
    number INTEGER,
    PRIMARY KEY (space, id),
    UNIQUE (space, id, project),
    FOREIGN KEY (space, project) REFERENCES projects (space, id)
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS one_task_number ON tasks (space, project, number);

-- The changes of a task, each with a pull request of its own. `number` counts them from 1, in the order in
-- which they are built. `id` stays for good.
--
-- `name` and `title` are what the approved design calls it, and both are NULL as long as no design named
-- changes. `stands_on` is another line of the task that has to be merged first. `out_by` is the approval
-- whose design left it out: nobody works on it then, and what is open for it outside stays open.
CREATE TABLE IF NOT EXISTS lines (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    task TEXT NOT NULL,
    number INTEGER NOT NULL CHECK (number > 0),
    name TEXT,
    title TEXT,
    stands_on TEXT,
    out_by INTEGER,
    PRIMARY KEY (space, id),
    UNIQUE (space, task, number),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id)
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS one_name ON lines (space, task, name);

-- A phase is one of a task, or a project's Lead, which has no task, or a thread, which has no
-- project either. `is_for` in the store reads which. When earlier work is reopened, `redo_after` is
-- the last worker whose saves and results were built on the old work and no longer count. `review`
-- is 1 if the workflow marks the phase as the independent review. It is 0 for every task from before
-- a review had to end with a word, so those go on as they were.
--
-- What a workflow calls a phase came later, and each row is one step of it. `part_of` is the name of
-- that phase, or NULL if the workflow is a flat list and for a task from before. All rows of a task
-- with one `part_of` and `shares_agent` have one agent and one conversation. Any other has its own.
-- `designs` is 1 for the steps that make the design, see decision 022. They begin with the owner's yes
-- to the brief, and all others with the one to a design.
-- `line` is the change of the task that the step builds. One that designs has none, because the design
-- names the changes. What comes before or after a step in its work is only what has the same `line`.
-- `position` is the order of all steps of the task, and an approval can lay it anew. `place` is the place
-- of the step in the workflow, which the same step of each line has, and NULL where that is `position`.
CREATE TABLE IF NOT EXISTS phases (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    project TEXT,
    task TEXT,
    position INTEGER NOT NULL,
    name TEXT NOT NULL,
    purpose TEXT NOT NULL,
    proof TEXT NOT NULL,
    read_only INTEGER NOT NULL CHECK (read_only IN (0, 1)),
    skills TEXT NOT NULL CHECK (json_valid(skills)),
    redo_after INTEGER NOT NULL DEFAULT 0,
    review INTEGER NOT NULL DEFAULT 0 CHECK (review IN (0, 1)),
    part_of TEXT,
    shares_agent INTEGER NOT NULL DEFAULT 0
        CHECK (shares_agent = 0 OR (shares_agent = 1 AND part_of IS NOT NULL AND review = 0)),
    designs INTEGER NOT NULL DEFAULT 0
        CHECK (designs = 0 OR (designs = 1 AND read_only = 1 AND part_of IS NOT NULL)),
    -- Set for whoever reads the logs of this one, which is no step of a task. See `log_readers`.
    rollout TEXT,
    parallel INTEGER NOT NULL DEFAULT 0
        CHECK (parallel = 0 OR (parallel = 1 AND review = 1 AND read_only = 1 AND designs = 0 AND part_of IS NOT NULL)),
    line TEXT,
    place INTEGER CHECK (place > 0),
    review_task TEXT CHECK (review_task IS NULL OR (project IS NULL AND task IS NULL AND rollout IS NULL AND read_only=1)),
    PRIMARY KEY (space, id),
    UNIQUE (space, task, position),
    FOREIGN KEY (space, project) REFERENCES projects (space, id),
    FOREIGN KEY (space, task, project) REFERENCES tasks (space, id, project),
    CHECK ((task IS NULL) = (position = 0)),
    CHECK (project IS NOT NULL OR task IS NULL)
) STRICT;

-- `ALTER TABLE` can add no such reference, so these say it, also in data from before. What is of one change
-- never becomes the work of another one.
CREATE TRIGGER IF NOT EXISTS a_change_stays_with_its_task BEFORE UPDATE OF space, id, task ON lines BEGIN
    SELECT RAISE(ABORT, 'a change stays with its task, under its own ID');
END;

CREATE TRIGGER IF NOT EXISTS a_change_goes_with_its_task BEFORE DELETE ON lines
WHEN EXISTS (SELECT 1 FROM tasks t WHERE t.space = old.space AND t.id = old.task)
    AND EXISTS (SELECT 1 FROM phases p WHERE p.space = old.space AND p.task = old.task AND p.line = old.id) BEGIN
    SELECT RAISE(ABORT, 'a change with steps goes only with its task');
END;

CREATE TRIGGER IF NOT EXISTS a_step_stays_with_its_change BEFORE UPDATE OF task, designs, line ON phases
WHEN new.task IS NOT old.task OR old.line IS NOT NULL AND new.line IS NOT old.line
    OR (new.task IS NOT NULL AND new.designs = 0) <> (new.line IS NOT NULL)
    OR old.line IS NULL AND new.line IS NOT NULL AND NOT EXISTS (SELECT 1 FROM lines l
        WHERE l.space = new.space AND l.id = new.line AND l.task = new.task) BEGIN
    SELECT RAISE(ABORT, 'a step that builds stays with the one change of its task');
END;

CREATE TRIGGER IF NOT EXISTS a_step_builds_one_change BEFORE INSERT ON phases
WHEN (new.task IS NOT NULL AND new.designs = 0) <> (new.line IS NOT NULL)
    OR new.line IS NOT NULL AND NOT EXISTS (SELECT 1 FROM lines l WHERE l.space = new.space
        AND l.id = new.line AND l.task = new.task) BEGIN
    SELECT RAISE(ABORT, 'a step that builds is of one change of its task, and no other step is');
END;

-- A task that reviews one commit of a pull request that somebody else wrote, as it was on the
-- owner's screen when they started it. `version` is that commit, and `base` the one where it left
-- the branch it is for. `read_at` is in Unix milliseconds. `follows` is the task that reviewed the
-- same pull request before.
CREATE TABLE IF NOT EXISTS reviews (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    host TEXT NOT NULL,
    scope TEXT NOT NULL,
    name TEXT NOT NULL,
    version TEXT NOT NULL,
    base TEXT NOT NULL,
    read_at INTEGER NOT NULL,
    author TEXT,
    whose TEXT NOT NULL CHECK (whose IN ('place', 'own_copy', 'others_copy')),
    copy TEXT,
    follows TEXT,
    PRIMARY KEY (space, task),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id),
    FOREIGN KEY (space, follows) REFERENCES tasks (space, id)
) STRICT;

-- Whose runs can be in one conversation: each row of `phases` with itself, and with every other step of
-- its task that the agent of the same phase of the workflow does.
CREATE VIEW IF NOT EXISTS one_agent AS
SELECT space, id AS phase, id AS step FROM phases
UNION
SELECT a.space, a.id, b.id FROM phases a
JOIN phases b ON b.space = a.space AND b.task = a.task AND b.part_of = a.part_of AND b.id <> a.id
WHERE a.shares_agent = 1 AND b.shares_agent = 1
UNION
-- Whoever built one change builds the next. What reads a change begins without what another reader knew.
SELECT a.space, a.id, b.id FROM phases a
JOIN phases b ON b.space = a.space AND b.task = a.task AND b.line <> a.line
    AND coalesce(b.place, b.position) = coalesce(a.place, a.position)
WHERE a.read_only = 0 AND a.review = 0;

CREATE UNIQUE INDEX IF NOT EXISTS one_lead ON phases (space, project) WHERE task IS NULL;

CREATE TABLE IF NOT EXISTS revisions (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    number INTEGER NOT NULL CHECK (number > 0),
    text TEXT NOT NULL,
    author TEXT NOT NULL,
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (space, task, number),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id)
) STRICT;

-- Each approval is a new row, even for a revision that was approved before.
CREATE TABLE IF NOT EXISTS publications (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    number INTEGER NOT NULL CHECK (number > 0),
    revision INTEGER NOT NULL,
    by TEXT NOT NULL,
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (space, task, number),
    FOREIGN KEY (space, task, revision) REFERENCES revisions (space, task, number)
) STRICT;

-- Only a new approval can put a change behind a flag. The original links survive unlinking
-- as evidence, so a new link never silently takes their place.
CREATE TABLE IF NOT EXISTS change_flags (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    publication INTEGER NOT NULL,
    line TEXT NOT NULL,
    binding TEXT NOT NULL CHECK (json_valid(binding)),
    PRIMARY KEY (space, line, publication),
    FOREIGN KEY (space, task, publication) REFERENCES publications (space, task, number),
    FOREIGN KEY (space, line) REFERENCES lines (space, id)
) STRICT;

-- Which revisions are designs, in a task whose workflow has an agent that designs. Any other revision
-- there is a brief. `phase` and `generation` are the worker that wrote it, or empty if the owner did.
-- `accepted` is the newest yes to a brief then, or 0, because a later one can be for an older revision.
CREATE TABLE IF NOT EXISTS design_versions (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    revision INTEGER NOT NULL,
    accepted INTEGER NOT NULL CHECK (accepted >= 0),
    phase TEXT,
    generation INTEGER,
    PRIMARY KEY (space, task, revision),
    FOREIGN KEY (space, task, revision) REFERENCES revisions (space, task, number),
    FOREIGN KEY (space, phase, generation) REFERENCES workers (space, phase, generation),
    CHECK ((phase IS NULL) = (generation IS NULL))
) STRICT;

-- The owner's yes to a brief, which only lets agents design. It stands apart from `publications`, so
-- that whoever asks there for an approval and forgets this one finds none, and nothing is built.
-- `goes_on` is room for how often the design may go on by itself after an answer of the Lead. Nobody
-- gives that right yet, and nothing reads it.
CREATE TABLE IF NOT EXISTS brief_yes (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    number INTEGER NOT NULL CHECK (number > 0),
    revision INTEGER NOT NULL,
    by TEXT NOT NULL,
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    goes_on INTEGER NOT NULL DEFAULT 0 CHECK (goes_on >= 0),
    PRIMARY KEY (space, task, number),
    FOREIGN KEY (space, task, revision) REFERENCES revisions (space, task, number)
) STRICT;

-- Every yes that a step can work from. A run, its result and its questions keep the number of theirs,
-- and only the step says which of the two tables that number is from.
CREATE VIEW IF NOT EXISTS step_yeses AS
SELECT p.space, p.id AS phase, b.number, b.revision FROM phases p
JOIN publications b ON b.space = p.space AND b.task = p.task WHERE p.designs = 0
UNION ALL
SELECT p.space, p.id, y.number, y.revision FROM phases p
JOIN brief_yes y ON y.space = p.space AND y.task = p.task WHERE p.designs = 1;

-- The revisions that the owner can approve, so that work begins from them: where an agent designs only the
-- designs, and in any other task all of them. A newer brief is no newer design.
CREATE VIEW IF NOT EXISTS approvable AS
SELECT r.space, r.task, r.number FROM revisions r
WHERE NOT EXISTS (SELECT 1 FROM phases p WHERE p.space = r.space AND p.task = r.task AND p.designs = 1)
    OR EXISTS (SELECT 1 FROM design_versions d WHERE d.space = r.space
        AND d.task = r.task AND d.revision = r.number);

CREATE TRIGGER IF NOT EXISTS a_brief_is_no_design BEFORE INSERT ON publications
WHEN EXISTS (SELECT 1 FROM phases p WHERE p.space = new.space AND p.task = new.task AND p.designs = 1)
    AND NOT EXISTS (SELECT 1 FROM design_versions d WHERE d.space = new.space
        AND d.task = new.task AND d.revision = new.revision)
BEGIN
    SELECT RAISE(ABORT, 'this revision is a brief, and only a design can be approved');
END;

CREATE TRIGGER IF NOT EXISTS an_accepted_brief_stays_one BEFORE INSERT ON design_versions
WHEN EXISTS (SELECT 1 FROM brief_yes y WHERE y.space = new.space AND y.task = new.task
        AND y.revision = new.revision)
    OR new.phase IS NOT NULL AND NOT EXISTS (SELECT 1 FROM phases p WHERE p.space = new.space
        AND p.id = new.phase AND p.task = new.task AND p.designs = 1)
    OR NOT EXISTS (SELECT 1 FROM phases p WHERE p.space = new.space AND p.task = new.task AND p.designs = 1)
    OR new.accepted <> (SELECT coalesce(max(y.number), 0) FROM brief_yes y
        WHERE y.space = new.space AND y.task = new.task)
BEGIN
    SELECT RAISE(ABORT, 'a design is no accepted brief, and only an agent of its own task writes it');
END;

CREATE TRIGGER IF NOT EXISTS a_design_is_no_brief BEFORE INSERT ON brief_yes
WHEN NOT EXISTS (SELECT 1 FROM phases p WHERE p.space = new.space AND p.task = new.task AND p.designs = 1)
    OR EXISTS (SELECT 1 FROM design_versions d WHERE d.space = new.space
        AND d.task = new.task AND d.revision = new.revision)
BEGIN
    SELECT RAISE(ABORT, 'only the brief of a task that an agent designs can be accepted');
END;

-- What the workflow of a task leaves to the owner, by name: a phase of it (`part_of` in `phases`), or a
-- step (`name` there). A phase that the Host does by itself has no row in `phases` and can be here too.
-- `advice` is 1 if the design recommends it and 0 if it advises against it, with `why`. It switches
-- nothing on, and is NULL if nobody said anything.
CREATE TABLE IF NOT EXISTS optional_parts (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    part TEXT NOT NULL CHECK (part IN ('phase', 'step')),
    name TEXT NOT NULL,
    advice INTEGER CHECK (advice IN (0, 1)),
    why TEXT,
    PRIMARY KEY (space, task, part, name),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id),
    CHECK ((advice IS NULL) = (why IS NULL))
) STRICT;

-- What the owner chose in each approval, one row for each optional part. Only the newest approval
-- counts, and a part without a row there is off.
CREATE TABLE IF NOT EXISTS optional_choices (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    publication INTEGER NOT NULL,
    part TEXT NOT NULL,
    name TEXT NOT NULL,
    is_on INTEGER NOT NULL CHECK (is_on IN (0, 1)),
    PRIMARY KEY (space, task, publication, part, name),
    FOREIGN KEY (space, task, publication) REFERENCES publications (space, task, number),
    FOREIGN KEY (space, task, part, name) REFERENCES optional_parts (space, task, part, name)
) STRICT;

-- The steps that are off now, because the owner did not switch on the step itself or its phase.
CREATE VIEW IF NOT EXISTS parts_off AS
SELECT p.space, p.task, p.id AS phase
FROM phases p
WHERE EXISTS (SELECT 1 FROM optional_parts o WHERE o.space = p.space AND o.task = p.task
    AND iif(o.part = 'step', p.name, p.part_of) = o.name
    AND NOT EXISTS (SELECT 1 FROM optional_choices c
        WHERE c.space = o.space AND c.task = o.task AND c.part = o.part AND c.name = o.name
        AND c.is_on = 1 AND c.publication = (SELECT max(b.number) FROM publications b
            WHERE b.space = o.space AND b.task = o.task)));

-- Every step on which nobody works now: those, and all of a change that the design left out.
CREATE VIEW IF NOT EXISTS steps_off AS
SELECT space, task, phase FROM parts_off
UNION
SELECT p.space, p.task, p.id FROM lines l
JOIN phases p ON p.space = l.space AND p.task = l.task AND p.line = l.id
WHERE l.out_by IS NOT NULL;

-- A phase has one worker. A fenced worker keeps its place until someone replaces it. `automatic`
-- means that Orchard started it by itself, without a tap of the owner. A Lead at work loses that once the
-- owner gives it something. Nobody reads `reviewed_by` any
-- more, and only older data has it. `undone_after` is NULL until earlier work is opened again. Then it is
-- the newest worker of the phase at that moment, and what comes after that one has nothing to do with this.
CREATE TABLE IF NOT EXISTS workers (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL CHECK (generation > 0),
    state TEXT NOT NULL CHECK (state IN ('active', 'fenced', 'replaced')),
    automatic INTEGER NOT NULL CHECK (automatic IN (0, 1)),
    own_logins INTEGER NOT NULL CHECK (own_logins IN (0, 1)),
    stopped INTEGER NOT NULL DEFAULT 0 CHECK (stopped IN (0, 1)),
    reviewed_by TEXT,
    undone_after INTEGER CHECK (undone_after >= generation),
    -- Only a wait for disk space consults this. A worker already at work may finish.
    paused_since_start INTEGER NOT NULL DEFAULT 0 CHECK (paused_since_start IN (0, 1)),
    PRIMARY KEY (space, phase, generation),
    FOREIGN KEY (space, phase) REFERENCES phases (space, id),
    CHECK (stopped = 0 OR state <> 'active'),
    CHECK (reviewed_by IS NULL OR (stopped = 1 AND trim(reviewed_by, ' ' || char(9, 10, 13)) <> ''))
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS one_worker ON workers (space, phase) WHERE state <> 'replaced';

-- Whatever asks for it, nobody works on a step that is off.
CREATE TRIGGER IF NOT EXISTS nobody_works_on_what_is_off BEFORE INSERT ON workers
WHEN EXISTS (SELECT 1 FROM steps_off o WHERE o.space = new.space AND o.phase = new.phase)
BEGIN
    SELECT RAISE(ABORT, 'the owner did not switch on this step, or their design left its change out');
END;

-- One agent builds the changes of a task after each other, and never two at once.
CREATE TRIGGER IF NOT EXISTS one_change_at_a_time BEFORE INSERT ON workers
WHEN new.state = 'active' AND EXISTS (SELECT 1 FROM phases p
    JOIN phases o ON o.space = p.space AND o.task = p.task AND o.line <> p.line
    JOIN workers w ON w.space = o.space AND w.phase = o.id AND w.state = 'active'
    WHERE p.space = new.space AND p.id = new.phase)
BEGIN
    SELECT RAISE(ABORT, 'an agent works on another change of this task');
END;

-- A worker that was fenced has no right to go on, so nothing makes it the second one later.
CREATE TRIGGER IF NOT EXISTS a_worker_never_comes_back BEFORE UPDATE OF state, phase ON workers
WHEN new.state = 'active' AND (new.phase <> old.phase OR old.state <> 'active')
BEGIN
    SELECT RAISE(ABORT, 'whoever goes on gets a worker of their own');
END;

-- Nor does anybody build before the owner approved a design, or design before they accepted the brief
-- and once a design is approved. A task without a phase that designs is not asked, so whatever its
-- approval let start still does.
CREATE TRIGGER IF NOT EXISTS nobody_builds_without_a_design BEFORE INSERT ON workers
WHEN EXISTS (SELECT 1 FROM phases p JOIN phases d ON d.space = p.space AND d.task = p.task AND d.designs = 1
    WHERE p.space = new.space AND p.id = new.phase AND p.designs = 0
    AND NOT EXISTS (SELECT 1 FROM publications b WHERE b.space = p.space AND b.task = p.task))
BEGIN
    SELECT RAISE(ABORT, 'the owner did not approve a design of this task');
END;

CREATE TRIGGER IF NOT EXISTS nobody_designs_without_a_brief BEFORE INSERT ON workers
WHEN EXISTS (SELECT 1 FROM phases p WHERE p.space = new.space AND p.id = new.phase AND p.designs = 1
    AND (NOT EXISTS (SELECT 1 FROM brief_yes y WHERE y.space = p.space AND y.task = p.task)
        OR EXISTS (SELECT 1 FROM publications b WHERE b.space = p.space AND b.task = p.task)))
BEGIN
    SELECT RAISE(ABORT, 'the brief of this task is not accepted, or its design is approved already');
END;

-- For every way in which earlier work is opened again. `redo_after` only knows the last time.
CREATE TRIGGER IF NOT EXISTS workers_undone AFTER UPDATE OF redo_after ON phases BEGIN
    UPDATE workers SET undone_after = new.redo_after
    WHERE space = new.space AND phase = new.id AND generation <= new.redo_after
        AND undone_after IS NULL;
END;

-- `files` names a frozen copy of the workspace, such as a commit. `handled` is a sorted list of
-- delivery IDs, kept so that a repeated save can be recognized.
CREATE TABLE IF NOT EXISTS saves (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    number INTEGER NOT NULL CHECK (number > 0),
    generation INTEGER NOT NULL,
    files TEXT NOT NULL,
    handled TEXT NOT NULL,
    note TEXT NOT NULL,
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (space, phase, number),
    FOREIGN KEY (space, phase, generation) REFERENCES workers (space, phase, generation)
) STRICT;

-- The folder of a reviewer is not exactly the reviewed commit. So no other one can ever be its work,
-- whoever writes it.
CREATE TRIGGER IF NOT EXISTS a_review_saves_nothing_else BEFORE INSERT ON saves
WHEN EXISTS (SELECT 1 FROM phases p JOIN reviews v ON v.space = p.space AND v.task = p.task
    WHERE p.space = new.space AND p.id = new.phase AND v.version <> new.files) BEGIN
    SELECT RAISE(ABORT, 'a review keeps the commit that it is about');
END;

CREATE TABLE IF NOT EXISTS deliveries (
    id INTEGER PRIMARY KEY,
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    seq INTEGER NOT NULL,
    -- A question is withdrawn if it was answered or moved before the Lead took it, and news of an
    -- artifact if the run is over that had it.
    state TEXT NOT NULL CHECK (state IN ('held', 'pending', 'leased', 'done', 'withdrawn')),
    generation INTEGER,
    -- Words of others that a worker took without a tap.
    automatic INTEGER NOT NULL DEFAULT 0 CHECK (automatic IN (0, 1)),
    -- When a worker got it last, also if that one is over. Empty if a worker got it before Orchard
    -- wrote that down.
    given TEXT,
    receipt TEXT,
    -- The delivery whose place this one took, because the owner gave a note other words. Always the
    -- first of them.
    first INTEGER,
    UNIQUE (space, phase, seq),
    CHECK ((generation IS NOT NULL) = (state IN ('leased', 'done'))),
    FOREIGN KEY (space, seq) REFERENCES events (space, seq),
    FOREIGN KEY (space, phase, generation) REFERENCES workers (space, phase, generation)
) STRICT;

-- The owner let Orchard run the program of a kind of artifact, as long as its files are these. `files`
-- has the hash of each, so that the page can say which one is another one now.
CREATE TABLE IF NOT EXISTS kind_yes (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    kind TEXT NOT NULL,
    digest TEXT NOT NULL,
    files TEXT NOT NULL CHECK (json_valid(files)),
    at INTEGER NOT NULL,
    by TEXT NOT NULL,
    ended_at INTEGER,
    ended_by TEXT,
    CHECK ((ended_at IS NULL) = (ended_by IS NULL))
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS one_kind_yes ON kind_yes (space, kind) WHERE ended_at IS NULL;

-- What is different for the owner at one kind, as the owner said yes to it. `files` are those of the kind
-- at the last yes for both. One never changes besides, and its number is never used again.
CREATE TABLE IF NOT EXISTS kind_overrides (
    space TEXT NOT NULL,
    kind TEXT NOT NULL,
    number INTEGER NOT NULL CHECK (number > 0),
    text TEXT NOT NULL CHECK (json_valid(text)),
    files TEXT NOT NULL,
    set_by TEXT NOT NULL,
    set_at INTEGER NOT NULL,
    ended_by TEXT,
    ended_at INTEGER,
    PRIMARY KEY (space, kind, number),
    CHECK ((ended_by IS NULL) = (ended_at IS NULL))
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS one_override ON kind_overrides (space, kind) WHERE ended_at IS NULL;

-- Whose words go to an agent without a tap, from then on. `person` is the account as the source knows
-- it. Everyone is its own flag, so a missing name can never mean everyone.
CREATE TABLE IF NOT EXISTS news_people (
    space TEXT NOT NULL,
    kind TEXT NOT NULL,
    person TEXT NOT NULL,
    name TEXT NOT NULL,
    everyone INTEGER NOT NULL CHECK (everyone IN (0, 1)),
    since INTEGER NOT NULL,
    PRIMARY KEY (space, kind, person),
    CHECK ((everyone = 1) = (trim(person, ' ' || char(9, 10, 13)) = ''))
) STRICT;

CREATE VIEW IF NOT EXISTS chosen_news AS
SELECT e.space, e.seq FROM events e WHERE trim(e.author, ' ' || char(9, 10, 13)) <> '' AND EXISTS (
    SELECT 1 FROM news_people p WHERE p.space = e.space AND p.kind = e.connection
    AND (p.everyone = 1 OR p.person = e.author) AND e.seq > p.since);

-- One thing outside, and what its last reading said. `theirs` is the ID that its kind gave it.
-- `reading` goes up when something in it is different. `fields` is what the last look knew, and
-- `known` the last value of each field that anybody ever knew, which the next comparison needs.
-- `digest` is the kind's files at that reading. `looks` counts the looks that began and `kept` is the
-- newest one that was kept, so an older one never replaces it. `seen` is the newest news that the
-- owner had on screen. `in_a_row` counts what rules allowed here since the owner did something about
-- it. `none_of_more` is 1 if that reading had no entry and said that there are more. `place` is what
-- that reading said, and `place_before` another one that counted, until the owner confirms the new one.
-- `parts` is there if that reading said something about named parts, and `contains` if its kind can say
-- whether it has the change of a task in it, with an answer for each that was asked. `was_draft` is 1 as
-- soon as Orchard knows that it is or was a draft, and never 0 again: `draft_yeses` says when rules act
-- there. `hold` is what the last reading said about a hold on its merge at its source, or NULL if none said
-- something since Orchard asks for it. `look_after_hold` excludes looks already in progress when a hold ended.
-- `drafted_again` is the highest number that its kind ever said for how often it was made a draft
-- again. `newest_sent` is the last one of `sendings` whose commit a look found here since it went out. `addresses`
-- has each one that this had before as a pull request, in small letters, because a repository can get another
-- name. All times are Unix milliseconds.
CREATE TABLE IF NOT EXISTS artifacts (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    kind TEXT NOT NULL,
    theirs TEXT NOT NULL,
    title TEXT NOT NULL,
    link TEXT,
    acts_as TEXT,
    reading INTEGER NOT NULL DEFAULT 0,
    version TEXT NOT NULL DEFAULT '',
    fields TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(fields)),
    known TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(known)),
    more INTEGER NOT NULL DEFAULT 0 CHECK (more IN (0, 1)),
    none_of_more INTEGER NOT NULL DEFAULT 0 CHECK (none_of_more IN (0, 1)),
    data TEXT NOT NULL DEFAULT 'null',
    digest TEXT NOT NULL DEFAULT '',
    changed_at INTEGER NOT NULL,
    read_at INTEGER,
    asked_at INTEGER,
    not_before INTEGER,
    gone INTEGER NOT NULL DEFAULT 0 CHECK (gone IN (0, 1)),
    why TEXT,
    why_since INTEGER,
    began_again INTEGER,
    looks INTEGER NOT NULL DEFAULT 0,
    kept INTEGER NOT NULL DEFAULT 0,
    seen INTEGER NOT NULL DEFAULT 0,
    in_a_row INTEGER NOT NULL DEFAULT 0,
    place TEXT,
    place_before TEXT,
    parts TEXT CHECK (json_valid(parts)),
    contains TEXT CHECK (json_valid(contains)),
    was_draft INTEGER NOT NULL DEFAULT 0 CHECK (was_draft IN (0, 1)),
    hold TEXT CHECK (hold IN ('none', 'no', 'yes', 'unknown')),
    look_after_hold INTEGER,
    -- A queue entry seen before the rest of a look is in: look number and stop link.
    queue_seen TEXT CHECK (json_valid(queue_seen)),
    -- The first reading on which a merge tap can still count.
    merge_after INTEGER NOT NULL DEFAULT 0,
    drafted_again INTEGER NOT NULL DEFAULT 0,
    newest_sent TEXT,
    addresses TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(addresses)),
    source_at INTEGER,
    -- Since when its source gives only states that may be from before.
    older_since INTEGER,
    -- An old answer after the hour could not settle a request.
    older_held INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (space, id),
    UNIQUE (space, kind, theirs),
    CHECK ((why IS NULL) = (why_since IS NULL)),
    CHECK (gone = 0 OR why IS NOT NULL)
) STRICT;

-- What the checks of a pull request said about a commit that Orchard sent there, by the last reading that
-- had this commit. `names` are those that `said` is about, and both are the same since the reading at
-- `since`. 'nothing' is a kind that does not tell. `why` is what each of those that failed said last, as
-- [name, words] from outside, and NULL until Orchard asked for it. See decision 012.
CREATE TABLE IF NOT EXISTS request_checks (
    space TEXT NOT NULL,
    artifact TEXT NOT NULL,
    version TEXT NOT NULL,
    said TEXT NOT NULL CHECK (said IN
        ('nothing', 'unknown', 'running', 'failed', 'stopped', 'not_run', 'passed')),
    names TEXT NOT NULL,
    since INTEGER NOT NULL,
    read_at INTEGER NOT NULL,
    why TEXT CHECK (json_valid(why)),
    PRIMARY KEY (space, artifact, version),
    FOREIGN KEY (space, artifact) REFERENCES artifacts (space, id),
    CHECK (why IS NULL OR said = 'failed')
) STRICT;

-- For how many milliseconds a result waited for the checks of its pull request while Orchard ran, up to
-- `at`. `open` is 0 once nothing about them can come any more, and the time begins anew if something can
-- again. `sent` is the commit that Orchard found there at `arrived`, and the time counts from then. A
-- reading from before that says nothing about it. `left_by` is the yes under which the owner was asked
-- because of them, so the work does not go back by itself any more. See `request_checks`.
CREATE TABLE IF NOT EXISTS request_waits (
    space TEXT NOT NULL,
    result TEXT NOT NULL,
    waited INTEGER NOT NULL,
    at INTEGER NOT NULL,
    open INTEGER NOT NULL CHECK (open IN (0, 1)),
    sent TEXT,
    arrived INTEGER,
    left_by INTEGER,
    PRIMARY KEY (space, result),
    FOREIGN KEY (space, result) REFERENCES results (space, id),
    FOREIGN KEY (left_by) REFERENCES beforehand (number),
    CHECK ((sent IS NULL) = (arrived IS NULL))
) STRICT;

-- Only the current address. A deleted card with a live owner hold keeps its
-- address and its identity as hashes until the owner ends that hold.
CREATE TABLE IF NOT EXISTS artifact_addresses (
    space TEXT NOT NULL,
    artifact TEXT NOT NULL,
    address TEXT NOT NULL,
    PRIMARY KEY (space, artifact)
) STRICT;

CREATE INDEX IF NOT EXISTS artifacts_at_address ON artifact_addresses (space, address, artifact);

CREATE VIEW IF NOT EXISTS same_changes AS
SELECT a.space, a.artifact, b.artifact AS other FROM artifact_addresses a
JOIN artifact_addresses b ON b.space = a.space AND b.address = a.address
WHERE a.artifact <> b.artifact;

-- Every entry that was ever read. `here` is 0 once its source does not have it any more.
CREATE TABLE IF NOT EXISTS artifact_entries (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    artifact TEXT NOT NULL,
    id TEXT NOT NULL,
    sort TEXT NOT NULL,
    text TEXT NOT NULL,
    about TEXT,
    by_id TEXT,
    by_name TEXT,
    at TEXT,
    link TEXT,
    place TEXT,
    reply_to TEXT,
    edited INTEGER NOT NULL DEFAULT 0 CHECK (edited IN (0, 1)),
    here INTEGER NOT NULL DEFAULT 1 CHECK (here IN (0, 1)),
    UNIQUE (space, artifact, id),
    FOREIGN KEY (space, artifact) REFERENCES artifacts (space, id)
) STRICT;

-- What was different between two readings. Each is an event too, with its kind as the connection, so
-- it goes to an agent like every other message. `closed` means that no words of others are in it. What
-- an entry said and who wrote it stays as it was in that reading, because it can be edited later.
-- `action` is what Orchard did itself and what this came of, so it is no news from a stranger.
-- `request` is there if this says how one ended, and `link` is then that of its run.
CREATE TABLE IF NOT EXISTS artifact_news (
    space TEXT NOT NULL,
    seq INTEGER NOT NULL,
    artifact TEXT NOT NULL,
    event TEXT NOT NULL,
    says TEXT NOT NULL,
    reading INTEGER NOT NULL,
    version TEXT NOT NULL,
    at INTEGER NOT NULL,
    closed INTEGER NOT NULL CHECK (closed IN (0, 1)),
    was TEXT CHECK (json_valid(was)),
    is_now TEXT CHECK (json_valid(is_now)),
    entry TEXT,
    sort TEXT,
    text TEXT,
    about TEXT,
    by_id TEXT,
    by_name TEXT,
    written_at TEXT,
    link TEXT,
    place TEXT,
    reply_to TEXT,
    edited INTEGER NOT NULL CHECK (edited IN (0, 1)),
    -- The entry is about an older version, so it ends no wait.
    older INTEGER NOT NULL CHECK (older IN (0, 1)),
    action TEXT,
    request TEXT CHECK (json_valid(request)),
    PRIMARY KEY (space, seq),
    CHECK ((entry IS NULL) = (sort IS NULL) AND (entry IS NULL) = (text IS NULL)),
    FOREIGN KEY (space, seq) REFERENCES events (space, seq),
    FOREIGN KEY (space, artifact) REFERENCES artifacts (space, id)
) STRICT;

CREATE INDEX IF NOT EXISTS artifact_news_by_artifact ON artifact_news (space, artifact, seq);

-- What an artifact is for a task. `wants` has the events that come otherwise than the kind suggests.
-- `phase` is there if only that one gets its news. `confirmed` means that the owner linked it or saw
-- it, and rules count only then. `number` goes up with each change. `batches` counts how often words
-- of others went to an agent by themselves since the owner did something about it. `who` is the action
-- if one made the artifact, and that link waits for the owner too.
CREATE TABLE IF NOT EXISTS artifact_links (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    artifact TEXT NOT NULL,
    task TEXT NOT NULL,
    role TEXT NOT NULL,
    wants TEXT NOT NULL CHECK (json_valid(wants)),
    phase TEXT,
    by TEXT NOT NULL CHECK (by IN ('owner', 'agent', 'lead')),
    who TEXT NOT NULL,
    confirmed INTEGER NOT NULL CHECK (confirmed IN (0, 1)),
    number INTEGER NOT NULL DEFAULT 1,
    at INTEGER NOT NULL,
    batches INTEGER NOT NULL DEFAULT 0,
    ended INTEGER,
    -- A merge or a gap can concern just one task using a shared deployment.
    deploy_after INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (space, id),
    FOREIGN KEY (space, artifact) REFERENCES artifacts (space, id),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id),
    FOREIGN KEY (space, phase) REFERENCES phases (space, id)
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS one_link ON artifact_links (space, artifact, task)
    WHERE ended IS NULL;
CREATE INDEX IF NOT EXISTS links_by_task ON artifact_links (space, task);

-- What Orchard does to an artifact. `input`, `version` and `digest`, which stands for the files of its
-- kind, are what the yes was about, and `words` is how that read then. It is `running` before the
-- program starts, so after a crash it is `unsure`. `operation` lets the source recognize it. `after`
-- is the version that came of it, `entry` what it wrote there and `made` another artifact. `reading` is
-- the one that a draft was decided on, and `done` the one that the action itself made. One that only
-- asked is `asked` for good, and `action_requests` has what came of it. `read` says that
-- a reading came since it ended.
CREATE TABLE IF NOT EXISTS artifact_actions (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    artifact TEXT NOT NULL,
    action TEXT NOT NULL,
    input TEXT NOT NULL CHECK (json_valid(input)),
    version TEXT NOT NULL,
    digest TEXT NOT NULL,
    words TEXT NOT NULL CHECK (json_valid(words)),
    operation TEXT UNIQUE,
    state TEXT NOT NULL CHECK (state IN
        ('asks', 'declined', 'outdated', 'running', 'did', 'asked', 'refused', 'unsure', 'did_not')),
    by TEXT NOT NULL CHECK (by IN ('owner', 'agent', 'lead', 'kind', 'rule')),
    -- The call of the run that proposed it, or the moment.
    proposed_by TEXT,
    moment INTEGER,
    task TEXT,
    why TEXT,
    at INTEGER NOT NULL,
    decided_by TEXT,
    -- The words of the rule that allowed it.
    rule TEXT,
    decided_at INTEGER,
    ended_at INTEGER,
    says TEXT,
    after TEXT,
    entry TEXT,
    made TEXT,
    created INTEGER NOT NULL DEFAULT 0 CHECK (created IN (0,1)),
    again_of TEXT,
    -- Before retries kept the first question open, an ordinary tap could settle it.
    settled_by TEXT,
    reading INTEGER,
    done INTEGER,
    read INTEGER NOT NULL DEFAULT 0 CHECK (read IN (0, 1)),
    -- The action of the kind that its program got, if that is another one than `action`.
    runs TEXT,
    -- What its program was told besides the input.
    settings TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(settings)),
    -- The words of the rule that would have done it, if it only asks because the task came back.
    rests TEXT,
    -- The project of its task was deleted, and another one still has the artifact.
    task_gone INTEGER NOT NULL DEFAULT 0 CHECK (task_gone IN (0, 1)),
    -- It went to the owner because a person has to do it, so nothing but their tap does it.
    kept INTEGER NOT NULL DEFAULT 0 CHECK (kept IN (0, 1)),
    -- Which of the actions that the owner can keep for a person this one that waits for them is. Empty if
    -- nobody knows.
    does TEXT CHECK (json_valid(does)),
    -- Only an unconfirmed link made this rule ask. A refusal still counts when the link ends.
    only_link INTEGER NOT NULL DEFAULT 0 CHECK (only_link IN (0,1)),
    -- NULL for older actions and non-merges. Only final permission changes waiting to sent.
    merge_send TEXT CHECK (merge_send IN ('waiting','sent','stopped')),
    -- A reservation must not replace the grounds of the preceding try.
    merge_grounds TEXT CHECK (json_valid(merge_grounds)),
    PRIMARY KEY (space, id),
    CHECK (state IN ('asks', 'declined', 'outdated') OR (operation IS NOT NULL AND decided_by IS NOT NULL)),
    FOREIGN KEY (space, artifact) REFERENCES artifacts (space, id),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id),
    FOREIGN KEY (space, made) REFERENCES artifacts (space, id),
    FOREIGN KEY (space, again_of) REFERENCES artifact_actions (space, id)
) STRICT;

CREATE INDEX IF NOT EXISTS actions_by_artifact ON artifact_actions (space, artifact);

CREATE INDEX IF NOT EXISTS retries_of_action ON artifact_actions (space, again_of)
    WHERE again_of IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS actions_by_call ON artifact_actions (space, proposed_by)
    WHERE proposed_by IS NOT NULL;
CREATE INDEX IF NOT EXISTS drafts_of_kinds ON artifact_actions (moment)
    WHERE moment IS NOT NULL AND state = 'asks';

-- The right to move one flag by the steps of an approved design, and where that is, see decision 020.
-- `turn` goes up with each change of it, so whoever read outside before that decides nothing.
CREATE TABLE IF NOT EXISTS rollouts (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    task TEXT NOT NULL,
    publication INTEGER NOT NULL,
    -- The newest design when it was approved. A later one holds the steps.
    newest INTEGER NOT NULL,
    artifact TEXT NOT NULL,
    place TEXT,
    -- The artifacts of its numbers, in the order of the schedule.
    numbers TEXT NOT NULL CHECK (json_valid(numbers)),
    schedule TEXT NOT NULL,
    -- NULL keeps the whole task, including every approval from before a flag could name changes.
    required_lines TEXT CHECK (json_valid(required_lines) OR required_lines IS NULL),
    says TEXT NOT NULL,
    digest TEXT NOT NULL,
    set_by TEXT NOT NULL,
    set_at INTEGER NOT NULL,
    ended TEXT CHECK (ended IN ('done', 'replaced', 'left', 'over')),
    ended_by TEXT,
    ended_at INTEGER,
    turn INTEGER NOT NULL DEFAULT 0,
    -- What Orchard gave last, and what the last look read. Nobody could read it if that is NULL.
    share REAL NOT NULL CHECK (share BETWEEN 0 AND 100),
    seen REAL,
    -- Whether that is what the design says, and not another variant. If it is not, nobody counts as having it.
    as_agreed INTEGER NOT NULL DEFAULT 1 CHECK (as_agreed IN (0, 1)),
    -- The interpretation of this look, and which fields of this kind show the agreed variant.
    seen_look INTEGER,
    expects TEXT,
    since INTEGER NOT NULL,
    read_to INTEGER NOT NULL,
    is_off INTEGER NOT NULL DEFAULT 0 CHECK (is_off IN (0, 1)),
    -- The owner said off since, so what its kind does for that now counts as well.
    off_by_owner INTEGER NOT NULL DEFAULT 0 CHECK (off_by_owner IN (0, 1)),
    next INTEGER NOT NULL DEFAULT 0 CHECK (next IN (0, 1)),
    asked_at INTEGER NOT NULL,
    -- The turn in which the owner paused it, so that nobody ends a newer pause from an old page.
    paused INTEGER,
    -- The change that the owner said is live, if the design names no place.
    is_live TEXT,
    -- What an agent found in the logs, as long as the owner did not answer. The next right takes it over.
    found TEXT,
    -- What it said the last time, and the numbers that this rests on.
    stands TEXT CHECK (json_valid(stands)),
    stands_since INTEGER,
    -- Start of silence for each number, including the time of a report of no traffic.
    missing_since TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(missing_since)),
    measured TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(measured)),
    -- When the owner said yes to the next step, on the one clock.
    next_turn INTEGER,
    -- The step that waited for the owner only because a person opens flags there, see decision 021.
    waited_for REAL,
    PRIMARY KEY (space, id),
    CHECK ((ended IS NULL) = (ended_at IS NULL)),
    FOREIGN KEY (space, task, publication) REFERENCES publications (space, task, number),
    FOREIGN KEY (space, artifact) REFERENCES artifacts (space, id),
    FOREIGN KEY (space, place) REFERENCES artifacts (space, id)
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS rollouts_of_a_flag ON rollouts (space, artifact) WHERE ended IS NULL;
CREATE INDEX IF NOT EXISTS rollouts_by_task ON rollouts (space, task);

-- Each time that Orchard moved a flag. It is open until a reading shows what came of it, and there is
-- one open at a time. Number 0 is the one that was still open when another design was approved, taken over
-- from the right before.
CREATE TABLE IF NOT EXISTS rollout_moves (
    space TEXT NOT NULL,
    rollout TEXT NOT NULL,
    number INTEGER NOT NULL,
    action TEXT NOT NULL,
    was REAL NOT NULL,
    becomes REAL NOT NULL,
    why TEXT NOT NULL CHECK (json_valid(why)),
    tries INTEGER NOT NULL DEFAULT 1,
    at INTEGER NOT NULL,
    seen_at INTEGER,
    closed INTEGER NOT NULL DEFAULT 0 CHECK (closed IN (0, 1)),
    PRIMARY KEY (space, rollout, number),
    FOREIGN KEY (space, rollout) REFERENCES rollouts (space, id),
    FOREIGN KEY (space, action) REFERENCES artifact_actions (space, id)
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS one_open_move ON rollout_moves (space, rollout) WHERE closed = 0;

-- The Host knows this from the kind before a first reply. Losing the kind must
-- not make a deployment disappear from a wait.
CREATE TABLE IF NOT EXISTS deployment_kinds (
    space TEXT NOT NULL,
    kind TEXT NOT NULL,
    PRIMARY KEY (space, kind)
) STRICT;

-- A flag need not have a schedule. A deployment can be shared by several schedules.
-- A reply on its way when the Host stopped or the task came back cannot count.
CREATE TABLE IF NOT EXISTS flag_sources (
    space TEXT NOT NULL,
    artifact TEXT NOT NULL,
    is_flag INTEGER NOT NULL,
    after_look INTEGER NOT NULL DEFAULT 0,
    look INTEGER,
    share REAL,
    PRIMARY KEY (space, artifact),
    FOREIGN KEY (space, artifact) REFERENCES artifacts (space, id) ON DELETE CASCADE
) STRICT;

-- What is left to do once everyone has a flag: out of the code, live without it, and gone at its source.
-- One for each rollout whose design wants that, from its approval on. The task is not done before it is
-- over. Rollouts of tasks that were done before Orchard knew this have none, so those stay done.
CREATE TABLE IF NOT EXISTS flag_ends (
    space TEXT NOT NULL,
    rollout TEXT NOT NULL,
    -- Since when everyone has it, also while the last step goes on. NULL before that, and while somebody gets
    -- something else.
    since INTEGER,
    -- What was read of the flag since somebody last asked about its end, as texts of its fields. It is written in
    -- the step that keeps a reading, so nobody misses that somebody turned it back for a moment.
    readings TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(readings)),
    -- When the owner let an agent take it out of the code, and the accepted result from before.
    begun INTEGER,
    begun_by TEXT,
    was TEXT,
    -- The result of that change once it is merged, and its commit. That is '' if nobody saw which.
    result TEXT,
    merged TEXT,
    -- How often somebody had said by then that this result is not merged. After one more, what the owner said
    -- about it counts no more, also if it is merged again.
    noes INTEGER NOT NULL DEFAULT 0,
    -- The last absence, and the last look begun before a decision, attempt, deployment or return.
    -- Only a later look is current. Older data has no proof of absence.
    gone_look INTEGER,
    after_look INTEGER NOT NULL DEFAULT 0,
    -- The places where it ran at some time.
    ran TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(ran)),
    -- The owner said that it runs, because no place can say so.
    is_live INTEGER NOT NULL DEFAULT 0 CHECK (is_live IN (0, 1)),
    -- The files that still have its name. NULL if nobody could look.
    names TEXT CHECK (json_valid(names)),
    -- What the page showed the last time. A tap has to bring back exactly this.
    shown TEXT NOT NULL DEFAULT '',
    over TEXT CHECK (over IN ('gone', 'kept', 'replaced')),
    over_at INTEGER,
    over_by TEXT,
    why TEXT,
    PRIMARY KEY (space, rollout),
    CHECK ((over IS NULL) = (over_at IS NULL)),
    CHECK ((begun IS NULL) = (was IS NULL)),
    CHECK (merged IS NULL OR begun IS NOT NULL),
    CHECK (over IS NOT 'kept' OR (why <> '' AND over_by IS NOT NULL)),
    FOREIGN KEY (space, rollout) REFERENCES rollouts (space, id)
) STRICT;

-- Each time that somebody tapped to delete a flag. It is saved before anything is sent.
CREATE TABLE IF NOT EXISTS flag_deletes (
    space TEXT NOT NULL,
    rollout TEXT NOT NULL,
    number INTEGER NOT NULL,
    action TEXT NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY (space, rollout, number),
    FOREIGN KEY (space, rollout) REFERENCES flag_ends (space, rollout),
    FOREIGN KEY (space, action) REFERENCES artifact_actions (space, id)
) STRICT;

-- Nobody but the owner deletes a flag, whatever a rule or a right says. The store asks for a tap, and
-- this holds even if somebody forgets that there.
CREATE TRIGGER IF NOT EXISTS only_the_owner_deletes BEFORE INSERT ON flag_deletes
WHEN NOT EXISTS (SELECT 1 FROM artifact_actions x WHERE x.space = new.space AND x.id = new.action
    AND x.by = 'owner' AND x.decided_by IS NOT NULL AND x.rule IS NULL AND x.proposed_by IS NULL
    AND x.moment IS NULL) BEGIN
    SELECT RAISE(ABORT, 'only the owner deletes a flag');
END;

-- Who gets the words of a log in a project. `provider` is the kind of its account, with the mark of its
-- settings if that is paid by use. It holds for every flag there, until it is taken back.
CREATE TABLE IF NOT EXISTS logs_go_to (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    project TEXT NOT NULL,
    artifact TEXT NOT NULL,
    provider TEXT NOT NULL,
    at INTEGER NOT NULL,
    by TEXT NOT NULL,
    ended_at INTEGER,
    ended_by TEXT,
    CHECK ((ended_at IS NULL) = (ended_by IS NULL)),
    FOREIGN KEY (space, project) REFERENCES projects (space, id),
    FOREIGN KEY (space, artifact) REFERENCES artifacts (space, id)
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS one_logs_go_to ON logs_go_to (space, project, artifact, provider)
    WHERE ended_at IS NULL;

-- The agent that reads a log before each step of a flag, as the owner approved it. All of its runs are in
-- `phase`. `waits_since` is since when only the logs keep the flag from going up.
CREATE TABLE IF NOT EXISTS log_readers (
    space TEXT NOT NULL,
    rollout TEXT NOT NULL,
    phase TEXT NOT NULL,
    artifact TEXT NOT NULL,
    account TEXT NOT NULL,
    model TEXT,
    effort TEXT,
    person TEXT,
    sign_outs INTEGER,
    known_as TEXT,
    waits_since INTEGER,
    -- A step given to the owner stays there after they lift the setting.
    kept INTEGER NOT NULL DEFAULT 0 CHECK (kept IN (0,1)),
    PRIMARY KEY (space, rollout),
    UNIQUE (space, phase),
    FOREIGN KEY (space, rollout) REFERENCES rollouts (space, id),
    FOREIGN KEY (space, phase) REFERENCES phases (space, id),
    FOREIGN KEY (space, artifact) REFERENCES artifacts (space, id),
    FOREIGN KEY (space, account) REFERENCES accounts (space, id)
) STRICT;

-- Each try to hear what the logs say of one step, which is a share and since when it counts. Without a
-- `generation` no agent started. Nobody answered yet while `says` is NULL. The logs themselves are
-- nowhere here.
CREATE TABLE IF NOT EXISTS log_readings (
    space TEXT NOT NULL,
    rollout TEXT NOT NULL,
    number INTEGER NOT NULL,
    share REAL NOT NULL,
    since INTEGER NOT NULL,
    read_to INTEGER NOT NULL,
    generation INTEGER,
    says TEXT CHECK (says IN ('clear', 'found', 'cannot_tell')),
    words TEXT NOT NULL DEFAULT '',
    -- Since when it stands like this.
    at INTEGER NOT NULL,
    tries INTEGER NOT NULL,
    PRIMARY KEY (space, rollout, number),
    CHECK (generation IS NOT NULL OR says = 'cannot_tell'),
    FOREIGN KEY (space, rollout) REFERENCES log_readers (space, rollout)
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS one_reading_of_a_run ON log_readings (space, rollout, generation);
CREATE UNIQUE INDEX IF NOT EXISTS one_open_reading ON log_readings (space, rollout) WHERE says IS NULL;

-- An answer counts for one step and its time. Whoever changes these or turns the flag off stops the agent
-- with that, and the Host ends its process like that of a Lead whose time is up.
CREATE TRIGGER IF NOT EXISTS logs_of_another_step AFTER UPDATE OF ended, share, since, is_off ON rollouts
WHEN (new.ended, new.share, new.since, new.is_off) IS NOT (old.ended, old.share, old.since, old.is_off) BEGIN
    INSERT INTO run_deadlines (space, phase, generation, at)
        SELECT w.space, w.phase, w.generation, unixepoch() FROM log_readers l
        JOIN workers w ON w.space = l.space AND w.phase = l.phase AND w.state = 'active'
        WHERE l.space = new.space AND l.rollout = new.id
        ON CONFLICT DO UPDATE SET at = min(at, excluded.at);
    UPDATE workers SET state = 'fenced' WHERE space = new.space AND state = 'active' AND phase =
        (SELECT phase FROM log_readers WHERE space = new.space AND rollout = new.id);
END;

-- What an agent found in the logs waits for a yes to the next step, or for another share.
CREATE TRIGGER IF NOT EXISTS found_is_answered AFTER UPDATE OF share, next ON rollouts
WHEN new.share <> old.share OR new.next > old.next BEGIN
    UPDATE rollouts SET found = NULL WHERE space = new.space AND id = new.id AND found IS NOT NULL;
    UPDATE log_readers SET kept = 0 WHERE space = new.space AND rollout = new.id AND kept = 1;
END;

-- A draft is for the version that it was written for, and for a task that still has the artifact.
CREATE TRIGGER IF NOT EXISTS drafts_of_other_version AFTER UPDATE OF version, gone ON artifacts
WHEN new.version <> old.version OR new.gone > old.gone BEGIN
    UPDATE artifact_actions SET state = 'outdated', why = iif(new.gone = 1,
        'It is not there any more.', 'It has changed since.')
    WHERE space = new.space AND artifact = new.id AND state = 'asks'
        AND (new.gone = 1 OR version <> new.version);
END;

CREATE TRIGGER IF NOT EXISTS drafts_without_link AFTER UPDATE OF ended ON artifact_links
WHEN new.ended IS NOT NULL AND old.ended IS NULL BEGIN
    UPDATE artifact_actions SET state = 'outdated', why = 'It is no longer linked to this task.'
    WHERE space = new.space AND artifact = new.artifact AND task = new.task AND state = 'asks';
END;

-- What was done is a new reading, also if its source shows no difference. So whoever decided on an
-- earlier one did not know of it.
CREATE TRIGGER IF NOT EXISTS action_did AFTER UPDATE OF state ON artifact_actions
WHEN new.state IN ('did', 'asked') AND old.state NOT IN ('did', 'asked') BEGIN
    UPDATE artifacts SET reading = reading + 1 WHERE space = new.space AND id = new.artifact;
    UPDATE artifact_actions SET done = (SELECT reading FROM artifacts
        WHERE space = new.space AND id = new.artifact) WHERE space = new.space AND id = new.id;
END;

-- The yes to what is there after something was a draft, for exactly `version`, and only until it was made
-- a draft more often than `again`. `by` is what gave it, and only 'owner' counts now. `names` has what the owner read that rules do there from then on, and `action`
-- is there if the tap that ended the draft was the yes. `ended` says why one counts no longer, and nothing
-- brings it back.
CREATE TABLE IF NOT EXISTS draft_yeses (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    artifact TEXT NOT NULL,
    version TEXT NOT NULL,
    again INTEGER NOT NULL,
    by TEXT NOT NULL,
    who TEXT NOT NULL,
    names TEXT NOT NULL CHECK (json_valid(names)),
    action TEXT,
    at INTEGER NOT NULL,
    ended TEXT,
    FOREIGN KEY (space, artifact) REFERENCES artifacts (space, id),
    FOREIGN KEY (space, action) REFERENCES artifact_actions (space, id)
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS one_draft_yes ON draft_yeses (space, artifact) WHERE ended IS NULL;

-- Drafts that no other row can tell of: their project was deleted, or Orchard's own one was found
-- otherwise than it was sent. `mark` is a hash, so nobody can read from it what that was.
CREATE TABLE IF NOT EXISTS drafts_known (
    space TEXT NOT NULL,
    mark TEXT NOT NULL,
    PRIMARY KEY (space, mark)
) STRICT;

-- With each look, because one that was found can go out again. While it is on its way nothing is said about it.
CREATE TRIGGER IF NOT EXISTS artifacts_newest_sent AFTER UPDATE OF version ON artifacts BEGIN
    UPDATE artifacts SET newest_sent = s.id
    FROM (SELECT max(rowid) AS number, id FROM sendings
        WHERE space = new.space AND commit_id = new.version AND state <> 'sending') s
    WHERE space = new.space AND artifacts.id = new.id AND s.number > coalesce(
        (SELECT k.rowid FROM sendings k WHERE k.space = new.space AND k.id = new.newest_sent), 0);
END;

CREATE TRIGGER IF NOT EXISTS draft_yes_not_done AFTER UPDATE OF state ON artifact_actions
WHEN new.state IN ('refused', 'did_not') BEGIN
    UPDATE draft_yeses SET ended = 'not_done'
    WHERE space = new.space AND action = new.id AND ended IS NULL;
END;

-- An action that only asks for something, and what came of it. It is `sending` from the step on that
-- lets its program start, and `seen` has the runs that its kind showed before. `later` says how to
-- tell the outcome. `also` are other parts that failed. `bound` is what let it happen, and a next try
-- needs the same. `stopped` says why Orchard does not ask again by itself. `replaced` says that there
-- is a newer one. A later commit waits for one that `holds`. All times are Unix milliseconds.
CREATE TABLE IF NOT EXISTS action_requests (
    space TEXT NOT NULL,
    action TEXT NOT NULL,
    artifact TEXT NOT NULL,
    name TEXT NOT NULL,
    version TEXT NOT NULL,
    later TEXT NOT NULL CHECK (json_valid(later)),
    holds INTEGER NOT NULL CHECK (holds IN (0, 1)),
    seen TEXT NOT NULL CHECK (json_valid(seen)),
    state TEXT NOT NULL CHECK (state IN
        ('sending', 'asked', 'running', 'happened', 'failed', 'no_answer')),
    run TEXT,
    outcome TEXT,
    link TEXT,
    also TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(also)),
    why TEXT,
    stopped TEXT,
    bound TEXT NOT NULL CHECK (json_valid(bound)),
    asked_at INTEGER,
    until INTEGER,
    ended_at INTEGER,
    next_at INTEGER,
    -- A tap of the owner began to count anew with it.
    new_count INTEGER NOT NULL CHECK (new_count IN (0, 1)),
    -- Restore the earlier request and its due time if a hold stops this one before sending.
    previous_try TEXT CHECK (json_valid(previous_try)),
    -- The agent knows that the next try waits for something else.
    told INTEGER NOT NULL DEFAULT 0 CHECK (told IN (0, 1)),
    replaced INTEGER NOT NULL DEFAULT 0 CHECK (replaced IN (0, 1)),
    PRIMARY KEY (space, action),
    FOREIGN KEY (space, action) REFERENCES artifact_actions (space, id),
    FOREIGN KEY (space, artifact) REFERENCES artifacts (space, id),
    CHECK (next_at IS NULL OR (state = 'failed' AND stopped IS NULL)),
    CHECK (state NOT IN ('asked', 'running', 'no_answer') OR (asked_at IS NOT NULL AND until IS NOT NULL))
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS one_request ON action_requests (space, artifact, name)
    WHERE replaced = 0;

-- One that ends a draft only by asking for it keeps its state, so its yes ends here if nothing came of it.
CREATE TRIGGER IF NOT EXISTS draft_yes_not_happened AFTER UPDATE OF state ON action_requests
WHEN new.state = 'failed' BEGIN
    UPDATE draft_yeses SET ended = 'not_done'
    WHERE space = new.space AND action = new.action AND ended IS NULL;
END;

-- Its end is a reading of its own too, or an agent could wait for one that it saw before.
CREATE TRIGGER IF NOT EXISTS request_ended AFTER UPDATE OF state ON action_requests
WHEN new.state IN ('happened', 'failed', 'no_answer') AND old.state NOT IN ('sending', new.state) BEGIN
    UPDATE artifacts SET reading = reading + 1 WHERE space = new.space AND id = new.artifact;
    UPDATE artifact_actions SET done = (SELECT reading FROM artifacts
        WHERE space = new.space AND id = new.artifact) WHERE space = new.space AND id = new.action;
END;

-- A request that went through counts even if its answer comes later.
CREATE VIEW IF NOT EXISTS action_attempts AS
SELECT space, id, artifact, action, input, again_of, state, state IN ('did', 'asked') AS went_through,
    coalesce(decided_at, at) AS attempted, rowid AS turn
FROM artifact_actions;

-- Recovery may rule out an intermediate try after its retry succeeded.
-- Only when every later try did nothing does the earlier question return.
CREATE VIEW IF NOT EXISTS open_actions AS
SELECT x.space, x.id, x.artifact, x.action, x.state, x.task FROM artifact_actions x
WHERE x.state IN ('asks', 'running') OR (x.state = 'unsure' AND x.settled_by IS NULL AND NOT EXISTS (
    WITH RECURSIVE retries(id, state, went_through) AS (
        SELECT id, state, went_through FROM action_attempts
            WHERE space = x.space AND again_of = x.id
        UNION
        SELECT y.id, y.state, y.went_through
            FROM retries r JOIN action_attempts y ON y.space = x.space AND y.again_of = r.id
    )
    SELECT 1 FROM retries WHERE went_through OR state IN ('running', 'unsure')))
OR (x.state = 'asked' AND EXISTS (SELECT 1 FROM action_requests r WHERE r.space = x.space
    AND r.action = x.id AND r.replaced = 0 AND r.state IN ('asked', 'running', 'no_answer')));

-- A broken program can end before the last permission. It has spent no merge
-- try, but starting it over must still have a limit. Only the last failure asks.
CREATE TABLE IF NOT EXISTS merge_failures (
    space TEXT NOT NULL,
    artifact TEXT NOT NULL,
    action TEXT NOT NULL,
    version TEXT NOT NULL,
    last TEXT NOT NULL,
    failures INTEGER NOT NULL CHECK (failures BETWEEN 1 AND 3),
    next_at INTEGER,
    PRIMARY KEY (space, artifact, action, version),
    FOREIGN KEY (space, last) REFERENCES artifact_actions (space, id) ON DELETE CASCADE
) STRICT;

-- Those that only the owner can bring on. A merge that somebody holds asks for nothing until that ends.
CREATE VIEW IF NOT EXISTS actions_for_owner AS
WITH questions(space,id,artifact,interrupted) AS (
    SELECT space,id,artifact,0 FROM open_actions WHERE state IN ('asks','unsure')
    UNION ALL
    SELECT space,last,artifact,1 FROM merge_failures WHERE next_at IS NULL
    UNION ALL
    SELECT r.space,r.action,r.artifact,0 FROM action_requests r
    JOIN artifacts a ON a.space=r.space AND a.id=r.artifact
    WHERE r.replaced=0 AND (r.state='no_answer'
        OR (r.state='failed' AND r.stopped='last_try'
            AND ((a.gone=0 AND a.version=r.version) OR a.older_held=1)))
)
SELECT q.space,q.id,q.artifact FROM questions q
JOIN artifact_actions x ON x.space=q.space AND x.id=q.id
JOIN artifacts a ON a.space=q.space AND a.id=q.artifact
-- A missing answer still needs reconciliation, even when the source disappeared.
WHERE x.state='unsure' OR EXISTS (SELECT 1 FROM action_requests r
    WHERE r.space=x.space AND r.action=x.id AND (r.state='no_answer' OR a.older_held=1))
OR NOT (q.interrupted OR EXISTS (SELECT 1 FROM json_each(x.does) WHERE value='merge'))
OR (a.gone=0 AND a.version=x.version AND coalesce(a.fields->>'state','') NOT IN ('closed','merged')
    AND NOT x.task_gone AND EXISTS (
        SELECT 1 FROM artifact_links l JOIN tasks t ON t.space=l.space AND t.id=l.task
        WHERE l.space=a.space AND l.artifact=a.id AND l.ended IS NULL AND (x.task IS NULL OR x.task=t.id)
        AND NOT EXISTS (SELECT 1 FROM archived_projects p WHERE p.space=t.space AND p.project=t.project)
        AND NOT EXISTS (SELECT 1 FROM drops d WHERE d.space=t.space AND d.task=t.id AND d.taken_up IS NULL))
    AND NOT (a.hold IS 'yes'
        OR EXISTS (SELECT 1 FROM needs_person n
            WHERE n.space = a.space AND n.ended_at IS NULL AND (n.artifact = a.id
                OR n.artifact IN (SELECT s.other FROM same_changes s WHERE s.space = a.space AND s.artifact = a.id)))
        -- The same as `STILL_READ` in `holds.rs`.
        OR EXISTS (SELECT 1 FROM artifacts o JOIN artifact_links l ON l.space = o.space AND l.artifact = o.id
            JOIN tasks t ON t.space = l.space AND t.id = l.task
            WHERE o.space = a.space AND o.hold = 'yes' AND o.gone = 0
            AND o.id IN (SELECT s.other FROM same_changes s WHERE s.space = a.space AND s.artifact = a.id)
            AND l.ended IS NULL
            AND NOT EXISTS (SELECT 1 FROM archived_projects p
                WHERE p.space = t.space AND p.project = t.project)
            AND NOT EXISTS (SELECT 1 FROM drops d
                WHERE d.space = t.space AND d.task = t.id AND d.taken_up IS NULL))));

-- Who may trigger an action without a tap of the owner. `choice` is what has to hold and what each
-- input may be, and `says` the same in words. An exception is for one task or one artifact, and the
-- narrowest that is in force counts. `digest` stands for the files that the owner said it about.
-- `lead_account` is that of the Lead who may, so the right ends with that Lead, as in `who_accepts`. A
-- rule never changes and its number is never used again. All times are Unix milliseconds.
-- `binds` is only there for one that opens something new: the place, its readers, the author and
-- everything else that the sentence named. `turn` is when it was given on the one `clock`, because two
-- times can be the same.
CREATE TABLE IF NOT EXISTS action_rules (
    space TEXT NOT NULL,
    project TEXT NOT NULL,
    number INTEGER NOT NULL CHECK (number > 0),
    kind TEXT NOT NULL,
    action TEXT NOT NULL,
    task TEXT,
    artifact TEXT,
    who TEXT NOT NULL CHECK (who IN ('owner', 'lead', 'worker', 'by_itself')),
    choice TEXT NOT NULL CHECK (json_valid(choice)),
    says TEXT NOT NULL,
    digest TEXT NOT NULL,
    lead_account TEXT,
    set_by TEXT NOT NULL,
    set_at INTEGER NOT NULL,
    ended_by TEXT,
    ended_at INTEGER,
    binds TEXT CHECK (json_valid(binds)),
    turn INTEGER,
    PRIMARY KEY (space, project, number),
    FOREIGN KEY (space, project) REFERENCES projects (space, id),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id),
    FOREIGN KEY (space, artifact) REFERENCES artifacts (space, id),
    CHECK (task IS NULL OR artifact IS NULL),
    CHECK ((who = 'lead') = (lead_account IS NOT NULL)),
    CHECK ((ended_by IS NULL) = (ended_at IS NULL))
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS one_action_rule ON action_rules
    (space, project, kind, action, coalesce(task, ''), coalesce(artifact, ''))
    WHERE ended_at IS NULL AND binds IS NULL;

CREATE UNIQUE INDEX IF NOT EXISTS one_create_rule ON action_rules (space, project)
    WHERE ended_at IS NULL AND binds IS NOT NULL;

-- What a rule only asks, because the task came back, rests on that rule, on its kind as the owner agreed to it and on
-- what is different there for the owner. The same step that changes one of them takes the question back, so nobody
-- says yes to words that count no more. The next look asks anew, with those that count then.
-- A rule for another task or artifact changes nothing here, and neither does one that a narrower one comes before.
CREATE TRIGGER IF NOT EXISTS asked_by_other_rule AFTER INSERT ON action_rules BEGIN
    UPDATE artifact_actions SET rests = iif(by = 'rule', rests, ''), state = iif(by = 'rule', 'outdated', state),
        why = iif(by = 'rule', 'Your rule is a different one now.', why),
        ended_at = iif(by = 'rule', CAST(unixepoch('subsec') * 1000 AS INTEGER), ended_at)
    WHERE space = new.space AND state = 'asks' AND rests IS NOT NULL AND action = new.action
        AND (new.task IS NULL OR new.task = task) AND (new.artifact IS NULL OR new.artifact = artifact)
        AND task IN (SELECT id FROM tasks WHERE space = new.space AND project = new.project)
        AND artifact IN (SELECT id FROM artifacts WHERE space = new.space AND kind = new.kind)
        AND NOT EXISTS (SELECT 1 FROM action_rules r WHERE r.space = new.space AND r.project = new.project
            AND r.kind = new.kind AND r.action = new.action AND r.ended_at IS NULL AND r.binds IS NULL
            AND (r.task IS NULL OR r.task = artifact_actions.task)
            AND (r.artifact IS NULL OR r.artifact = artifact_actions.artifact)
            AND (r.artifact IS NULL, r.task IS NULL) < (new.artifact IS NULL, new.task IS NULL));
END;

CREATE TRIGGER IF NOT EXISTS asked_by_ended_rule AFTER UPDATE OF ended_at ON action_rules
WHEN new.ended_at IS NOT NULL AND old.ended_at IS NULL BEGIN
    UPDATE artifact_actions SET rests = iif(by = 'rule', rests, ''), state = iif(by = 'rule', 'outdated', state),
        why = iif(by = 'rule', 'Your rule is a different one now.', why),
        ended_at = iif(by = 'rule', CAST(unixepoch('subsec') * 1000 AS INTEGER), ended_at)
    WHERE space = new.space AND state = 'asks' AND rests IS NOT NULL AND action = new.action
        AND (new.task IS NULL OR new.task = task) AND (new.artifact IS NULL OR new.artifact = artifact)
        AND task IN (SELECT id FROM tasks WHERE space = new.space AND project = new.project)
        AND artifact IN (SELECT id FROM artifacts WHERE space = new.space AND kind = new.kind)
        AND NOT EXISTS (SELECT 1 FROM action_rules r WHERE r.space = new.space AND r.project = new.project
            AND r.kind = new.kind AND r.action = new.action AND r.ended_at IS NULL AND r.binds IS NULL
            AND (r.task IS NULL OR r.task = artifact_actions.task)
            AND (r.artifact IS NULL OR r.artifact = artifact_actions.artifact)
            AND (r.artifact IS NULL, r.task IS NULL) < (new.artifact IS NULL, new.task IS NULL));
END;

-- The same for the right to open something. The two sentences are those of `CameBack::says`.
CREATE TRIGGER IF NOT EXISTS asked_by_ended_right AFTER UPDATE OF ended_at ON action_rules
WHEN new.ended_at IS NOT NULL AND old.ended_at IS NULL AND new.binds IS NOT NULL BEGIN
    UPDATE create_wishes SET problem = iif(by <> 'rule' AND state = 'open',
            'An agent asked for this while your rules rested, so it waits for you.', ''),
        ended_by = iif(by = 'rule' AND state = 'open', 'rule', ended_by),
        ended_at = iif(by = 'rule' AND state = 'open', CAST(unixepoch('subsec') * 1000 AS INTEGER), ended_at),
        state = iif(by = 'rule' AND state = 'open', 'replaced', state)
    WHERE space = new.space AND task IN (SELECT id FROM tasks WHERE space = new.space AND project = new.project)
        AND problem IN ('You took this task up again, so your rules ask you first.',
            'You opened the initiative of this task again, so your rules ask you first.');
END;

CREATE TRIGGER IF NOT EXISTS asked_before_other_yes AFTER UPDATE OF ended_at ON kind_yes
WHEN new.ended_at IS NOT NULL AND old.ended_at IS NULL BEGIN
    UPDATE artifact_actions SET rests = iif(by = 'rule', rests, ''), state = iif(by = 'rule', 'outdated', state),
        why = iif(by = 'rule', 'What its kind does was decided anew.', why),
        ended_at = iif(by = 'rule', CAST(unixepoch('subsec') * 1000 AS INTEGER), ended_at)
    WHERE space = new.space AND state = 'asks' AND rests IS NOT NULL
        AND artifact IN (SELECT id FROM artifacts WHERE space = new.space AND kind = new.kind);
    UPDATE create_wishes SET problem = iif(by <> 'rule' AND state = 'open',
            'An agent asked for this while your rules rested, so it waits for you.', ''),
        ended_by = iif(by = 'rule' AND state = 'open', 'rule', ended_by),
        ended_at = iif(by = 'rule' AND state = 'open', CAST(unixepoch('subsec') * 1000 AS INTEGER), ended_at),
        state = iif(by = 'rule' AND state = 'open', 'replaced', state)
    WHERE space = new.space AND task IN (SELECT t.id FROM tasks t JOIN action_rules r ON r.space = t.space
            AND r.project = t.project WHERE t.space = new.space AND r.kind = new.kind AND r.binds IS NOT NULL
            AND r.ended_at IS NULL)
        AND problem IN ('You took this task up again, so your rules ask you first.',
            'You opened the initiative of this task again, so your rules ask you first.');
END;

CREATE TRIGGER IF NOT EXISTS asked_before_override AFTER INSERT ON kind_overrides BEGIN
    UPDATE artifact_actions SET rests = iif(by = 'rule', rests, ''), state = iif(by = 'rule', 'outdated', state),
        why = iif(by = 'rule', 'What its kind does was decided anew.', why),
        ended_at = iif(by = 'rule', CAST(unixepoch('subsec') * 1000 AS INTEGER), ended_at)
    WHERE space = new.space AND state = 'asks' AND rests IS NOT NULL
        AND artifact IN (SELECT id FROM artifacts WHERE space = new.space AND kind = new.kind);
    UPDATE create_wishes SET problem = iif(by <> 'rule' AND state = 'open',
            'An agent asked for this while your rules rested, so it waits for you.', ''),
        ended_by = iif(by = 'rule' AND state = 'open', 'rule', ended_by),
        ended_at = iif(by = 'rule' AND state = 'open', CAST(unixepoch('subsec') * 1000 AS INTEGER), ended_at),
        state = iif(by = 'rule' AND state = 'open', 'replaced', state)
    WHERE space = new.space AND task IN (SELECT t.id FROM tasks t JOIN action_rules r ON r.space = t.space
            AND r.project = t.project WHERE t.space = new.space AND r.kind = new.kind AND r.binds IS NOT NULL
            AND r.ended_at IS NULL)
        AND problem IN ('You took this task up again, so your rules ask you first.',
            'You opened the initiative of this task again, so your rules ask you first.');
END;

CREATE TRIGGER IF NOT EXISTS asked_before_ended_override AFTER UPDATE OF ended_at ON kind_overrides
WHEN new.ended_at IS NOT NULL AND old.ended_at IS NULL BEGIN
    UPDATE artifact_actions SET rests = iif(by = 'rule', rests, ''), state = iif(by = 'rule', 'outdated', state),
        why = iif(by = 'rule', 'What its kind does was decided anew.', why),
        ended_at = iif(by = 'rule', CAST(unixepoch('subsec') * 1000 AS INTEGER), ended_at)
    WHERE space = new.space AND state = 'asks' AND rests IS NOT NULL
        AND artifact IN (SELECT id FROM artifacts WHERE space = new.space AND kind = new.kind);
    UPDATE create_wishes SET problem = iif(by <> 'rule' AND state = 'open',
            'An agent asked for this while your rules rested, so it waits for you.', ''),
        ended_by = iif(by = 'rule' AND state = 'open', 'rule', ended_by),
        ended_at = iif(by = 'rule' AND state = 'open', CAST(unixepoch('subsec') * 1000 AS INTEGER), ended_at),
        state = iif(by = 'rule' AND state = 'open', 'replaced', state)
    WHERE space = new.space AND task IN (SELECT t.id FROM tasks t JOIN action_rules r ON r.space = t.space
            AND r.project = t.project WHERE t.space = new.space AND r.kind = new.kind AND r.binds IS NOT NULL
            AND r.ended_at IS NULL)
        AND problem IN ('You took this task up again, so your rules ask you first.',
            'You opened the initiative of this task again, so your rules ask you first.');
END;

-- What the last action rested on that happened by itself, or that the owner did where a rule could do
-- it by itself, so that another version alone never repeats it. `last` is that action. It is `settled`
-- once a reading after it said what it changed itself.
CREATE TABLE IF NOT EXISTS rule_grounds (
    space TEXT NOT NULL,
    artifact TEXT NOT NULL,
    action TEXT NOT NULL,
    grounds TEXT NOT NULL CHECK (json_valid(grounds)),
    last TEXT NOT NULL,
    settled INTEGER NOT NULL CHECK (settled IN (0, 1)),
    PRIMARY KEY (space, artifact, action),
    FOREIGN KEY (space, artifact) REFERENCES artifacts (space, id),
    FOREIGN KEY (space, last) REFERENCES artifact_actions (space, id)
) STRICT;

-- News on its way to a task. It belongs to no phase before an agent takes it. `delivery` is there
-- while one has it, or if one dealt with it. `wakes` ends a wait. `times` is how many agents had it.
CREATE TABLE IF NOT EXISTS link_news (
    space TEXT NOT NULL,
    link TEXT NOT NULL,
    seq INTEGER NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('held', 'waiting', 'given', 'settled', 'dismissed')),
    wakes INTEGER NOT NULL CHECK (wakes IN (0, 1)),
    times INTEGER NOT NULL DEFAULT 0,
    delivery INTEGER,
    PRIMARY KEY (space, link, seq),
    CHECK ((delivery IS NOT NULL) = (state IN ('given', 'settled'))),
    FOREIGN KEY (space, link) REFERENCES artifact_links (space, id),
    FOREIGN KEY (space, seq) REFERENCES artifact_news (space, seq)
) STRICT;

CREATE INDEX IF NOT EXISTS link_news_by_delivery ON link_news (delivery) WHERE delivery IS NOT NULL;

-- An agent ended its run to wait for news. `for_events` is a list of an artifact, the number of the
-- reading that the agent saw, and events. `by_news` says that it ended because of them, and `why` in
-- words what ended it otherwise.
CREATE TABLE IF NOT EXISTS news_waits (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    for_events TEXT NOT NULL CHECK (json_valid(for_events)),
    through INTEGER,
    since INTEGER NOT NULL,
    until INTEGER NOT NULL,
    ended INTEGER,
    by_news INTEGER NOT NULL DEFAULT 0 CHECK (by_news IN (0, 1)),
    why TEXT,
    PRIMARY KEY (space, phase, generation),
    FOREIGN KEY (space, phase, generation) REFERENCES workers (space, phase, generation),
    CHECK (ended IS NOT NULL OR by_news = 0),
    CHECK ((why IS NOT NULL) = (ended IS NOT NULL AND by_news = 0))
) STRICT;

CREATE INDEX IF NOT EXISTS open_news_waits ON news_waits (space) WHERE ended IS NULL;

-- A run that is over dealt with what it saved as handled. The rest goes back, for whoever comes next.
-- Words of others that went by themselves are held again, because the next one can run on another
-- account.
CREATE TRIGGER IF NOT EXISTS news_goes_back AFTER UPDATE OF state ON workers
WHEN old.state = 'active' AND new.state <> 'active' BEGIN
    UPDATE link_news SET delivery = NULL, state = (SELECT iif(d.automatic = 1, 'held', 'waiting')
        FROM deliveries d WHERE d.id = link_news.delivery)
    WHERE state = 'given' AND delivery IN (SELECT d.id FROM deliveries d WHERE d.space = new.space
        AND d.phase = new.phase AND d.generation = new.generation AND d.state = 'leased');
    UPDATE deliveries SET state = 'withdrawn', generation = NULL
    WHERE space = new.space AND phase = new.phase AND generation = new.generation
        AND state = 'leased'
        AND seq IN (SELECT n.seq FROM artifact_news n WHERE n.space = new.space);
END;

-- What a worker ran on and how that ended. `base` is the commit it started from. The process is
-- recorded before it is told to go. `aside_files` is NULL until the Host has looked for edits
-- after the last save, and 0 if there were none. `publication` is 0 for a Lead. `owner_stopped` is
-- set with the tap, so whatever is reported later cannot turn it into another ending. `asked_model`
-- and `asked_effort` are what the owner chose, and not what answered. NULL is what the tool takes by
-- itself. So it is wherever such a choice is kept.
CREATE TABLE IF NOT EXISTS runs (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    account TEXT NOT NULL,
    publication INTEGER NOT NULL,
    base TEXT NOT NULL,
    started_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    process_group INTEGER,
    process_started TEXT,
    ended_at TEXT,
    ending TEXT CHECK (ending IN ('finished', 'asked', 'stopped', 'failed', 'lost')),
    detail TEXT NOT NULL DEFAULT '',
    -- When a usage limit resets, in Unix seconds.
    limited_until INTEGER,
    owner_stopped INTEGER NOT NULL DEFAULT 0 CHECK (owner_stopped IN (0, 1)),
    aside_files INTEGER CHECK (aside_files >= 0),
    aside_ref TEXT,
    asked_model TEXT,
    asked_effort TEXT,
    approved_by INTEGER,
    reported_tokens INTEGER CHECK (reported_tokens >= 0),
    paid_key INTEGER NOT NULL DEFAULT 0,
    charge_micros INTEGER CHECK (charge_micros >= 0),
    -- Missing on older runs. Only a matching identity can confirm those.
    sign_outs INTEGER,
    -- A name given separately by the tool. It follows a wait even across a run without a name.
    allowed_as TEXT,
    -- As in `beforehand`, when the Host launched it. Empty also for a run from before this column.
    signed_in TEXT,
    -- Why it ended without what it was for, see `Reason` in runs.rs. NULL if the owner or Orchard's
    -- rules ended it, if nobody knows, and for a run from before this column.
    reason TEXT CHECK (reason IN ('no_result', 'not_started', 'not_reached', 'limit', 'refused',
        'not_allowed', 'signed_out', 'connection', 'crashed', 'closed', 'lost')),
    -- The run with which the conversation of this one's agent began: itself, or an earlier one if the
    -- same agent goes on. 0 if none is kept. NULL until its agent is about to start, and before this
    -- column. The runs of a Lead and in a thread had none before the owner could interrupt them.
    conversation INTEGER,
    -- The row of `phases` whose run that was, if it is not the one of this run. Then the agent of an
    -- earlier step goes on in this one.
    conversation_in TEXT CHECK (conversation_in IS NULL OR (conversation_in <> phase
        AND conversation IS NOT NULL AND conversation > 0)),
    -- Everything about this step surely arrived there. For the step with which a conversation began, its
    -- `brief` says it.
    read_step INTEGER NOT NULL DEFAULT 0 CHECK (read_step IN (0, 1)),
    -- Why a new agent took over, in the words of same_agent.rs in core.
    new_agent TEXT,
    PRIMARY KEY (space, phase, generation),
    FOREIGN KEY (space, phase, generation) REFERENCES workers (space, phase, generation),
    FOREIGN KEY (space, account) REFERENCES accounts (space, id),
    CHECK ((ended_at IS NULL) = (ending IS NULL)),
    CHECK ((process_group IS NULL) = (process_started IS NULL)),
    CHECK ((aside_ref IS NOT NULL) = (coalesce(aside_files, 0) > 0))
) STRICT;

-- The one version of the design that a review is about: the newest when its run began. A later version
-- was not reviewed, whatever that review says.
CREATE TABLE IF NOT EXISTS design_reviews (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    task TEXT NOT NULL,
    revision INTEGER NOT NULL,
    PRIMARY KEY (space, phase, generation),
    FOREIGN KEY (space, phase, generation) REFERENCES runs (space, phase, generation),
    FOREIGN KEY (space, task, revision) REFERENCES design_versions (space, task, revision)
) STRICT;

CREATE TRIGGER IF NOT EXISTS a_review_is_about_one_design AFTER INSERT ON runs
WHEN EXISTS (SELECT 1 FROM phases p WHERE p.space = new.space AND p.id = new.phase
    AND p.designs = 1 AND p.review = 1)
BEGIN
    INSERT INTO design_reviews (space, phase, generation, task, revision)
    SELECT new.space, new.phase, new.generation, p.task, max(d.revision) FROM phases p
    JOIN design_versions d ON d.space = p.space AND d.task = p.task
    WHERE p.space = new.space AND p.id = new.phase GROUP BY p.task;
END;

-- What the agent whose work was reviewed says became of a finding: with the version of the design that it
-- wrote then, or with the result of its change. It is only its word, and no review. `finding` counts from
-- 1, the heaviest first. What it says later counts instead, and what has no row is open.
CREATE TABLE IF NOT EXISTS finding_answers (
    space TEXT NOT NULL,
    review TEXT NOT NULL,
    finding INTEGER NOT NULL CHECK (finding > 0),
    task TEXT NOT NULL,
    revision INTEGER,
    result TEXT,
    -- NULL if it only answered what the owner asked about it.
    repaired INTEGER CHECK (repaired IN (0, 1)),
    why TEXT NOT NULL CHECK (why <> ''),
    UNIQUE (space, review, finding, revision),
    UNIQUE (space, review, finding, result),
    FOREIGN KEY (space, review) REFERENCES results (space, id),
    FOREIGN KEY (space, task, revision) REFERENCES design_versions (space, task, revision),
    FOREIGN KEY (space, result) REFERENCES results (space, id),
    CHECK ((revision IS NULL) <> (result IS NULL)),
    CHECK (repaired IS NOT NULL OR result IS NOT NULL)
) STRICT;

-- What the owner chose for a finding of the review of a change, each time they sent some of them. The
-- newest counts. `after` is the result of the change that they sent back or opened again with it, so an
-- answer that came with that one or an earlier one is none to this. `words` are theirs. What Orchard
-- sends back by itself has a row too, because an agent answers only what was sent to it, and is never
-- shown as what the owner chose.
CREATE TABLE IF NOT EXISTS finding_choices (
    space TEXT NOT NULL,
    review TEXT NOT NULL,
    finding INTEGER NOT NULL CHECK (finding > 0),
    after TEXT NOT NULL,
    by TEXT NOT NULL CHECK (by IN ('owner', 'orchard')),
    choice TEXT NOT NULL CHECK (choice IN ('follow', 'set_aside', 'ask')),
    words TEXT NOT NULL,
    PRIMARY KEY (space, review, finding, after),
    FOREIGN KEY (space, review) REFERENCES results (space, id),
    FOREIGN KEY (space, after) REFERENCES results (space, id),
    CHECK (choice <> 'ask' OR words <> ''),
    CHECK (by = 'owner' OR words = '')
) STRICT;

CREATE TRIGGER IF NOT EXISTS an_answer_is_about_a_finding BEFORE INSERT ON finding_answers
WHEN new.revision IS NOT NULL AND NOT EXISTS (SELECT 1 FROM design_reviews v JOIN results r
    ON r.space = v.space AND r.phase = v.phase AND r.generation = v.generation
    WHERE v.space = new.space AND v.task = new.task AND r.id = new.review
    AND new.finding <= json_array_length(r.findings))
BEGIN
    SELECT RAISE(ABORT, 'no review of a design of this task has this finding');
END;

CREATE TRIGGER IF NOT EXISTS an_answer_is_about_a_change BEFORE INSERT ON finding_answers
WHEN new.result IS NOT NULL AND NOT EXISTS (
    SELECT 1 FROM results r JOIN phases p ON p.space = r.space AND p.id = r.phase
    JOIN results a ON a.space = r.space AND a.id = new.result
    JOIN phases b ON b.space = a.space AND b.id = a.phase
    WHERE r.space = new.space AND r.id = new.review AND p.task = new.task
    AND p.review = 1 AND p.designs = 0 AND new.finding <= json_array_length(r.findings)
    AND b.task = new.task AND b.read_only = 0)
BEGIN
    SELECT RAISE(ABORT, 'no such finding or result of this change');
END;

-- What an agent and its model said to each other, as far as it is kept. That is at the tool, or in
-- Orchard's private folder, and never here. `began` is the run with which it began.
CREATE TABLE IF NOT EXISTS conversations (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    began INTEGER NOT NULL,
    account TEXT NOT NULL,
    -- A hash of who was signed in to the tool. Empty if it did not say.
    person TEXT,
    -- The tool's own ID for it, as soon as the tool said it.
    session TEXT,
    -- The model that the tool said it asks for, when the conversation began. Not one that only answered
    -- for once, or beside it.
    model TEXT,
    -- Whether the agent has its whole assignment there. `given` says only that Orchard sent every part.
    brief TEXT NOT NULL DEFAULT 'none' CHECK (brief IN ('none', 'given', 'arrived')),
    -- Nothing goes on with one that `leaves`: Orchard removes what is kept of it, also after a crash.
    state TEXT NOT NULL DEFAULT 'kept' CHECK (state IN ('kept', 'leaves', 'gone')),
    PRIMARY KEY (space, phase, began),
    FOREIGN KEY (space, phase, began) REFERENCES runs (space, phase, generation)
) STRICT;

-- No tool gives two of them one ID, so none ever goes on in that of another phase.
CREATE UNIQUE INDEX IF NOT EXISTS one_conversation ON conversations (space, account, session)
    WHERE session IS NOT NULL;

-- When a Lead's run has to be over, in Unix seconds, whether or not it still has a question. A
-- run from before this table has none, and then its start decides.
CREATE TABLE IF NOT EXISTS run_deadlines (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY (space, phase, generation),
    FOREIGN KEY (space, phase, generation) REFERENCES runs (space, phase, generation)
) STRICT;

CREATE TABLE IF NOT EXISTS log_lines (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    n INTEGER NOT NULL CHECK (n > 0),
    generation INTEGER NOT NULL,
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    kind TEXT NOT NULL CHECK (kind IN ('said', 'ran', 'edited', 'orchard', 'problem')),
    text TEXT NOT NULL,
    -- 1 for what the program in the run's closed room printed. Its kind is 'orchard' then. A kind of
    -- its own would need this whole table anew, only for the check above.
    from_room INTEGER NOT NULL DEFAULT 0 CHECK (from_room IN (0, 1)),
    -- 1 if this goes on where the line of kind 'said' before it ended, with nothing between them.
    goes_on INTEGER NOT NULL DEFAULT 0 CHECK (goes_on IN (0, 1)),
    -- What the agent's tool did, in the words of the runner's step.rs. `whole` is there if `step`
    -- leaves out a long text.
    step TEXT CHECK (json_valid(step)),
    whole TEXT CHECK (json_valid(whole)),
    PRIMARY KEY (space, phase, n),
    FOREIGN KEY (space, phase, generation) REFERENCES workers (space, phase, generation)
) STRICT;

-- `point` is the case of the approved design that it is about, in the design's words. `chart` says how to
-- draw its table, as the contract of the tool has it.
CREATE TABLE IF NOT EXISTS evidence (
    id INTEGER PRIMARY KEY,
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    save INTEGER NOT NULL,
    claim TEXT NOT NULL,
    method TEXT NOT NULL,
    observed TEXT NOT NULL,
    point TEXT,
    chart TEXT CHECK (json_valid(chart)),
    UNIQUE (space, phase, save, claim, method, observed),
    FOREIGN KEY (space, phase, save) REFERENCES saves (space, phase, number)
) STRICT;

-- The files that evidence shows, as they were when the worker attached them. `hash` names the bytes, which
-- the Host keeps. `before` is how the same thing looked before the change.
CREATE TABLE IF NOT EXISTS evidence_files (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    evidence INTEGER NOT NULL REFERENCES evidence (id),
    before INTEGER NOT NULL CHECK (before IN (0, 1)),
    name TEXT NOT NULL,
    type TEXT NOT NULL,
    hash TEXT NOT NULL,
    size INTEGER NOT NULL CHECK (size > 0),
    width INTEGER CHECK (width > 0),
    height INTEGER CHECK (height > 0),
    UNIQUE (evidence, before)
) STRICT;

-- The project's checks on one commit, whichever phase saved it. `attempt` goes up with every
-- run, so a late report from an earlier one cannot change a later one.
CREATE TABLE IF NOT EXISTS checks (
    space TEXT NOT NULL,
    project TEXT NOT NULL,
    files TEXT NOT NULL,
    name TEXT NOT NULL,
    attempt INTEGER NOT NULL DEFAULT 0,
    state TEXT NOT NULL DEFAULT 'waiting' CHECK (state IN
        ('waiting', 'running', 'pass', 'fail', 'cancelled', 'skipped', 'unknown')),
    output TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (space, project, files, name),
    FOREIGN KEY (space, project) REFERENCES projects (space, id)
) STRICT;

-- The checks that a task keeps because the owner changed the project's after approving its design.
-- Without a row, the project's count.
CREATE TABLE IF NOT EXISTS task_checks (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    checks TEXT NOT NULL CHECK (json_valid(checks)),
    PRIMARY KEY (space, task),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id)
) STRICT;

CREATE VIEW IF NOT EXISTS checks_of AS
SELECT t.space, t.project, t.id AS task, coalesce(k.checks, j.checks) AS list
FROM tasks t JOIN projects j ON j.space = t.space AND j.id = t.project
LEFT JOIN task_checks k ON k.space = t.space AND k.task = t.id;

-- What a row of `checks` ran or will run. It says nothing about another check of the same name.
-- Without a row, the project's checks never changed since.
CREATE TABLE IF NOT EXISTS check_commands (
    space TEXT NOT NULL,
    project TEXT NOT NULL,
    files TEXT NOT NULL,
    name TEXT NOT NULL,
    item TEXT NOT NULL CHECK (json_valid(item)),
    PRIMARY KEY (space, project, files, name),
    FOREIGN KEY (space, project) REFERENCES projects (space, id)
) STRICT;

-- How the checks of an accepted result stood when another list of checks took their place. Nothing
-- changes it later. `checks` is a JSON list of name, state, attempt and output.
CREATE TABLE IF NOT EXISTS result_checks (
    space TEXT NOT NULL,
    result TEXT NOT NULL,
    checks TEXT NOT NULL CHECK (json_valid(checks)),
    PRIMARY KEY (space, result),
    FOREIGN KEY (space, result) REFERENCES results (space, id)
) STRICT;

-- `superseded` means that this phase or an earlier one was reopened after it, or that the owner
-- told the phase something before deciding it. The next worker proposes again. `review` is the word
-- with which a review ends, see `orchard_core::review`. `findings` is what the review of a pull request
-- found, as `Finding` in results.rs. `outside` is what the review of a change says is outside the approved
-- design: a list of its parts, empty if there is none, and NULL if it did not say. `how_to_try` is how
-- its worker would show it in a browser, as the table of that name has it. Only the owner makes that the
-- project's.
CREATE TABLE IF NOT EXISTS results (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    save INTEGER NOT NULL,
    files TEXT NOT NULL,
    publication INTEGER NOT NULL,
    summary TEXT NOT NULL,
    gaps TEXT NOT NULL CHECK (json_valid(gaps)),
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    decision TEXT CHECK (decision IN ('accepted', 'sent_back')),
    decided_by TEXT,
    decided_at TEXT,
    finished_review INTEGER NOT NULL DEFAULT 0,
    note TEXT NOT NULL DEFAULT '',
    despite_checks INTEGER NOT NULL DEFAULT 0 CHECK (despite_checks IN (0, 1)),
    superseded INTEGER NOT NULL DEFAULT 0 CHECK (superseded IN (0, 1)),
    review TEXT CHECK (review IN ('clear', 'findings')),
    findings TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(findings)),
    how_to_try TEXT CHECK (json_valid(how_to_try)),
    outside TEXT CHECK (json_type(outside) = 'array'),
    PRIMARY KEY (space, id),
    -- Finishing ends the run, so a worker has at most one result.
    UNIQUE (space, phase, generation),
    FOREIGN KEY (space, phase, generation) REFERENCES workers (space, phase, generation),
    FOREIGN KEY (space, phase, save) REFERENCES saves (space, phase, number),
    CHECK ((decision IS NULL) = (decided_by IS NULL) AND (decision IS NULL) = (decided_at IS NULL)),
    CHECK (decision IS NOT 'sent_back' OR note <> '')
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS one_accepted ON results (space, phase)
WHERE decision = 'accepted' AND superseded = 0;

-- Which change it is the work of is said by its step.
CREATE TRIGGER IF NOT EXISTS a_result_stays_with_its_step BEFORE UPDATE OF phase ON results
WHEN new.phase IS NOT old.phase BEGIN
    SELECT RAISE(ABORT, 'a result stays the work of one step, and so of one change');
END;

-- Empty scope means all projects. Only a new revision can replace a copy.
CREATE TABLE IF NOT EXISTS workflow_versions (
    space TEXT NOT NULL,
    workflow TEXT NOT NULL,
    scope TEXT NOT NULL,
    revision INTEGER NOT NULL CHECK (revision > 0),
    source TEXT NOT NULL,
    snapshot TEXT NOT NULL CHECK (json_valid(snapshot)),
    PRIMARY KEY (space, workflow, scope, revision)
) STRICT;

-- Who accepts each phase of a workflow in a project, as the owner set it. `snapshot` is the workflow
-- as it was on the screen, and only tasks that keep exactly this one fall under it. `phases` is a JSON
-- list of name, who and what has to hold, in order. `lead_account` is the account of the project's Lead
-- on that screen, and the right is only for a Lead on it. It is empty if the Lead accepts nothing. A
-- number is never used again, and a setting never changes: another one takes its place, the owner takes
-- it back, it ends with the tap that gives the project another Lead or none, or Orchard ends it because the
-- account is gone or has other settings, or the owner took back their yes to it.
CREATE TABLE IF NOT EXISTS who_accepts (
    space TEXT NOT NULL,
    project TEXT NOT NULL,
    number INTEGER NOT NULL CHECK (number > 0),
    workflow TEXT NOT NULL,
    snapshot TEXT NOT NULL CHECK (json_valid(snapshot)),
    phases TEXT NOT NULL CHECK (json_valid(phases)),
    lead_account TEXT,
    set_by TEXT NOT NULL,
    set_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ended_by TEXT,
    ended_at TEXT,
    PRIMARY KEY (space, project, number),
    FOREIGN KEY (space, project) REFERENCES projects (space, id),
    CHECK ((ended_by IS NULL) = (ended_at IS NULL))
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS one_who_accepts ON who_accepts (space, project, workflow)
WHERE ended_at IS NULL;

-- The setting that each task falls under, if it has one. Two workflows can have the same text. Then only
-- the newest can count, so an older one never comes back when the owner takes that back.
CREATE VIEW IF NOT EXISTS counting_settings AS
SELECT t.space, t.id AS task, w.number
FROM tasks t JOIN who_accepts w ON w.space = t.space AND w.project = t.project
    AND w.number = (SELECT max(n.number) FROM who_accepts n
        WHERE n.space = t.space AND n.project = t.project AND n.snapshot = t.snapshot)
WHERE w.ended_at IS NULL;

-- The tasks for whose workflow the owner set who accepts, also if the task has another text of it and the
-- setting does not count there. No yes lets the checks accept in one of them.
CREATE VIEW IF NOT EXISTS tasks_with_setting AS
SELECT DISTINCT t.space, t.id AS task
FROM tasks t JOIN who_accepts w ON w.space = t.space AND w.project = t.project
    AND (w.snapshot = t.snapshot OR w.workflow = json_extract(t.snapshot, '$.workflow.id'))
WHERE w.ended_at IS NULL;

-- What the decision about a result rested on, beside what the result itself has. Nothing changes it
-- later, and one from before this has none. `setting` is the number that counted for its phase then,
-- also if the owner decided. `generation` is the run of the Lead that decided and `reason` its own
-- words. `checks` is a JSON list of name, state and attempt. `reviews` is one of
-- result and word, for each review of the same commit and approval. With `checks` as the role nobody
-- decided: every check had passed, and `beforehand` is the number of the owner's yes that allows it.
-- `turn` is when it was, on the one `clock`. `not_run` has the names of those checks of the pull request
-- that did not run then, and is empty if there were none at all.
CREATE TABLE IF NOT EXISTS result_decisions (
    space TEXT NOT NULL,
    result TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('owner', 'lead', 'checks')),
    permission TEXT NOT NULL CHECK (permission IN ('own_tap', 'setting', 'beforehand')),
    setting INTEGER,
    beforehand INTEGER,
    generation INTEGER,
    reason TEXT NOT NULL DEFAULT '',
    checks TEXT NOT NULL CHECK (json_valid(checks)),
    reviews TEXT NOT NULL CHECK (json_valid(reviews)),
    turn INTEGER,
    -- The owner's choice while the second half of Accept and open is still to be recorded.
    pending_send TEXT,
    -- The owner reserved publication of this result for a separate tap.
    only_accept INTEGER NOT NULL DEFAULT 0 CHECK (only_accept IN (0, 1)),
    not_run TEXT,
    owner_files TEXT CHECK (json_valid(owner_files)),
    PRIMARY KEY (space, result),
    FOREIGN KEY (space, result) REFERENCES results (space, id),
    CHECK ((role = 'owner') = (permission = 'own_tap')),
    CHECK ((role = 'checks') = (permission = 'beforehand')),
    CHECK ((role = 'checks') = (beforehand IS NOT NULL)),
    -- Where the project says who accepts, the checks do not.
    CHECK (iif(role = 'checks', setting IS NULL, role = 'owner' OR setting IS NOT NULL)),
    CHECK ((role = 'lead') = (generation IS NOT NULL))
) STRICT;

-- A result that Orchard looked at because the owner's yes with the number `beforehand` lets the checks
-- accept such a step. It happens once for each result, after every check has ended. `touched` and
-- `checks` are as in `result_offers`. `owner_because` says in plain words why the owner has it, and
-- without it Orchard accepted the result in the same step.
CREATE TABLE IF NOT EXISTS check_looks (
    space TEXT NOT NULL,
    result TEXT NOT NULL,
    beforehand INTEGER NOT NULL,
    touched TEXT NOT NULL CHECK (json_valid(touched)),
    checks TEXT NOT NULL CHECK (json_valid(checks)),
    owner_because TEXT CHECK (owner_because <> ''),
    PRIMARY KEY (space, result),
    FOREIGN KEY (space, result) REFERENCES results (space, id),
    FOREIGN KEY (beforehand) REFERENCES beforehand (number)
) STRICT;

-- A result that Orchard gave to the project's Lead, or did not, although the owner lets it accept such
-- ones. It happens once for each result. `setting` is the number that counted then, and `touched` is
-- what the Host saw in the change: four JSON lists of files, those that agents follow, those that a
-- check runs, other tests and scripts, and those that the Lead cannot read. `checks` is a JSON list of each check with its attempt, as
-- they were then. `owner_because` says in plain words why the owner has it,
-- and `lead_note` is what the Lead wrote when it handed it up. `repair` is what it would ask the worker
-- to change. The worker gets only what the owner sends, and that is the `note` of the result.
CREATE TABLE IF NOT EXISTS result_offers (
    space TEXT NOT NULL,
    result TEXT NOT NULL,
    setting INTEGER NOT NULL,
    touched TEXT NOT NULL CHECK (json_valid(touched)),
    checks TEXT NOT NULL CHECK (json_valid(checks)),
    deadline INTEGER NOT NULL,
    owner_because TEXT,
    lead_note TEXT NOT NULL DEFAULT '',
    repair TEXT NOT NULL DEFAULT '' CHECK (repair = '' OR lead_note <> ''),
    PRIMARY KEY (space, result),
    FOREIGN KEY (space, result) REFERENCES results (space, id),
    CHECK (lead_note = '' OR owner_because IS NOT NULL)
) STRICT;

-- A question keeps its kind, scope and approval whatever the Lead does to its wording.
-- `content` is everything the worker wrote. `version` goes up when its wording changes or someone
-- else has it, so an old screen matches nothing. One that is with the Lead at version 1 came there by
-- itself, and any other from the owner's hand. `lead_by_owner` means that the owner asked the
-- Lead, also about one that it had already. `owner_because` says in plain words why the Lead is not answering it. `closed_by` is the
-- approval that closed it. Without one, earlier work was reopened.
--
-- Asking ends the run, so a worker asks once, and everything that it asked then has its `generation`.
-- `place` is the order in which it asked. Each question is answered for itself, and the phase goes on
-- when none of them is open.
CREATE TABLE IF NOT EXISTS requests (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    task TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    publication INTEGER NOT NULL,
    kind TEXT NOT NULL,
    blocking INTEGER NOT NULL CHECK (blocking IN (0, 1)),
    requested_scope TEXT,
    section TEXT,
    content TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version > 0),
    state TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'answered', 'closed')),
    closed_by INTEGER,
    with_lead INTEGER NOT NULL CHECK (with_lead IN (0, 1)),
    lead_deadline INTEGER,
    lead_by_owner INTEGER NOT NULL DEFAULT 0 CHECK (lead_by_owner IN (0, 1)),
    owner_because TEXT,
    lead_note TEXT,
    asked_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    place INTEGER NOT NULL DEFAULT 1 CHECK (place BETWEEN 1 AND 5),
    PRIMARY KEY (space, id),
    UNIQUE (space, phase, generation, place),
    FOREIGN KEY (space, phase, generation) REFERENCES workers (space, phase, generation),
    CHECK (state = 'closed' OR closed_by IS NULL),
    CHECK (with_lead = 0 OR lead_deadline IS NOT NULL)
) STRICT;

CREATE INDEX IF NOT EXISTS requests_by_task ON requests (space, task);

-- A trigger and no foreign key, because the step says which yes the number is from.
CREATE TRIGGER IF NOT EXISTS a_question_is_about_a_yes BEFORE INSERT ON requests
WHEN NOT EXISTS (SELECT 1 FROM step_yeses y
    JOIN phases p ON p.space = y.space AND p.id = y.phase AND p.task = new.task
    WHERE y.space = new.space AND y.phase = new.phase AND y.number = new.publication)
BEGIN
    SELECT RAISE(ABORT, 'a question needs a yes that it is about');
END;

-- Old wordings stay, because an answer may still refer to them. `version` is the question's version
-- that this wording came with.
CREATE TABLE IF NOT EXISTS wordings (
    space TEXT NOT NULL,
    request TEXT NOT NULL,
    number INTEGER NOT NULL CHECK (number > 0),
    version INTEGER NOT NULL,
    by_lead INTEGER NOT NULL CHECK (by_lead IN (0, 1)),
    goal TEXT NOT NULL,
    situation TEXT NOT NULL,
    ask TEXT NOT NULL,
    safe_default TEXT NOT NULL,
    recommendation TEXT,
    can_continue TEXT,
    attempts TEXT NOT NULL CHECK (json_valid(attempts)),
    PRIMARY KEY (space, request, number),
    FOREIGN KEY (space, request) REFERENCES requests (space, id)
) STRICT;

CREATE TABLE IF NOT EXISTS responses (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    request TEXT NOT NULL,
    wording INTEGER NOT NULL,
    position INTEGER NOT NULL,
    label TEXT NOT NULL,
    consequence TEXT NOT NULL,
    PRIMARY KEY (space, id),
    UNIQUE (space, request, wording, position),
    FOREIGN KEY (space, request, wording) REFERENCES wordings (space, request, number)
) STRICT;

-- An interpretation is the Lead's and decides nothing. A decision is the owner's. If the owner
-- replaces an interpretation, both rows stay.
CREATE TABLE IF NOT EXISTS answers (
    space TEXT NOT NULL,
    request TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('decision', 'interpretation')),
    version INTEGER NOT NULL,
    wording INTEGER NOT NULL,
    publication INTEGER NOT NULL,
    response TEXT,
    label TEXT NOT NULL,
    note TEXT NOT NULL,
    basis TEXT NOT NULL,
    by TEXT NOT NULL,
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (space, request, kind),
    FOREIGN KEY (space, request, wording) REFERENCES wordings (space, request, number),
    FOREIGN KEY (space, response) REFERENCES responses (space, id),
    CHECK (response IS NOT NULL OR note <> ''),
    CHECK ((kind = 'interpretation') = (basis <> ''))
) STRICT;

-- Open questions and results that are with a project's Lead, without those of dropped tasks. `seq` is
-- the newest time each was given to it, and `taken` means that a Lead has read it since. A result is
-- there only as long as the setting that gave it counts.
CREATE VIEW IF NOT EXISTS lead_queue AS
SELECT r.space, p.project, p.id AS lead, r.phase AS asks, r.id AS request, NULL AS result,
    r.lead_deadline AS deadline, max(d.seq) AS seq, d.state <> 'pending' AS taken
FROM requests r
JOIN tasks t ON t.space = r.space AND t.id = r.task
JOIN phases p ON p.space = r.space AND p.project = t.project AND p.task IS NULL
JOIN deliveries d ON d.space = r.space AND d.phase = p.id
JOIN events e ON e.space = d.space AND e.seq = d.seq AND e.kind = 'question' AND e.artifact = r.id
    AND e.connection IS NULL
WHERE r.state = 'open' AND r.with_lead = 1
AND NOT EXISTS (SELECT 1 FROM drops x WHERE x.space = r.space AND x.task = r.task
    AND x.taken_up IS NULL)
GROUP BY r.space, r.id
UNION ALL
SELECT o.space, q.project, l.id, q.id, NULL, o.result, o.deadline, d.seq, d.state <> 'pending'
FROM result_offers o
JOIN results r ON r.space = o.space AND r.id = o.result
JOIN phases q ON q.space = r.space AND q.id = r.phase
JOIN phases l ON l.space = q.space AND l.project = q.project AND l.task IS NULL
JOIN counting_settings c ON c.space = q.space AND c.task = q.task AND c.number = o.setting
JOIN events e ON e.space = o.space AND e.artifact = o.result AND e.kind = 'result'
    AND e.connection IS NULL
JOIN deliveries d ON d.space = e.space AND d.phase = l.id AND d.seq = e.seq
    AND d.state <> 'withdrawn'
WHERE o.owner_because IS NULL AND r.decision IS NULL AND r.superseded = 0
AND r.publication = (SELECT max(b.number) FROM publications b
    WHERE b.space = q.space AND b.task = q.task)
AND NOT EXISTS (SELECT 1 FROM drops x WHERE x.space = q.space AND x.task = q.task
    AND x.taken_up IS NULL);

-- What a Lead was asked about tasks that are dropped now. Once they are taken up, it gets what it had read.
CREATE VIEW IF NOT EXISTS resting_questions AS
SELECT e.space, e.seq FROM events e JOIN requests r ON r.space = e.space AND r.id = e.artifact
JOIN drops d ON d.space = r.space AND d.task = r.task AND d.taken_up IS NULL
WHERE e.kind = 'question' AND e.connection IS NULL;

-- A worker's token, kept as a hash. A 64-digit hexadecimal hash is required, so a raw token cannot be saved by mistake.
CREATE TABLE IF NOT EXISTS worker_sessions (
    hash TEXT PRIMARY KEY CHECK (length(hash) = 64 AND hash NOT GLOB '*[^0-9a-f]*'),
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    UNIQUE (space, phase, generation),
    FOREIGN KEY (space, phase, generation) REFERENCES workers (space, phase, generation)
) STRICT;

-- Saves that still count. Those from before earlier work was reopened do not.
CREATE VIEW IF NOT EXISTS current_saves AS
SELECT s.* FROM saves s JOIN phases p ON p.space = s.space AND p.id = s.phase
WHERE s.generation > p.redo_after;

-- Saves of the present attempt, which are the only ones whose evidence counts. An attempt ends with
-- a result that no longer stands: sent back, reopened, or overtaken by the owner's words or by a
-- new approval. The commit cannot tell, because the next result often has the same one.
CREATE VIEW IF NOT EXISTS attempt_saves AS
SELECT s.* FROM current_saves s WHERE NOT EXISTS (
    SELECT 1 FROM results r JOIN phases p ON p.space = r.space AND p.id = r.phase
    WHERE r.space = s.space AND r.phase = s.phase AND r.save >= s.number
    AND (r.superseded = 1 OR r.decision = 'sent_back' OR (r.decision IS NULL
        AND r.publication < (SELECT max(b.number) FROM publications b
            WHERE b.space = p.space AND b.task = p.task))));

-- The owner went on without the phases after the one of `result`. It is for one approval, and ends
-- if that result is reopened. `at` and `taken_back` are times of the one clock.
CREATE TABLE IF NOT EXISTS left_out (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    task TEXT NOT NULL,
    result TEXT NOT NULL,
    publication INTEGER NOT NULL,
    at INTEGER NOT NULL,
    by TEXT NOT NULL,
    taken_back INTEGER,
    PRIMARY KEY (space, id),
    FOREIGN KEY (space, result) REFERENCES results (space, id),
    FOREIGN KEY (space, task, publication) REFERENCES publications (space, task, number)
) STRICT;

CREATE INDEX IF NOT EXISTS left_out_by_task ON left_out (space, task);

-- A review phase stands as a whole. A word from its last step alone does not finish it.
CREATE VIEW IF NOT EXISTS unfinished_reviews AS
SELECT p.space, p.task, p.line, p.part_of FROM phases p
WHERE p.parallel = 1
    AND NOT EXISTS (SELECT 1 FROM steps_off x WHERE x.space = p.space AND x.phase = p.id)
    AND NOT EXISTS (SELECT 1 FROM results r WHERE r.space = p.space AND r.phase = p.id
        AND r.decision = 'accepted' AND r.superseded = 0);

-- What would finish a change at each accepted step. A parallel group ends at
-- its last enabled position, but the result belongs to the last acceptance.
CREATE VIEW IF NOT EXISTS step_results AS
SELECT p.space, p.task, p.line, p.id AS phase, p.position, r.id AS result
FROM phases p JOIN results r ON r.space = p.space AND r.phase =
    CASE WHEN p.parallel = 1 THEN (
        SELECT q.id FROM phases q JOIN results a ON a.space = q.space AND a.phase = q.id
        WHERE q.space = p.space AND q.line = p.line AND q.part_of = p.part_of AND q.parallel = 1
            AND a.decision = 'accepted' AND a.superseded = 0
            AND NOT EXISTS (SELECT 1 FROM parts_off x WHERE x.space = q.space AND x.phase = q.id)
        ORDER BY a.finished_review DESC, q.position DESC LIMIT 1) ELSE p.id END
    AND r.decision = 'accepted' AND r.superseded = 0
WHERE p.task IS NOT NULL AND p.designs = 0
    AND NOT EXISTS (SELECT 1 FROM parts_off x WHERE x.space = p.space AND x.phase = p.id)
    AND (p.parallel = 0 OR NOT EXISTS (SELECT 1 FROM phases q WHERE q.space = p.space AND q.line = p.line
            AND q.part_of = p.part_of AND q.parallel = 1 AND q.position > p.position
            AND NOT EXISTS (SELECT 1 FROM parts_off x WHERE x.space = q.space AND x.phase = q.id)));

-- Every phase after the whole group is left out, even when its first member finished last.
CREATE VIEW IF NOT EXISTS left_out_now AS
SELECT o.*, p.position, p.line FROM left_out o
JOIN step_results p ON p.space = o.space AND p.result = o.result
WHERE o.taken_back IS NULL AND o.publication = (SELECT max(b.number) FROM publications b
    WHERE b.space = o.space AND b.task = o.task);

-- The accepted result of each whole change of a task: the one of its last phase that is on and was not left
-- out. Never one of a phase that designs, because that is no work anybody could merge. `is_out` is 1 for a
-- change that the design does not have any more. Somebody can still merge that one, but nothing is sent.
CREATE VIEW IF NOT EXISTS task_results AS
SELECT p.space, p.project, p.task, p.line, r.id AS result, r.files, r.rowid AS turn,
    EXISTS (SELECT 1 FROM lines n WHERE n.space = p.space AND n.id = p.line
        AND n.out_by IS NOT NULL) AS is_out
FROM step_results e JOIN phases p ON p.space = e.space AND p.id = e.phase
JOIN results r ON r.space = e.space AND r.id = e.result
WHERE (p.parallel = 0 OR NOT EXISTS (SELECT 1 FROM unfinished_reviews u
        WHERE u.space = p.space AND u.task = p.task AND u.line IS p.line AND u.part_of = p.part_of))
    AND NOT EXISTS (SELECT 1 FROM left_out_now o
        WHERE o.space = p.space AND o.line = p.line AND o.position < p.position)
    AND NOT EXISTS (SELECT 1 FROM phases earlier
        WHERE earlier.space = p.space AND earlier.line = p.line AND earlier.position < p.position
        AND NOT EXISTS (SELECT 1 FROM parts_off x WHERE x.space = earlier.space AND x.phase = earlier.id)
        AND NOT EXISTS (SELECT 1 FROM results a WHERE a.space = earlier.space AND a.phase = earlier.id
            AND a.decision = 'accepted' AND a.superseded = 0))
    AND (EXISTS (SELECT 1 FROM left_out_now o
        WHERE o.space = p.space AND o.result = r.id)
    OR NOT EXISTS (SELECT 1 FROM phases l
        WHERE l.space = p.space AND l.task = p.task AND l.line = p.line AND l.position > p.position
        AND NOT EXISTS (SELECT 1 FROM parts_off x WHERE x.space = l.space AND x.phase = l.id)));

-- One change can be accepted while the other changes still need the task's grants.
CREATE VIEW IF NOT EXISTS accepted_tasks AS
SELECT l.space, l.task FROM lines l
LEFT JOIN task_results r ON r.space=l.space AND r.task=l.task AND r.line=l.id
WHERE l.out_by IS NULL GROUP BY l.space, l.task HAVING count(*)=count(r.result);

-- A newer commit of the base branch came into the work on a phase, as the save of this number. From
-- that save on the work counts as begun at `start`. `into_work` is the commit it was joined with, and
-- `conflicts` a list of the files that did not fit. `taken_back` lists files whose work was merged
-- before and taken out of the base branch again, and so out of this work too.
CREATE TABLE IF NOT EXISTS joined (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    save INTEGER NOT NULL,
    branch TEXT NOT NULL,
    start TEXT NOT NULL,
    into_work TEXT NOT NULL,
    conflicts TEXT NOT NULL CHECK (json_valid(conflicts)),
    taken_back TEXT NOT NULL CHECK (json_valid(taken_back)),
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    by TEXT NOT NULL,
    PRIMARY KEY (space, phase, save),
    FOREIGN KEY (space, phase, save) REFERENCES saves (space, phase, number)
) STRICT;

-- What the rules need to know about each phase that is on, from one moment. One that is off has no row,
-- so nothing starts it, lists it or waits for it. `is_first` is 1 if none that is on comes before it in the
-- same change, or among those that design.
-- `base` is the commit the previous phase was accepted at, or the one that a review is about. `save` and
-- `files` are the latest save that counts, and `started_from` is where the work that counts began.
-- `task_began` is where the first work on the whole change began, whether it still counts or not.
CREATE VIEW IF NOT EXISTS phase_facts AS
SELECT p.space, p.id AS phase, p.project, p.task, p.rollout, p.review_task, p.line, p.position,
    coalesce(p.place, p.position) AS place, p.redo_after,
    NOT EXISTS (SELECT 1 FROM phases e WHERE e.space = p.space AND e.task = p.task
        AND e.position < p.position AND e.line IS p.line
        AND NOT EXISTS (SELECT 1 FROM steps_off x WHERE x.space = e.space AND x.phase = e.id))
        AS is_first,
    -- The number of the yes that the step works from, or 0.
    (SELECT coalesce(max(b.number), 0) FROM step_yeses b
        WHERE b.space = p.space AND b.phase = p.id) AS publication,
    (SELECT r.files FROM phases q JOIN results r ON r.space = q.space AND r.phase = q.id
        WHERE q.space = p.space AND q.task = p.task AND q.position = (SELECT max(e.position)
            FROM phases e WHERE e.space = p.space AND e.task = p.task AND e.position < p.position
            -- Whoever designed changed nothing, so building begins at the newest base branch.
            AND e.line IS p.line
            AND (p.parallel = 0 OR e.part_of IS NOT p.part_of)
            AND NOT EXISTS (SELECT 1 FROM steps_off x WHERE x.space = e.space AND x.phase = e.id))
        AND r.decision = 'accepted' AND r.superseded = 0
        AND (q.parallel = 0 OR NOT EXISTS (SELECT 1 FROM unfinished_reviews u
            WHERE u.space = q.space AND u.task = q.task AND u.line IS q.line AND u.part_of = q.part_of))
        UNION ALL SELECT v.version FROM reviews v
        WHERE v.space = p.space AND v.task = p.task AND p.position = 1) AS base,
    (SELECT max(w.generation) FROM workers w
        WHERE w.space = p.space AND w.phase = p.id) AS generation,
    EXISTS (SELECT 1 FROM workers w WHERE w.space = p.space AND w.phase = p.id
        AND w.state = 'active') AS active,
    (SELECT max(s.number) FROM current_saves s
        WHERE s.space = p.space AND s.phase = p.id) AS save,
    (SELECT s.files FROM current_saves s WHERE s.space = p.space AND s.phase = p.id
        ORDER BY s.number DESC LIMIT 1) AS files,
    coalesce((SELECT j.start FROM joined j JOIN current_saves s
            ON s.space = j.space AND s.phase = j.phase AND s.number = j.save
        WHERE j.space = p.space AND j.phase = p.id ORDER BY j.save DESC LIMIT 1),
    (SELECT n.base FROM runs n WHERE n.space = p.space AND n.phase = p.id
        AND n.generation > p.redo_after ORDER BY n.generation LIMIT 1)) AS started_from,
    (SELECT n.base FROM phases q JOIN runs n ON n.space = q.space AND n.phase = q.id
        WHERE q.space = p.space AND q.task = p.task AND q.position <= p.position
        AND q.line IS p.line ORDER BY q.position, n.generation LIMIT 1) AS task_began,
    EXISTS (SELECT 1 FROM results r WHERE r.space = p.space AND r.phase = p.id
        AND r.decision = 'accepted' AND r.superseded = 0)
        -- The owner's yes to a design ends the phase that makes one, whoever wrote that design.
        OR p.designs = 1 AND EXISTS (SELECT 1 FROM publications b
            WHERE b.space = p.space AND b.task = p.task) AS accepted,
    EXISTS (SELECT 1 FROM left_out_now o WHERE o.space = p.space AND o.task = p.task
        AND o.line = p.line AND o.position < p.position) AS left_out,
    EXISTS (SELECT 1 FROM results r WHERE r.space = p.space AND r.phase = p.id
        AND r.decision IS NULL AND r.superseded = 0 AND r.publication = (SELECT max(b.number)
            FROM step_yeses b WHERE b.space = p.space AND b.phase = p.id)) AS proposed,
    EXISTS (SELECT 1 FROM requests q WHERE q.space = p.space AND q.phase = p.id
        AND q.state = 'open') AS open_question,
    EXISTS (SELECT 1 FROM deliveries d JOIN events e ON e.space = d.space AND e.seq = d.seq
        WHERE d.space = p.space AND d.phase = p.id AND d.state IN ('pending', 'leased')
        AND e.kind IN ('decision', 'interpretation', 'note', 'design')) AS has_message,
    -- The wait that its newest worker began: whether it goes on, or is over.
    (SELECT iif(n.ended IS NULL, 'goes_on', 'over') FROM news_waits n WHERE n.space = p.space
        AND n.phase = p.id AND n.generation = (SELECT max(w.generation) FROM workers w
            WHERE w.space = p.space AND w.phase = p.id)) AS news_wait,
    (SELECT l.stands_on FROM lines l WHERE l.space = p.space AND l.id = p.line) AS stands_on,
    -- The accepted work of the change that this one stands on. The commit that was sent has the same files,
    -- and everybody can have that one.
    (SELECT coalesce((SELECT s.commit_id FROM sendings s WHERE s.space = t.space AND s.line = t.line
            AND s.files = t.files AND s.state = 'opened' ORDER BY s.rowid DESC LIMIT 1), t.files)
        FROM lines l JOIN task_results t ON t.space = l.space AND t.line = l.stands_on
        WHERE l.space = p.space AND l.id = p.line AND t.is_out = 0) AS below,
    -- Work begun under this design keeps its base. An earlier design may not have had the dependency.
    EXISTS (SELECT 1 FROM phases q JOIN runs n ON n.space = q.space AND n.phase = q.id
        WHERE q.space = p.space AND q.line = p.line AND q.position <= p.position
        AND n.generation > q.redo_after AND n.publication = (SELECT max(b.number)
            FROM step_yeses b WHERE b.space = p.space AND b.phase = p.id)) AS began_here,
    EXISTS (SELECT 1 FROM phases o JOIN workers w ON w.space = o.space AND w.phase = o.id
        AND w.state = 'active' WHERE o.space = p.space AND o.task = p.task AND o.line <> p.line)
        AS elsewhere
FROM phases p
WHERE NOT EXISTS (SELECT 1 FROM steps_off x WHERE x.space = p.space AND x.phase = p.id);

-- Of which changes the steps are at which the owner has an artifact, also under another kind or for another
-- task. Without statistics SQLite would begin with every step, and `CROSS JOIN` keeps this order.
CREATE VIEW IF NOT EXISTS linked_steps AS
SELECT b.space, p.task, p.line, b.id AS artifact FROM artifacts b
CROSS JOIN artifact_links k ON k.space = b.space AND k.ended IS NULL AND k.confirmed = 1 AND k.artifact IN
    (SELECT b.id UNION ALL SELECT m.other FROM same_changes m WHERE m.space = b.space AND m.artifact = b.id)
CROSS JOIN phases p ON p.space = k.space AND p.id = k.phase AND p.line IS NOT NULL;

-- Of which changes a pull request is that Orchard did not open. This is apart from `changes_of_artifacts`,
-- because SQLite would read a `UNION` of both as a whole for each row outside of it.
CREATE VIEW IF NOT EXISTS linked_changes AS
SELECT space, task, line, artifact FROM linked_steps k
WHERE NOT EXISTS (SELECT 1 FROM changes_of_artifacts c WHERE c.space = k.space AND c.artifact = k.artifact);

-- Which phase gets the news of a link: its own as long as that is not over, and otherwise the first
-- one of its change that is not. That is one of those that it is the pull request of, also if somebody linked it
-- to a step of another one, or else the one of the phase. NULL after the last one, and then the owner gets
-- it, because the agent of another change is about something else.
CREATE VIEW IF NOT EXISTS link_phases AS
SELECT l.space, l.id AS link, l.task, l.artifact, coalesce(
    (SELECT f.phase FROM phase_facts f WHERE f.space = l.space AND f.phase = l.phase
        AND f.accepted = 0 AND f.left_out = 0 AND (f.line IS NULL OR l.of IS NULL
            OR f.line IN (SELECT value FROM json_each(l.of)))),
    (SELECT f.phase FROM phase_facts f WHERE f.space = l.space AND f.task = l.task
        AND f.accepted = 0 AND f.left_out = 0 AND iif(l.of IS NULL,
            coalesce(f.line = (SELECT p.line FROM phases p WHERE p.space = l.space AND p.id = l.phase), 1),
            f.line IN (SELECT value FROM json_each(l.of)))
        ORDER BY f.position LIMIT 1)) AS phase
FROM (SELECT k.space, k.id, k.task, k.artifact, k.phase, coalesce(
        (SELECT json_group_array(c.line) FROM changes_of_artifacts c
            WHERE c.space = k.space AND c.task = k.task AND c.artifact = k.artifact HAVING count(*) > 0),
        (SELECT json_group_array(c.line) FROM linked_steps c
            WHERE c.space = k.space AND c.task = k.task AND c.artifact = k.artifact HAVING count(*) > 0)) AS of
    FROM artifact_links k WHERE k.ended IS NULL) l;

-- Every check that counts for a phase's current save, with its state there. One that did not run
-- yet, or ran as another command, still waits. `counts` is 0 if its row is about another command.
-- Whoever designs changes no files, so no check says anything about their work.
CREATE VIEW IF NOT EXISTS check_states AS
SELECT f.space, f.project, f.task, f.phase, f.files, c.key AS place, c.value AS item,
    json_extract(c.value, '$[0]') AS name,
    coalesce(m.item, c.value) = c.value AS counts,
    iif(coalesce(m.item, c.value) = c.value, coalesce(k.state, 'waiting'), 'waiting') AS state,
    iif(coalesce(m.item, c.value) = c.value, coalesce(k.output, ''), '') AS output,
    coalesce(k.attempt, 0) AS attempt
FROM phase_facts f JOIN checks_of o ON o.space = f.space AND o.task = f.task, json_each(o.list) c
LEFT JOIN checks k ON k.space = f.space AND k.project = f.project AND k.files = f.files
    AND k.name = json_extract(c.value, '$[0]')
LEFT JOIN check_commands m ON m.space = k.space AND m.project = k.project AND m.files = k.files
    AND m.name = k.name
WHERE f.files IS NOT NULL
    AND NOT EXISTS (SELECT 1 FROM phases p WHERE p.space = f.space AND p.id = f.phase AND p.designs = 1);

-- The latest change of each thing a client shows, for the event stream. An empty `project` and
-- `task` mean the whole space, such as an account. `project` can also be a thread or an artifact,
-- because no two things have the same ID. The triggers below cover every write, so no caller can forget one.
CREATE TABLE IF NOT EXISTS changes (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    project TEXT NOT NULL DEFAULT '',
    task TEXT NOT NULL DEFAULT '',
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    CHECK (project = '' OR task = '')
) STRICT;

CREATE INDEX IF NOT EXISTS changes_by_task ON changes (space, task, project);

CREATE TRIGGER IF NOT EXISTS only_the_latest_change AFTER INSERT ON changes BEGIN
    DELETE FROM changes WHERE space = new.space AND task = new.task AND project = new.project
        AND seq < new.seq;
END;

CREATE TRIGGER IF NOT EXISTS accounts_insert AFTER INSERT ON accounts BEGIN
    INSERT INTO changes (space) VALUES (new.space);
END;

CREATE TRIGGER IF NOT EXISTS accounts_update AFTER UPDATE ON accounts BEGIN
    INSERT INTO changes (space) VALUES (new.space);
END;

CREATE TRIGGER IF NOT EXISTS projects_insert AFTER INSERT ON projects BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.id);
END;

CREATE TRIGGER IF NOT EXISTS projects_update AFTER UPDATE OF lead_account, lead_starts_itself, lead_questions ON projects WHEN old.lead_account IS NOT new.lead_account OR old.lead_starts_itself <> new.lead_starts_itself
    OR old.lead_questions <> new.lead_questions BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.id);
END;

CREATE TRIGGER IF NOT EXISTS upstreams_insert AFTER INSERT ON upstreams BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
END;

CREATE TRIGGER IF NOT EXISTS upstreams_delete AFTER DELETE ON upstreams BEGIN
    INSERT INTO changes (space, project) VALUES (old.space, old.project);
END;

CREATE TRIGGER IF NOT EXISTS how_to_try_insert AFTER INSERT ON how_to_try BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
END;

CREATE TRIGGER IF NOT EXISTS how_to_try_delete AFTER DELETE ON how_to_try BEGIN
    INSERT INTO changes (space, project) VALUES (old.space, old.project);
END;

CREATE TRIGGER IF NOT EXISTS workflow_versions_insert AFTER INSERT ON workflow_versions BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.scope);
END;

CREATE TRIGGER IF NOT EXISTS who_accepts_insert AFTER INSERT ON who_accepts BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
END;

CREATE TRIGGER IF NOT EXISTS who_accepts_update AFTER UPDATE ON who_accepts BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
END;

CREATE TRIGGER IF NOT EXISTS action_rules_insert AFTER INSERT ON action_rules BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
END;

CREATE TRIGGER IF NOT EXISTS action_rules_update AFTER UPDATE ON action_rules BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
END;

CREATE TRIGGER IF NOT EXISTS rollouts_insert AFTER INSERT ON rollouts BEGIN
    INSERT INTO changes (space, project) SELECT space, project FROM tasks WHERE space=new.space AND id=new.task;
END;

CREATE TRIGGER IF NOT EXISTS rollouts_update AFTER UPDATE OF ended, share, is_off, next, paused, is_live ON rollouts
WHEN (new.ended, new.share, new.is_off, new.next, new.paused, new.is_live)
    IS NOT (old.ended, old.share, old.is_off, old.next, old.paused, old.is_live) BEGIN
    INSERT INTO changes (space, project) SELECT space, project FROM tasks WHERE space=new.space AND id=new.task;
END;

CREATE TRIGGER IF NOT EXISTS flag_ends_update AFTER UPDATE ON flag_ends
WHEN (new.since IS NULL, new.begun, new.merged, new.is_live, new.shown, new.over)
    IS NOT (old.since IS NULL, old.begun, old.merged, old.is_live, old.shown, old.over) BEGIN
    INSERT INTO changes (space, project) SELECT t.space, t.project FROM tasks t
        JOIN rollouts r ON r.space=t.space AND r.task=t.id WHERE r.space=new.space AND r.id=new.rollout;
END;

CREATE TRIGGER IF NOT EXISTS log_readings_insert AFTER INSERT ON log_readings BEGIN
    INSERT INTO changes (space, task) SELECT space, task FROM rollouts WHERE space=new.space AND id=new.rollout;
END;

CREATE TRIGGER IF NOT EXISTS log_readings_update AFTER UPDATE ON log_readings BEGIN
    INSERT INTO changes (space, task) SELECT space, task FROM rollouts WHERE space=new.space AND id=new.rollout;
END;

CREATE TRIGGER IF NOT EXISTS logs_go_to_insert AFTER INSERT ON logs_go_to BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
END;

CREATE TRIGGER IF NOT EXISTS logs_go_to_update AFTER UPDATE ON logs_go_to BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
END;

CREATE TRIGGER IF NOT EXISTS projects_settings AFTER UPDATE OF name, base, checks ON projects BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.id);
END;

CREATE TRIGGER IF NOT EXISTS projects_limits AFTER UPDATE OF task_limit, token_limit, reviewed_missing ON projects BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.id);
END;

CREATE VIEW IF NOT EXISTS project_runs AS
-- A worker replaced before launch frees capacity. This is not proof of a stop for reusing a conversation.
SELECT w.space, w.phase, w.generation,
    w.stopped OR (w.state='replaced' AND NOT w.own_logins AND NOT o.let_go) AS ended,
    coalesce(p.project,t.project) AS project,
    t.id AS task, r.reported_tokens, r.charge_micros
FROM workers w JOIN runs r USING(space,phase,generation)
JOIN ran_on o USING(space,phase,generation)
JOIN phases p ON p.space=w.space AND p.id=w.phase
JOIN phase_owners x ON x.space=w.space AND x.phase=w.phase
LEFT JOIN tasks t ON t.space=x.space AND t.id=x.task;

CREATE TRIGGER IF NOT EXISTS project_run_started AFTER INSERT ON runs BEGIN
    INSERT INTO changes (space, project) SELECT space, project FROM project_runs
        WHERE space=new.space AND phase=new.phase AND generation=new.generation AND project IS NOT NULL;
END;

CREATE TRIGGER IF NOT EXISTS project_run_stopped AFTER UPDATE OF stopped ON workers WHEN new.stopped <> old.stopped BEGIN
    INSERT INTO changes (space, project) SELECT space, project FROM project_runs
        WHERE space=new.space AND phase=new.phase AND generation=new.generation AND project IS NOT NULL;
END;

CREATE TRIGGER IF NOT EXISTS projects_agent AFTER UPDATE OF agent_account, agent_model, agent_effort ON projects BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.id);
END;

CREATE TRIGGER IF NOT EXISTS identities_update AFTER UPDATE OF icon, emoji, color, key ON identities BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
END;

CREATE TRIGGER IF NOT EXISTS task_checks_insert AFTER INSERT ON task_checks BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

CREATE TRIGGER IF NOT EXISTS task_checks_delete AFTER DELETE ON task_checks BEGIN
    INSERT INTO changes (space, task) VALUES (old.space, old.task);
    INSERT INTO changes (space, project) SELECT space, project FROM tasks
        WHERE space = old.space AND id = old.task;
END;

CREATE TRIGGER IF NOT EXISTS tasks_insert AFTER INSERT ON tasks BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.id);
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
END;

CREATE TRIGGER IF NOT EXISTS revisions_insert AFTER INSERT ON revisions BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

CREATE TRIGGER IF NOT EXISTS brief_yes_insert AFTER INSERT ON brief_yes BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

CREATE TRIGGER IF NOT EXISTS publications_insert AFTER INSERT ON publications BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

CREATE TRIGGER IF NOT EXISTS requests_insert AFTER INSERT ON requests BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

CREATE TRIGGER IF NOT EXISTS requests_update AFTER UPDATE ON requests BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

-- What happens in a Lead's phase is a change of its project, in a thread's one of the thread, and
-- where logs are read one of the flag's task.
CREATE VIEW IF NOT EXISTS phase_owners AS
SELECT p.space, p.id AS phase, coalesce(p.task, r.task, p.review_task, '') AS task,
    iif(coalesce(p.task, r.task, p.review_task) IS NULL, coalesce(p.project, t.id, ''), '') AS project
FROM phases p LEFT JOIN threads t ON t.space = p.space AND t.phase = p.id
LEFT JOIN rollouts r ON r.space = p.space AND r.id = p.rollout;

CREATE TRIGGER IF NOT EXISTS workers_insert AFTER INSERT ON workers BEGIN
    INSERT INTO changes (space, project, task) SELECT space, project, task
        FROM phase_owners WHERE space = new.space AND phase = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS workers_update AFTER UPDATE ON workers BEGIN
    INSERT INTO changes (space, project, task) SELECT space, project, task
        FROM phase_owners WHERE space = new.space AND phase = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS runs_insert AFTER INSERT ON runs BEGIN
    INSERT INTO changes (space, project, task) SELECT space, project, task
        FROM phase_owners WHERE space = new.space AND phase = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS runs_update AFTER UPDATE ON runs BEGIN
    INSERT INTO changes (space, project, task) SELECT space, project, task
        FROM phase_owners WHERE space = new.space AND phase = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS saves_insert AFTER INSERT ON saves BEGIN
    INSERT INTO changes (space, project, task) SELECT space, project, task
        FROM phase_owners WHERE space = new.space AND phase = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS deliveries_insert AFTER INSERT ON deliveries BEGIN
    INSERT INTO changes (space, project, task) SELECT space, project, task
        FROM phase_owners WHERE space = new.space AND phase = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS deliveries_update AFTER UPDATE ON deliveries BEGIN
    INSERT INTO changes (space, project, task) SELECT space, project, task
        FROM phase_owners WHERE space = new.space AND phase = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS kind_yes_insert AFTER INSERT ON kind_yes BEGIN
    INSERT INTO changes (space) VALUES (new.space);
END;

CREATE TRIGGER IF NOT EXISTS kind_yes_update AFTER UPDATE ON kind_yes BEGIN
    INSERT INTO changes (space) VALUES (new.space);
END;

CREATE TRIGGER IF NOT EXISTS news_people_insert AFTER INSERT ON news_people BEGIN
    INSERT INTO changes (space) VALUES (new.space);
END;

CREATE TRIGGER IF NOT EXISTS news_people_delete AFTER DELETE ON news_people BEGIN
    INSERT INTO changes (space) VALUES (old.space);
END;

-- An artifact is told apart by its ID, as a thread is.
CREATE TRIGGER IF NOT EXISTS artifacts_insert AFTER INSERT ON artifacts BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.id);
END;

CREATE TRIGGER IF NOT EXISTS artifacts_update AFTER UPDATE OF title, reading, kept, why, seen, not_before ON artifacts BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.id);
END;

CREATE TRIGGER IF NOT EXISTS actions_insert AFTER INSERT ON artifact_actions BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.artifact);
    INSERT INTO changes (space, task) SELECT space, task FROM artifact_links
        WHERE space = new.space AND artifact = new.artifact AND ended IS NULL;
END;

CREATE TRIGGER IF NOT EXISTS actions_update AFTER UPDATE ON artifact_actions BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.artifact);
    INSERT INTO changes (space, task) SELECT space, task FROM artifact_links
        WHERE space = new.space AND artifact = new.artifact AND ended IS NULL;
END;

CREATE TRIGGER IF NOT EXISTS requests_update AFTER UPDATE ON action_requests BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.artifact);
    INSERT INTO changes (space, task) SELECT space, task FROM artifact_links
        WHERE space = new.space AND artifact = new.artifact AND ended IS NULL;
END;

CREATE TRIGGER IF NOT EXISTS links_insert AFTER INSERT ON artifact_links BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.artifact);
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

CREATE TRIGGER IF NOT EXISTS links_update AFTER UPDATE ON artifact_links BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.artifact);
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

CREATE TRIGGER IF NOT EXISTS link_news_insert AFTER INSERT ON link_news BEGIN
    INSERT INTO changes (space, project) SELECT space, artifact FROM artifact_links
        WHERE space = new.space AND id = new.link;
    INSERT INTO changes (space, task) SELECT space, task FROM artifact_links
        WHERE space = new.space AND id = new.link;
END;

CREATE TRIGGER IF NOT EXISTS link_news_update AFTER UPDATE ON link_news BEGIN
    INSERT INTO changes (space, project) SELECT space, artifact FROM artifact_links
        WHERE space = new.space AND id = new.link;
    INSERT INTO changes (space, task) SELECT space, task FROM artifact_links
        WHERE space = new.space AND id = new.link;
END;

CREATE TRIGGER IF NOT EXISTS news_waits_insert AFTER INSERT ON news_waits BEGIN
    INSERT INTO changes (space, project, task) SELECT space, project, task
        FROM phase_owners WHERE space = new.space AND phase = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS news_waits_update AFTER UPDATE ON news_waits BEGIN
    INSERT INTO changes (space, project, task) SELECT space, project, task
        FROM phase_owners WHERE space = new.space AND phase = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS evidence_insert AFTER INSERT ON evidence BEGIN
    INSERT INTO changes (space, project, task) SELECT space, project, task
        FROM phase_owners WHERE space = new.space AND phase = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS results_insert AFTER INSERT ON results BEGIN
    INSERT INTO changes (space, project, task) SELECT space, project, task
        FROM phase_owners WHERE space = new.space AND phase = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS check_looks_insert AFTER INSERT ON check_looks BEGIN
    INSERT INTO changes (space, task) SELECT p.space, p.task FROM results r
        JOIN phases p ON p.space = r.space AND p.id = r.phase
        WHERE r.space = new.space AND r.id = new.result;
END;

CREATE TRIGGER IF NOT EXISTS result_offers_insert AFTER INSERT ON result_offers BEGIN
    INSERT INTO changes (space, task) SELECT p.space, p.task FROM results r
        JOIN phases p ON p.space = r.space AND p.id = r.phase
        WHERE r.space = new.space AND r.id = new.result;
END;

CREATE TRIGGER IF NOT EXISTS result_offers_update AFTER UPDATE ON result_offers BEGIN
    INSERT INTO changes (space, task) SELECT p.space, p.task FROM results r
        JOIN phases p ON p.space = r.space AND p.id = r.phase
        WHERE r.space = new.space AND r.id = new.result;
END;

CREATE TRIGGER IF NOT EXISTS log_lines_insert AFTER INSERT ON log_lines BEGIN
    INSERT INTO changes (space, project, task) SELECT space, project, task
        FROM phase_owners WHERE space = new.space AND phase = new.phase;
END;

-- A decision can finish or reopen a task, which its project counts.

CREATE TRIGGER IF NOT EXISTS results_update AFTER UPDATE ON results BEGIN
    INSERT INTO changes (space, project, task) SELECT space, project, task
        FROM phase_owners WHERE space = new.space AND phase = new.phase;
    INSERT INTO changes (space, project) SELECT space, project FROM phases
        WHERE space = new.space AND id = new.phase AND project IS NOT NULL;
END;

CREATE TRIGGER IF NOT EXISTS checks_update AFTER UPDATE ON checks BEGIN
    INSERT INTO changes (space, task) SELECT DISTINCT p.space, p.task FROM phases p
        JOIN saves s ON s.space = p.space AND s.phase = p.id
        WHERE p.space = new.space AND p.project = new.project AND s.files = new.files
        AND p.task IS NOT NULL;
END;

-- One clock for everything below, in Unix milliseconds. It never goes back and never says the same
-- twice, so of two changes the later one always has the higher time.
CREATE TABLE IF NOT EXISTS clock (
    only INTEGER PRIMARY KEY CHECK (only = 1),
    last INTEGER NOT NULL
) STRICT;

-- What a task's plan says beside its design, and what was said about the task so far. `version`
-- goes up with every new flag or list of waits. `flag_at` is when the flag last changed. What a
-- source said about one of the same name before that counts once it is read again. `announced` is the furthest point in the news.
-- `free` is what was last said about `step`, and only counts while the task has waits. `done` is
-- since when it is done. Only `settle` writes the last four.
CREATE TABLE IF NOT EXISTS plans (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 0,
    flag TEXT CHECK (flag <> ''),
    flag_by_owner INTEGER NOT NULL DEFAULT 0 CHECK (flag_by_owner IN (0, 1)),
    flag_at INTEGER,
    announced TEXT,
    step TEXT,
    free INTEGER NOT NULL DEFAULT 0 CHECK (free IN (0, 1)),
    done INTEGER,
    PRIMARY KEY (space, task),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id)
) STRICT;

-- A step is `designing`, `phase` with its position, or `merging`. The points have no CHECK, here and
-- below, because SQLite cannot change one later and there will be more points. An unknown name is an
-- error when it is read.
CREATE TABLE IF NOT EXISTS waits (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    place INTEGER NOT NULL,
    step TEXT NOT NULL,
    other TEXT NOT NULL CHECK (other <> task),
    until TEXT NOT NULL,
    why TEXT NOT NULL,
    by_owner INTEGER NOT NULL CHECK (by_owner IN (0, 1)),
    PRIMARY KEY (space, task, place),
    UNIQUE (space, task, step, other, until),
    FOREIGN KEY (space, task) REFERENCES plans (space, task),
    FOREIGN KEY (space, other) REFERENCES tasks (space, id)
) STRICT;

CREATE INDEX IF NOT EXISTS waits_by_other ON waits (space, other);

-- What somebody said about a point outside Orchard. Another answer is another row. `at` is when the
-- answer changed and decides which one counts. `read_at` is when it was last read and decides
-- nothing. `fresh` is 0 while the source cannot be read. `name` is the connector or the owner, and
-- `proof` what it was read from: commits, the connector's record or the owner's note. `on_for` is
-- how far a flag is on.
CREATE TABLE IF NOT EXISTS words (
    id INTEGER PRIMARY KEY,
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('repository', 'connector', 'owner')),
    name TEXT NOT NULL,
    point TEXT NOT NULL,
    reached INTEGER NOT NULL CHECK (reached IN (0, 1)),
    result TEXT NOT NULL,
    flag TEXT,
    at INTEGER NOT NULL,
    read_at INTEGER NOT NULL,
    fresh INTEGER NOT NULL DEFAULT 1 CHECK (fresh IN (0, 1)),
    on_for TEXT,
    proof TEXT NOT NULL,
    FOREIGN KEY (space, task) REFERENCES plans (space, task),
    FOREIGN KEY (space, result) REFERENCES results (space, id),
    CHECK ((source = 'repository') = (name = '')),
    CHECK (source <> 'repository' OR point = 'merged'),
    CHECK (source <> 'owner' OR fresh = 1),
    CHECK ((flag IS NULL) = (point = 'merged')),
    CHECK (on_for IS NULL OR point <> 'merged')
) STRICT;

CREATE INDEX IF NOT EXISTS words_by_task ON words (space, task);

-- When the Host first looked which accepted results are in the project's base branch.
CREATE TABLE IF NOT EXISTS first_looks (
    space TEXT NOT NULL,
    project TEXT NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY (space, project),
    FOREIGN KEY (space, project) REFERENCES projects (space, id)
) STRICT;

-- What the Lead and the owner are told, once and in this order. It is saved with the change that it
-- is about, so a crash loses none. `news_tasks` are the tasks that it names.
CREATE TABLE IF NOT EXISTS news (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    says TEXT NOT NULL,
    at INTEGER NOT NULL
) STRICT;

CREATE TABLE IF NOT EXISTS news_tasks (
    seq INTEGER NOT NULL,
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    PRIMARY KEY (seq, task),
    FOREIGN KEY (seq) REFERENCES news (seq),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id)
) STRICT;

-- The last piece of news that a run of a Lead was given. The next run gets what is newer than the last
-- one of a run that finished.
CREATE TABLE IF NOT EXISTS lead_news (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    seq INTEGER NOT NULL,
    PRIMARY KEY (space, phase, generation),
    FOREIGN KEY (space, phase, generation) REFERENCES runs (space, phase, generation),
    FOREIGN KEY (seq) REFERENCES news (seq)
) STRICT;

-- What the owner and the Leads of a project wrote to each other. It outlives every run. The run is
-- the one that read the owner's message last, or the one that wrote the Lead's. A message of the
-- owner is answered once a Lead wrote back and named it or a later one, and `answer` is what it
-- wrote. One that the owner took back answers itself, so nobody waits for an answer to it, and no
-- agent and no page gets its words. `given` is when that run got it, and empty if that was before
-- Orchard wrote it down.
CREATE TABLE IF NOT EXISTS lead_messages (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    project TEXT NOT NULL,
    speaker TEXT NOT NULL CHECK (speaker IN ('owner', 'lead')),
    written_by TEXT NOT NULL,
    says TEXT NOT NULL CHECK (trim(says) <> ''),
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    phase TEXT NOT NULL,
    generation INTEGER,
    call TEXT,
    answer INTEGER REFERENCES lead_messages (seq),
    given TEXT,
    receipt TEXT,
    UNIQUE (space, phase, generation, call),
    CHECK (speaker = 'owner' OR (generation IS NOT NULL AND call IS NOT NULL AND answer IS NULL)),
    FOREIGN KEY (space, project) REFERENCES projects (space, id),
    FOREIGN KEY (space, phase) REFERENCES phases (space, id),
    FOREIGN KEY (space, phase, generation) REFERENCES runs (space, phase, generation)
) STRICT;

-- A talk of the owner with an agent that belongs to no project, see decision 017. Its runs are those
-- of its phase, which nothing else has.
CREATE TABLE IF NOT EXISTS threads (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    phase TEXT NOT NULL,
    -- The last message that the owner had on screen, on any of their devices.
    seen INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (space, id),
    UNIQUE (space, phase),
    FOREIGN KEY (space, phase) REFERENCES phases (space, id)
) STRICT;

-- The owner put this thread away when `newest` was its last message. A later one brings it back, and
-- so does the moment `until`, in milliseconds since 1970. Without that it is settled. `back` says that
-- the moment came, whatever the clock says later, and that no page has shown the thread since.
CREATE TABLE IF NOT EXISTS threads_away (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    newest INTEGER NOT NULL,
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    until INTEGER,
    back INTEGER NOT NULL DEFAULT 0 CHECK (back IN (0, 1)),
    PRIMARY KEY (space, id),
    FOREIGN KEY (space, id) REFERENCES threads (space, id)
) STRICT;

-- The one folder that the agents of a thread read. The owner chose it when they began the thread, and
-- it never changes. `git` is where its branches really are, as the owner confirmed it.
CREATE TABLE IF NOT EXISTS thread_folders (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    folder TEXT NOT NULL,
    git TEXT NOT NULL,
    PRIMARY KEY (space, phase),
    FOREIGN KEY (space, phase) REFERENCES threads (space, phase)
) STRICT;

-- The commit of that folder that a run got a copy of.
CREATE TABLE IF NOT EXISTS thread_reads (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    branch TEXT NOT NULL,
    version TEXT NOT NULL,
    PRIMARY KEY (space, phase, generation),
    FOREIGN KEY (space, phase, generation) REFERENCES runs (space, phase, generation),
    FOREIGN KEY (space, phase) REFERENCES thread_folders (space, phase)
) STRICT;

-- A thread that the owner handed to a project's Lead together with this message, up to its message
-- `newest`. What came later reaches the Lead only if they hand it over again.
CREATE TABLE IF NOT EXISTS thread_handovers (
    message INTEGER PRIMARY KEY REFERENCES lead_messages (seq),
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    newest INTEGER NOT NULL REFERENCES thread_messages (seq),
    FOREIGN KEY (space, phase) REFERENCES threads (space, phase)
) STRICT;

CREATE INDEX IF NOT EXISTS thread_handovers_by_phase ON thread_handovers (space, phase);

-- What the owner had before them when they wrote this to a Lead: a task, or in it a question, a result
-- or an artifact with the ID `thing`. `says` is what they and the Lead read about it.
CREATE TABLE IF NOT EXISTS lead_abouts (
    message INTEGER PRIMARY KEY REFERENCES lead_messages (seq),
    space TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('task', 'question', 'result', 'artifact')),
    task TEXT NOT NULL,
    thing TEXT,
    says TEXT NOT NULL CHECK (trim(says) <> ''),
    CHECK ((kind = 'task') = (thing IS NULL)),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id)
) STRICT;

-- A line across what the owner and the Leads of a project wrote, below the message `after`. At
-- 'refreshed' the owner let the Lead begin anew: no later run gets what stands above, except what still
-- has no answer. At 'changed' they chose another account, model or effort. `was` and `now` say which,
-- and are empty if the project had no Lead. `ended` is the run that this stopped.
CREATE TABLE IF NOT EXISTS lead_marks (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    project TEXT NOT NULL,
    after INTEGER NOT NULL REFERENCES lead_messages (seq),
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    what TEXT NOT NULL CHECK (what IN ('refreshed', 'changed')),
    was TEXT CHECK (json_valid(was)),
    now TEXT CHECK (json_valid(now)),
    ended INTEGER,
    FOREIGN KEY (space, project) REFERENCES projects (space, id)
) STRICT;

CREATE INDEX IF NOT EXISTS lead_marks_by_message ON lead_marks (after);
CREATE INDEX IF NOT EXISTS lead_marks_by_project ON lead_marks (space, project, what);

-- The initiative in which the owner wants what they ask of a project's Lead with this message.
CREATE TABLE IF NOT EXISTS wished_in (
    message INTEGER PRIMARY KEY REFERENCES lead_messages (seq),
    space TEXT NOT NULL,
    initiative TEXT NOT NULL,
    FOREIGN KEY (space, initiative) REFERENCES initiatives (space, id)
) STRICT;

-- The threads that a run of a Lead really got to read. It may name only these in a list.
CREATE TABLE IF NOT EXISTS thread_given (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    thread TEXT NOT NULL,
    PRIMARY KEY (space, phase, generation, thread),
    FOREIGN KEY (space, phase, generation) REFERENCES runs (space, phase, generation),
    FOREIGN KEY (space, thread) REFERENCES threads (space, id)
) STRICT;

-- The thread that a task came from. The owner had it beside them when they wrote the task, or a Lead
-- that was given it made the task of it. It only says where the task came from, and nobody may do more
-- because of it. A thread can become several tasks.
CREATE TABLE IF NOT EXISTS thread_tasks (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    phase TEXT NOT NULL,
    PRIMARY KEY (space, task),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id),
    FOREIGN KEY (space, phase) REFERENCES threads (space, phase)
) STRICT;

CREATE INDEX IF NOT EXISTS thread_tasks_by_phase ON thread_tasks (space, phase);

-- The same as `lead_messages`, for a thread.
CREATE TABLE IF NOT EXISTS thread_messages (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    speaker TEXT NOT NULL CHECK (speaker IN ('owner', 'agent')),
    written_by TEXT NOT NULL,
    says TEXT NOT NULL CHECK (trim(says) <> ''),
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    phase TEXT NOT NULL,
    generation INTEGER,
    call TEXT,
    answer INTEGER REFERENCES thread_messages (seq),
    given TEXT,
    receipt TEXT,
    UNIQUE (space, phase, generation, call),
    CHECK (speaker = 'owner' OR (generation IS NOT NULL AND call IS NOT NULL AND answer IS NULL)),
    FOREIGN KEY (space, phase) REFERENCES threads (space, phase),
    FOREIGN KEY (space, phase, generation) REFERENCES runs (space, phase, generation)
) STRICT;

CREATE INDEX IF NOT EXISTS thread_messages_by_phase ON thread_messages (space, phase, seq);
-- For the list of all threads, which says in each whether something waits.
CREATE INDEX IF NOT EXISTS thread_messages_waiting ON thread_messages (space, phase)
    WHERE speaker = 'owner' AND answer IS NULL;

CREATE TRIGGER IF NOT EXISTS threads_seen AFTER UPDATE OF seen ON threads BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.id);
END;

CREATE TRIGGER IF NOT EXISTS threads_away_insert AFTER INSERT ON threads_away BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.id);
END;

CREATE TRIGGER IF NOT EXISTS threads_away_update AFTER UPDATE OF back ON threads_away BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.id);
END;

CREATE TRIGGER IF NOT EXISTS threads_away_delete AFTER DELETE ON threads_away BEGIN
    INSERT INTO changes (space, project) VALUES (old.space, old.id);
END;

CREATE TRIGGER IF NOT EXISTS thread_handovers_insert AFTER INSERT ON thread_handovers BEGIN
    INSERT INTO changes (space, project) SELECT space, id FROM threads
        WHERE space = new.space AND phase = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS thread_tasks_insert AFTER INSERT ON thread_tasks BEGIN
    INSERT INTO changes (space, project) SELECT space, id FROM threads
        WHERE space = new.space AND phase = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS thread_messages_insert AFTER INSERT ON thread_messages BEGIN
    INSERT INTO changes (space, project) SELECT space, id FROM threads
        WHERE space = new.space AND phase = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS thread_messages_update AFTER UPDATE ON thread_messages BEGIN
    INSERT INTO changes (space, project) SELECT space, id FROM threads
        WHERE space = new.space AND phase = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS lead_messages_insert AFTER INSERT ON lead_messages BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
END;

CREATE TRIGGER IF NOT EXISTS lead_messages_update AFTER UPDATE ON lead_messages BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
END;

CREATE TRIGGER IF NOT EXISTS lead_marks_insert AFTER INSERT ON lead_marks BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
END;

-- The owner took a choice back.
CREATE TRIGGER IF NOT EXISTS lead_marks_delete AFTER DELETE ON lead_marks BEGIN
    INSERT INTO changes (space, project) VALUES (old.space, old.project);
END;

-- What a task has reached shows on every task that waits for it too.
CREATE TRIGGER IF NOT EXISTS plans_update AFTER UPDATE ON plans BEGIN
    INSERT INTO changes (space, task) SELECT DISTINCT space, task FROM waits
        WHERE space = new.space AND other = new.task;
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

-- A task that is done, or not any more, can end its initiative.
CREATE TRIGGER IF NOT EXISTS plans_done AFTER UPDATE OF done ON plans
WHEN old.done IS NOT new.done BEGIN
    INSERT INTO changes (space, project) SELECT space, project FROM tasks
        WHERE space = new.space AND id = new.task;
END;

CREATE TRIGGER IF NOT EXISTS words_update AFTER UPDATE OF on_for ON words
WHEN old.on_for IS NOT new.on_for BEGIN
    INSERT INTO changes (space, task) SELECT DISTINCT space, task FROM waits
        WHERE space = new.space AND other = new.task;
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

-- Whether it can be read now shows too, but nothing happened to the task, so it keeps its time.
CREATE TRIGGER IF NOT EXISTS words_read AFTER UPDATE OF fresh ON words
WHEN old.fresh <> new.fresh BEGIN
    INSERT INTO changes (space, task, at) SELECT space, task, at FROM changes
        WHERE space = new.space AND project = '' AND (task = new.task OR task IN
            (SELECT task FROM waits WHERE space = new.space AND other = new.task));
END;

-- An initiative belongs to one project. `confirmed` is when the owner said that it is complete. It
-- stays until they open it again, which sets `opened_again`. Whether every worker of it has stopped
-- is read from the workers.
CREATE TABLE IF NOT EXISTS initiatives (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    project TEXT NOT NULL,
    name TEXT NOT NULL,
    goal TEXT NOT NULL,
    reached_when TEXT NOT NULL,
    wanted_by TEXT,
    version INTEGER NOT NULL DEFAULT 1,
    confirmed INTEGER,
    confirmed_by TEXT,
    opened_again INTEGER,
    PRIMARY KEY (space, id),
    UNIQUE (space, id, project),
    FOREIGN KEY (space, project) REFERENCES projects (space, id),
    CHECK ((confirmed IS NULL) = (confirmed_by IS NULL))
) STRICT;

-- The initiative of a task, if it has one. Both are in the same project.
CREATE TABLE IF NOT EXISTS members (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    project TEXT NOT NULL,
    initiative TEXT NOT NULL,
    PRIMARY KEY (space, task),
    FOREIGN KEY (space, task, project) REFERENCES tasks (space, id, project),
    FOREIGN KEY (space, initiative, project) REFERENCES initiatives (space, id, project)
) STRICT;

-- What the owner sent, or began to send, to the place of the project. It is written down before
-- anything leaves this computer, with all that goes into the commit, so a second try makes the same
-- one. `at` is in seconds, as in the commit. `tries` goes up with every tap that sends.
-- `branch_there` and `request_there` say what arrived there, as far as anybody knows, and `yes` stays
-- also if somebody removed it. `seen` is what a look found that somebody else did with it, or why it
-- could not look. `as_sent` is 0 if somebody went on with the branch, and `stood` is how the pull
-- request was when Orchard asked last. `merged_as` is the commit that has the work since the merge,
-- as the place says, unless something else than ours was merged. `unsure_since` is in milliseconds,
-- from when nobody knew.
-- Everybody could read it when the owner agreed if it was `public`, and everybody in the company that
-- owns the repository if it was `internal`. `let_be` is 1 if the owner left one as it is that did not
-- get to the end, until they send it on.
-- `onto` is the number of the open pull request that gets this as another commit on top of `parent`,
-- instead of one of its own. `later` is the one that the owner sent after this one was opened. It
-- counts for the task then, and this one stays as it was.
-- `chose` is what the project's settings said about who opens it, and `opens` the kind that this led to.
-- Without one `gh` does. `operation` is for that kind alone. `shown` stands for how that kind opened
-- one there when the owner agreed, with its files and all that they changed about it.
-- `confirms` is the kind that the owner saw it become an artifact of, so their yes counts for that link.
-- That holds only if it is `verified`: when Orchard first saw it, it was open, had exactly `commit_id`,
-- was a draft or none as the owner had sent it, and was opened `by_us`. That is 0 if somebody else may
-- have opened it. `is_draft` is what it was then.
-- `artifact` is what it became for the task. It is written in the step that links it, and stays if the
-- owner takes that off the task, so nothing links it a second time.
-- `request_title` is the title of the pull request if the commit has another one. `allowed_by` is the
-- number of the action rule that sent it without a tap, and `sent_by` then who set that rule. Orchard
-- goes on with such a one once by itself, and after `rule_ended` only the owner does. `stopped` is how many
-- of the `tries` ended because of what the owner did meanwhile, such as a pause. They are not that once.
-- `by_design` is there instead of `allowed_by` for a draft that a row of `draft_rights` let be opened, or
-- for another commit of one. Then `result` need not be accepted. Once the whole task is accepted with
-- the same files, a trigger puts the accepted one there.
-- `line` is the change of the task whose work this is. Each has its own, and one that counts.
-- `merge` counts up with each merge that Orchard notices, because the one sent last is not the one merged last.
-- Those from before it was there got theirs from `words`.
CREATE TABLE IF NOT EXISTS sendings (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    task TEXT NOT NULL,
    result TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind = 'github'),
    host TEXT NOT NULL,
    repository TEXT NOT NULL,
    public INTEGER NOT NULL CHECK (public IN (0, 1)),
    base TEXT NOT NULL,
    branch TEXT NOT NULL,
    parent TEXT NOT NULL,
    files TEXT NOT NULL,
    author TEXT NOT NULL,
    title TEXT NOT NULL,
    text TEXT NOT NULL,
    credit TEXT NOT NULL,
    at INTEGER NOT NULL,
    sent_by TEXT NOT NULL,
    commit_id TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('sending', 'half', 'opened', 'set_aside')),
    tries INTEGER NOT NULL DEFAULT 1,
    branch_there TEXT NOT NULL DEFAULT 'no' CHECK (branch_there IN ('no', 'yes', 'maybe')),
    request_there TEXT NOT NULL DEFAULT 'no' CHECK (request_there IN ('no', 'yes', 'maybe')),
    number INTEGER,
    as_sent INTEGER NOT NULL DEFAULT 1 CHECK (as_sent IN (0, 1)),
    stood TEXT CHECK (stood IN ('open', 'closed', 'merged')),
    unsure_since INTEGER,
    seen TEXT NOT NULL DEFAULT '',
    problem TEXT NOT NULL DEFAULT '',
    internal INTEGER NOT NULL DEFAULT 0 CHECK (internal IN (0, 1)),
    merged_as TEXT,
    let_be INTEGER NOT NULL DEFAULT 0 CHECK (let_be IN (0, 1)),
    onto INTEGER,
    later TEXT,
    joined TEXT,
    draft INTEGER NOT NULL DEFAULT 0 CHECK (draft IN (0, 1)),
    chose TEXT,
    shown TEXT,
    opens TEXT,
    confirms TEXT,
    operation TEXT NOT NULL DEFAULT '',
    artifact TEXT,
    is_draft INTEGER NOT NULL DEFAULT 0 CHECK (is_draft IN (0, 1)),
    verified INTEGER NOT NULL DEFAULT 0 CHECK (verified IN (0, 1)),
    by_us INTEGER NOT NULL DEFAULT 1 CHECK (by_us IN (0, 1)),
    -- Only a matching answer from the create call itself, never a later search.
    created INTEGER NOT NULL DEFAULT 0 CHECK (created IN (0, 1)),
    request_title TEXT,
    allowed_by INTEGER,
    rule_ended INTEGER NOT NULL DEFAULT 0 CHECK (rule_ended IN (0, 1)),
    wish TEXT,
    asked INTEGER NOT NULL DEFAULT 0 CHECK (asked IN (0, 1)),
    stopped INTEGER NOT NULL DEFAULT 0,
    by_design INTEGER,
    merge INTEGER,
    line TEXT,
    stands_on TEXT,
    PRIMARY KEY (space, id),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id),
    FOREIGN KEY (space, result) REFERENCES results (space, id),
    CHECK ((state = 'opened') = (number IS NOT NULL)),
    CHECK ((state = 'opened') = (stood IS NOT NULL)),
    CHECK ((state = 'opened') = (request_there = 'yes')),
    CHECK ((unsure_since IS NOT NULL) = ('maybe' IN (branch_there, request_there)))
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS sent_once ON sendings (space, line)
    WHERE state <> 'set_aside' AND later IS NULL;
CREATE INDEX IF NOT EXISTS sendings_by_task ON sendings (space, task);

-- `sent_once` holds nothing back that has no `line`.
CREATE TRIGGER IF NOT EXISTS a_pull_request_is_of_one_change BEFORE INSERT ON sendings
WHEN NOT EXISTS (SELECT 1 FROM lines l WHERE l.space = new.space AND l.id = new.line AND l.task = new.task)
    OR EXISTS (SELECT 1 FROM results r JOIN phases p ON p.space = r.space AND p.id = r.phase
        WHERE r.space = new.space AND r.id = new.result AND p.line IS NOT new.line) BEGIN
    SELECT RAISE(ABORT, 'what is sent is the work of one change of its task');
END;

CREATE TRIGGER IF NOT EXISTS a_pull_request_stays_with_its_change BEFORE UPDATE OF task, line, result ON sendings
WHEN (new.task, new.line) IS NOT (old.task, old.line)
    OR EXISTS (SELECT 1 FROM results r JOIN phases p ON p.space = r.space AND p.id = r.phase
        WHERE r.space = new.space AND r.id = new.result AND p.line IS NOT new.line) BEGIN
    SELECT RAISE(ABORT, 'what is sent stays the work of one change of its task');
END;

-- A draft can become the sending of a later result with the same files.
-- Keep each association. No first row means that the sending predates this record.
CREATE TABLE IF NOT EXISTS sending_results (
    space TEXT NOT NULL,
    sending TEXT NOT NULL,
    commit_id TEXT NOT NULL,
    result TEXT NOT NULL,
    first INTEGER NOT NULL CHECK (first IN (0, 1)),
    PRIMARY KEY (space, sending, commit_id, result),
    FOREIGN KEY (space, sending) REFERENCES sendings (space, id) ON DELETE CASCADE,
    FOREIGN KEY (space, result) REFERENCES results (space, id) ON DELETE CASCADE
) STRICT;

CREATE TRIGGER IF NOT EXISTS sending_result_changed AFTER UPDATE OF result, commit_id ON sendings
WHEN new.result <> old.result OR new.commit_id <> old.commit_id BEGIN
    INSERT OR IGNORE INTO sending_results (space, sending, commit_id, result, first)
        VALUES (old.space, old.id, old.commit_id, old.result, 0),
               (new.space, new.id, new.commit_id, new.result, 0);
END;

-- With the approval of a design the owner let Orchard open a draft for the task, and put later commits
-- onto it. It is for that `publication` and that `revision` of the design alone, and `pause` is the
-- newest pause of the project then, so a later one of any of them ends it. `kind` opens it, and `digest`
-- stands for how that kind did it then. `binds` is what `says` names, as in `action_rules`. A row never
-- changes but for its end.
CREATE TABLE IF NOT EXISTS draft_rights (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    publication INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    pause INTEGER NOT NULL,
    kind TEXT NOT NULL,
    digest TEXT NOT NULL,
    binds TEXT NOT NULL CHECK (json_valid(binds)),
    says TEXT NOT NULL,
    set_by TEXT NOT NULL,
    set_at INTEGER NOT NULL,
    ended_by TEXT,
    ended_at INTEGER,
    FOREIGN KEY (space, task) REFERENCES tasks (space, id),
    FOREIGN KEY (space, task, publication) REFERENCES publications (space, task, number),
    CHECK ((ended_by IS NULL) = (ended_at IS NULL))
) STRICT;

CREATE INDEX IF NOT EXISTS draft_rights_by_task ON draft_rights (space, task);

-- Old approvals have no row. One yes is for an approved design, one builder and its account.
-- The set of people can narrow after approval. Adding one needs a new yes.
CREATE TABLE IF NOT EXISTS review_rights (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    publication INTEGER NOT NULL,
    builder TEXT NOT NULL,
    revision INTEGER NOT NULL,
    pause INTEGER NOT NULL,
    starts_with INTEGER NOT NULL REFERENCES beforehand(number),
    draft INTEGER NOT NULL REFERENCES draft_rights(number),
    sign_outs INTEGER,
    known_as TEXT,
    kind_yes INTEGER NOT NULL,
    overrides INTEGER NOT NULL DEFAULT 0,
    reviewers TEXT NOT NULL CHECK (json_type(reviewers) = 'array' AND json_array_length(reviewers) > 0),
    since INTEGER NOT NULL,
    starts INTEGER NOT NULL CHECK (starts BETWEEN 1 AND 10),
    rounds INTEGER NOT NULL CHECK (rounds BETWEEN 1 AND 3),
    answer INTEGER NOT NULL CHECK (answer IN (0,1)),
    owner TEXT NOT NULL,
    at INTEGER NOT NULL,
    ended INTEGER,
    UNIQUE (space, number),
    FOREIGN KEY (space, task, publication) REFERENCES publications (space, task, number),
    FOREIGN KEY (space, builder) REFERENCES phases (space, id)
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS one_review_right ON review_rights(space, task) WHERE ended IS NULL;

-- Even a right to both read and reply from before this table allows no repair.
CREATE TABLE IF NOT EXISTS repair_rights (
    number INTEGER PRIMARY KEY REFERENCES review_rights(number)
) STRICT;

-- One read-only run for the entries waiting on the same draft when the quiet period ends.
-- The result names the builder generation. Sending and link are both needed: a later link to
-- the same pull request does not receive the right of an earlier one.
CREATE TABLE IF NOT EXISTS review_batches (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    allowed_by INTEGER NOT NULL,
    sending TEXT NOT NULL,
    link TEXT NOT NULL,
    reading INTEGER NOT NULL,
    head TEXT NOT NULL,
    result TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY (space, id),
    UNIQUE (space, phase, generation),
    FOREIGN KEY (space, allowed_by) REFERENCES review_rights (space, number),
    FOREIGN KEY (space, sending) REFERENCES sendings (space, id),
    FOREIGN KEY (space, link) REFERENCES artifact_links (space, id),
    FOREIGN KEY (space, result) REFERENCES results (space, id),
    FOREIGN KEY (space, phase, generation) REFERENCES workers (space, phase, generation)
) STRICT;

-- seq points to the exact entry, text and author as they were at that revision. One verdict
-- covers a group on the same line. The action carries the operation and the reply receipt.
CREATE TABLE IF NOT EXISTS review_questions (
    space TEXT NOT NULL,
    batch TEXT NOT NULL,
    thread TEXT NOT NULL,
    seq INTEGER NOT NULL,
    position INTEGER NOT NULL CHECK (position BETWEEN 1 AND 10),
    conversation TEXT NOT NULL CHECK (json_type(conversation)='array'),
    updated TEXT NOT NULL,
    opinion TEXT CHECK (opinion IN ('question','disagree','inside','outside','unsure')),
    words TEXT,
    action TEXT,
    ended INTEGER,
    PRIMARY KEY (space, batch, thread),
    UNIQUE (space, batch, position),
    UNIQUE (space, seq),
    UNIQUE (space, action),
    FOREIGN KEY (space, batch) REFERENCES review_batches (space, id),
    FOREIGN KEY (space, seq) REFERENCES artifact_news (space, seq),
    FOREIGN KEY (space, action) REFERENCES artifact_actions (space, id),
    CHECK ((opinion IS NULL) = (words IS NULL)),
    CHECK (action IS NULL OR (opinion IS NOT NULL AND opinion IN ('question','disagree')))
) STRICT;

-- One reservation per exact request, kept across a change of head. The original question
-- and acceptance remain history. An answer here is about a different, newly accepted commit.
CREATE TABLE IF NOT EXISTS review_repairs (
    space TEXT NOT NULL,
    taken_over INTEGER NOT NULL DEFAULT 0 CHECK (taken_over IN (0,1)),
    seq INTEGER NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    attempt INTEGER NOT NULL,
    at INTEGER NOT NULL,
    action TEXT,
    PRIMARY KEY (space, seq),
    UNIQUE (space, phase, generation),
    UNIQUE (space, action),
    FOREIGN KEY (space, seq) REFERENCES review_questions(space, seq),
    FOREIGN KEY (space, phase, generation) REFERENCES workers(space, phase, generation),
    FOREIGN KEY (space, action) REFERENCES artifact_actions(space, id)
) STRICT;

-- A later review that already ran once is owed one new look at the repaired work.
-- Its original approval must still hold. A manual start consumes this slot too.
CREATE TABLE IF NOT EXISTS repair_rechecks (
    space TEXT NOT NULL,
    seq INTEGER NOT NULL,
    phase TEXT NOT NULL,
    follows INTEGER NOT NULL,
    PRIMARY KEY (space, seq, phase),
    FOREIGN KEY (space,seq) REFERENCES review_repairs(space,seq),
    FOREIGN KEY (space,phase,follows) REFERENCES workers(space,phase,generation)
) STRICT;

-- Only a wait for tries or budget can go on under the same approval.
-- A permanent referral or a dismissal ends the conversation for this approval.
-- The allowance can run out before there is a batch.
CREATE TABLE IF NOT EXISTS review_referrals (
    space TEXT NOT NULL,
    allowed_by INTEGER NOT NULL,
    thread TEXT NOT NULL,
    seq INTEGER NOT NULL,
    reason TEXT NOT NULL,
    at INTEGER NOT NULL,
    waiting TEXT CHECK (waiting IN ('tries','spent','not_set')),
    PRIMARY KEY (space, allowed_by, thread),
    FOREIGN KEY (space, allowed_by) REFERENCES review_rights(space,number),
    FOREIGN KEY (space, seq) REFERENCES artifact_news(space,seq)
) STRICT;

CREATE TRIGGER IF NOT EXISTS end_reviews_after_removing_a_writer AFTER DELETE ON news_people
WHEN NOT old.everyone BEGIN
    UPDATE review_rights SET ended=CAST(unixepoch('subsec')*1000 AS INTEGER)
    WHERE space=old.space AND ended IS NULL AND draft IN
        (SELECT number FROM draft_rights WHERE space=old.space AND kind=old.kind)
    AND EXISTS (SELECT 1 FROM json_each(reviewers) WHERE value=old.person);
END;

-- Somebody besides the owner wants to open something for the work of a task. It is about what the run
-- `generation` of `phase` hands in, and only the owner or a rule of theirs makes anything of it. `by`
-- is `rule` if nobody asked, and a rule for by itself could not do it: `problem` says why. That is also
-- why one that a rule covers waits for the owner. `input` is what the agent proposed, and `how` stands
-- for the place and for how it was opened there then. Everything else about how it stands follows from
-- the work, so it is not written down. A change of a task has only one open, and `line` is that change.
--
-- A no holds for the whole change: no rule opens anything for it until `back`, when the owner let the
-- rule count there again. They put away one that nobody can send any more, and that is no no. `turn` and
-- `back` are of the one `clock`.
CREATE TABLE IF NOT EXISTS create_wishes (
    space TEXT NOT NULL,
    id TEXT NOT NULL,
    task TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    by TEXT NOT NULL CHECK (by IN ('agent', 'lead', 'rule')),
    input TEXT NOT NULL CHECK (json_valid(input)),
    why TEXT NOT NULL,
    how TEXT NOT NULL,
    problem TEXT NOT NULL DEFAULT '',
    state TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'sent', 'declined', 'replaced',
        'put_away')),
    turn INTEGER NOT NULL,
    at INTEGER NOT NULL,
    asked_by TEXT,
    ended_by TEXT,
    ended_at INTEGER,
    back INTEGER,
    back_by TEXT,
    line TEXT,
    PRIMARY KEY (space, id),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id),
    FOREIGN KEY (space, phase, generation) REFERENCES workers (space, phase, generation),
    CHECK ((state = 'open') = (ended_at IS NULL)),
    CHECK ((back IS NULL) = (back_by IS NULL)),
    CHECK (back IS NULL OR state = 'declined')
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS one_wish ON create_wishes (space, line) WHERE state = 'open';
CREATE UNIQUE INDEX IF NOT EXISTS one_wish_for_a_call ON create_wishes (space, asked_by);

CREATE TRIGGER IF NOT EXISTS a_wish_is_for_one_change BEFORE INSERT ON create_wishes
WHEN NOT EXISTS (SELECT 1 FROM phases p WHERE p.space = new.space AND p.id = new.phase
    AND p.task = new.task AND p.line = new.line) BEGIN
    SELECT RAISE(ABORT, 'a wish is for the work of one change of its task');
END;

CREATE TRIGGER IF NOT EXISTS a_wish_stays_with_its_change BEFORE UPDATE OF task, phase, line ON create_wishes
WHEN (new.task, new.phase, new.line) IS NOT (old.task, old.phase, old.line) BEGIN
    SELECT RAISE(ABORT, 'a wish stays for the work of one change of its task');
END;

-- A task is dropped from `at` until the owner takes it up again. `initiative` is the one that was
-- completed with the same tap, if that dropped it.
CREATE TABLE IF NOT EXISTS drops (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    at INTEGER NOT NULL,
    by TEXT NOT NULL,
    note TEXT NOT NULL,
    initiative TEXT,
    taken_up INTEGER,
    taken_up_by TEXT,
    PRIMARY KEY (space, task, at),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id),
    FOREIGN KEY (space, initiative) REFERENCES initiatives (space, id),
    CHECK ((taken_up IS NULL) = (taken_up_by IS NULL))
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS dropped_once ON drops (space, task) WHERE taken_up IS NULL;

-- The owner took this task up again at `at`, on the one clock, or opened its complete `initiative` again.
-- Until they let their rules act for it once more, which takes the row away, a rule only asks them. If it came back more
-- than once until then, `began` is the first time.
CREATE TABLE IF NOT EXISTS resting_rules (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    at INTEGER NOT NULL,
    began INTEGER NOT NULL,
    initiative TEXT,
    PRIMARY KEY (space, task),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id),
    FOREIGN KEY (space, initiative) REFERENCES initiatives (space, id)
) STRICT;

-- What rules did not ask about when the owner let them act for the task again, so nobody saw it. Such a rule still asks
-- while the artifact is the `same` as then for every look, or if it was `unread` then. A rule with a higher number than
-- `rules` came later. What an override allows everywhere has no number, so it counts as from before. `seen` lists the
-- actions that the owner did see, and `asked` those that a rule asked about since and that wait for the next such tap.
-- With an empty `artifact` it is about opening this `line` for `result`, also as the action, and `sending` is one that no
-- rule tries once more, and `opened` one that may have opened something by then which was not linked. Once it is, that
-- artifact gets a row of its own.
CREATE TABLE IF NOT EXISTS still_resting (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    artifact TEXT NOT NULL,
    at INTEGER NOT NULL,
    initiative TEXT,
    stands TEXT NOT NULL DEFAULT 'same' CHECK (stands IN ('same', 'unread', 'other')),
    result TEXT,
    sending TEXT,
    opened TEXT,
    rules INTEGER NOT NULL DEFAULT 0,
    uncertain_through INTEGER,
    seen TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(seen)),
    asked TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(asked)),
    line TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (space, task, artifact, line),
    CHECK ((artifact = '') = (line <> '')),
    CHECK ((artifact = '') = (result IS NOT NULL)),
    CHECK (artifact = '' OR sending IS NULL AND opened IS NULL),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id),
    FOREIGN KEY (space, initiative) REFERENCES initiatives (space, id)
) STRICT;

CREATE TRIGGER IF NOT EXISTS drafts_of_dropped_task AFTER INSERT ON drops BEGIN
    UPDATE artifact_actions SET state = 'outdated', why = 'Its task was dropped.'
    WHERE space = new.space AND task = new.task AND state = 'asks';
END;

-- What happened to a task, once for each artifact that was linked to it then. The Host tells the kind
-- if that wants to hear it, and then the moment stays only for the drafts that came of it. `result` is
-- there if it is about one. `at` is in Unix milliseconds.
CREATE TABLE IF NOT EXISTS artifact_moments (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    link TEXT NOT NULL,
    name TEXT NOT NULL CHECK (name IN ('linked', 'unlinked', 'phase_started', 'result_ready',
        'result_accepted', 'task_done', 'task_dropped')),
    phase TEXT,
    result TEXT,
    at INTEGER NOT NULL,
    told INTEGER NOT NULL DEFAULT 0 CHECK (told IN (0, 1)),
    tries INTEGER NOT NULL DEFAULT 0,
    not_before INTEGER NOT NULL DEFAULT 0,
    FOREIGN KEY (space, link) REFERENCES artifact_links (space, id),
    FOREIGN KEY (space, phase) REFERENCES phases (space, id),
    FOREIGN KEY (space, result) REFERENCES results (space, id)
) STRICT;

-- `counts` is 0 once the reason is over. That a link ended or a task was dropped is a reason until
-- somebody links it or takes the task up again. A moment that still waits goes in the step that ends
-- its reason, so nothing that happens later brings it back.
CREATE VIEW IF NOT EXISTS moments_now AS
SELECT m.*, l.artifact, l.task,
    a.gone = 0 AND CASE m.name
        WHEN 'unlinked' THEN NOT EXISTS (SELECT 1 FROM artifact_links o WHERE o.space = l.space
            AND o.artifact = l.artifact AND o.task = l.task AND o.ended IS NULL)
        ELSE l.ended IS NULL AND (m.name = 'task_dropped') = EXISTS (SELECT 1 FROM drops d
                WHERE d.space = l.space AND d.task = l.task AND d.taken_up IS NULL)
            AND (m.name <> 'task_done' OR EXISTS (SELECT 1 FROM plans p
                WHERE p.space = l.space AND p.task = l.task AND p.done IS NOT NULL))
            AND (m.result IS NULL OR EXISTS (SELECT 1 FROM results r WHERE r.space = m.space
                AND r.id = m.result AND r.superseded = 0 AND r.decision IS NOT 'sent_back'))
    END AS counts
FROM artifact_moments m JOIN artifact_links l ON l.space = m.space AND l.id = m.link
JOIN artifacts a ON a.space = l.space AND a.id = l.artifact;

CREATE TRIGGER IF NOT EXISTS moment_linked AFTER INSERT ON artifact_links BEGIN
    INSERT INTO artifact_moments (space, link, name, at) VALUES (new.space, new.id, 'linked', new.at);
END;

CREATE TRIGGER IF NOT EXISTS moment_unlinked AFTER UPDATE OF ended ON artifact_links
WHEN new.ended IS NOT NULL AND old.ended IS NULL BEGIN
    INSERT INTO artifact_moments (space, link, name, at)
    VALUES (new.space, new.id, 'unlinked', new.ended);
END;

-- Its first run, and not each one that goes on with it.
CREATE TRIGGER IF NOT EXISTS moment_phase_started AFTER INSERT ON runs BEGIN
    INSERT INTO artifact_moments (space, link, name, phase, result, at)
    SELECT l.space, l.id, 'phase_started', p.id, NULL, CAST(unixepoch('subsec') * 1000 AS INTEGER)
    FROM phases p JOIN artifact_links l ON l.space = p.space AND l.task = p.task AND l.ended IS NULL
    WHERE p.space = new.space AND p.id = new.phase AND NOT EXISTS (SELECT 1 FROM runs r
        WHERE r.space = p.space AND r.phase = p.id AND r.generation > p.redo_after
        AND r.generation < new.generation);
END;

CREATE TRIGGER IF NOT EXISTS moment_result_ready AFTER INSERT ON results BEGIN
    INSERT INTO artifact_moments (space, link, name, phase, result, at)
    SELECT l.space, l.id, 'result_ready', p.id, new.id, CAST(unixepoch('subsec') * 1000 AS INTEGER)
    FROM phases p JOIN artifact_links l ON l.space = p.space AND l.task = p.task AND l.ended IS NULL
    WHERE p.space = new.space AND p.id = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS moment_result_accepted AFTER UPDATE OF decision ON results
WHEN new.decision IS 'accepted' AND old.decision IS NOT 'accepted' BEGIN
    INSERT INTO artifact_moments (space, link, name, phase, result, at)
    SELECT l.space, l.id, 'result_accepted', p.id, new.id, CAST(unixepoch('subsec') * 1000 AS INTEGER)
    FROM phases p JOIN artifact_links l ON l.space = p.space AND l.task = p.task AND l.ended IS NULL
    WHERE p.space = new.space AND p.id = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS moment_task_done AFTER UPDATE OF done ON plans
WHEN new.done IS NOT NULL AND old.done IS NULL BEGIN
    INSERT INTO artifact_moments (space, link, name, phase, result, at)
    SELECT space, id, 'task_done', NULL, NULL, CAST(unixepoch('subsec') * 1000 AS INTEGER) FROM artifact_links
    WHERE space = new.space AND task = new.task AND ended IS NULL;
END;

CREATE TRIGGER IF NOT EXISTS moment_task_dropped AFTER INSERT ON drops BEGIN
    INSERT INTO artifact_moments (space, link, name, phase, result, at)
    SELECT space, id, 'task_dropped', NULL, NULL, CAST(unixepoch('subsec') * 1000 AS INTEGER) FROM artifact_links
    WHERE space = new.space AND task = new.task AND ended IS NULL;
END;

-- A draft of a kind goes away with its reason. The other two reasons end above, with a word of their own.
CREATE TRIGGER IF NOT EXISTS drafts_linked_again AFTER INSERT ON artifact_links BEGIN
    UPDATE artifact_actions SET state = 'outdated', why = 'The reason for it is over.'
    WHERE state = 'asks' AND moment IS NOT NULL
        AND 0 = (SELECT counts FROM moments_now WHERE number = moment);
    DELETE FROM artifact_moments WHERE told = 0
        AND number IN (SELECT number FROM moments_now WHERE space = new.space AND counts = 0);
END;

CREATE TRIGGER IF NOT EXISTS drafts_of_result AFTER UPDATE OF decision, superseded ON results BEGIN
    UPDATE artifact_actions SET state = 'outdated', why = 'The reason for it is over.'
    WHERE state = 'asks' AND moment IS NOT NULL
        AND 0 = (SELECT counts FROM moments_now WHERE number = moment);
    DELETE FROM artifact_moments WHERE told = 0
        AND number IN (SELECT number FROM moments_now WHERE space = new.space AND counts = 0);
END;

CREATE TRIGGER IF NOT EXISTS drafts_of_task_not_done AFTER UPDATE OF done ON plans
WHEN new.done IS NULL AND old.done IS NOT NULL BEGIN
    UPDATE artifact_actions SET state = 'outdated', why = 'The reason for it is over.'
    WHERE state = 'asks' AND moment IS NOT NULL
        AND 0 = (SELECT counts FROM moments_now WHERE number = moment);
    DELETE FROM artifact_moments WHERE told = 0
        AND number IN (SELECT number FROM moments_now WHERE space = new.space AND counts = 0);
END;

CREATE TRIGGER IF NOT EXISTS drafts_taken_up AFTER UPDATE OF taken_up ON drops BEGIN
    UPDATE artifact_actions SET state = 'outdated', why = 'The reason for it is over.'
    WHERE state = 'asks' AND moment IS NOT NULL
        AND 0 = (SELECT counts FROM moments_now WHERE number = moment);
    DELETE FROM artifact_moments WHERE told = 0
        AND number IN (SELECT number FROM moments_now WHERE space = new.space AND counts = 0);
END;

CREATE TRIGGER IF NOT EXISTS moments_without_link AFTER UPDATE OF ended ON artifact_links
WHEN new.ended IS NOT NULL AND old.ended IS NULL BEGIN
    DELETE FROM artifact_moments WHERE told = 0
        AND number IN (SELECT number FROM moments_now WHERE space = new.space AND counts = 0);
END;

CREATE TRIGGER IF NOT EXISTS moments_of_dropped_task AFTER INSERT ON drops BEGIN
    DELETE FROM artifact_moments WHERE told = 0
        AND number IN (SELECT number FROM moments_now WHERE space = new.space AND counts = 0);
END;

CREATE TRIGGER IF NOT EXISTS moments_of_gone AFTER UPDATE OF gone ON artifacts
WHEN new.gone > old.gone BEGIN
    DELETE FROM artifact_moments WHERE told = 0
        AND number IN (SELECT number FROM moments_now WHERE space = new.space AND counts = 0);
END;

-- The owner approved that phases of a task start by themselves. The newest one of a task counts. It
-- is for one approval, the newest revision and one version of the plan, and a drop ends it too, so
-- only the other ends are stored. `at` is a time of the one clock.
--
-- One with `answers` came with the answer to that request, or sent that result back. It lets only the
-- phase go on that this is from. `without` is what the page said then about merges that the next worker
-- does not start with.
CREATE TABLE IF NOT EXISTS beforehand (
    exact_models INTEGER NOT NULL DEFAULT 0 CHECK (exact_models IN (0, 1)),
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    at INTEGER NOT NULL,
    by TEXT NOT NULL,
    account TEXT NOT NULL,
    publication INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    plan INTEGER NOT NULL,
    -- Who was signed in to the tool, as a hash. Empty if the tool does not say.
    signed_in TEXT,
    ended TEXT CHECK (ended IN ('taken_back', 'account', 'signed_in')),
    lost_phase TEXT,
    asked_model TEXT,
    asked_effort TEXT,
    answers TEXT,
    without TEXT,
    -- What the owner took back, if `ended` is 'taken_back' and it was not this yes itself.
    because TEXT CHECK (because IN ('budget', 'starts_from')),
    -- How often Orchard may send work back by itself after a no, for all its phases together. A yes
    -- from before this column has none.
    tries INTEGER NOT NULL DEFAULT 0 CHECK (tries >= 0),
    -- 1 if it came with the yes to a brief. Then `publication` is the number of that yes.
    designs INTEGER NOT NULL DEFAULT 0 CHECK (designs IN (0, 1)),
    -- 1 if the checks may accept its steps. A yes from before this column does not say so.
    checks_accept INTEGER NOT NULL DEFAULT 0 CHECK (checks_accept IN (0, 1)),
    -- 1 if the checks of its pull request count too, see `request_checks`. A yes from before this column
    -- does not say so.
    request_checks INTEGER NOT NULL DEFAULT 0 CHECK (request_checks IN (0, 1)),
    -- What stopped automatic starts after a step was accepted. Kept even if the check runs again.
    request_stop TEXT,
    -- Whoever deletes a project finds what belongs to its tasks by these keys.
    FOREIGN KEY (space, task) REFERENCES tasks (space, id),
    FOREIGN KEY (space, account) REFERENCES accounts (space, id)
) STRICT;

CREATE TRIGGER IF NOT EXISTS a_start_beforehand_has_its_yes BEFORE INSERT ON beforehand
WHEN NOT iif(new.designs = 1,
    EXISTS (SELECT 1 FROM brief_yes y WHERE y.space = new.space AND y.task = new.task
        AND y.number = new.publication),
    EXISTS (SELECT 1 FROM publications b WHERE b.space = new.space AND b.task = new.task
        AND b.number = new.publication))
BEGIN
    SELECT RAISE(ABORT, 'nothing starts by itself without the yes that it comes with');
END;

CREATE INDEX IF NOT EXISTS beforehand_by_task ON beforehand (space, task, number);

-- `follows` is the generation of the phase's newest worker then, or 0. Any later worker uses this up.
CREATE TABLE IF NOT EXISTS beforehand_phases (
    number INTEGER NOT NULL,
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    follows INTEGER NOT NULL DEFAULT 0,
    -- A repair counts once, on the reviewer whose list the owner sent back.
    review_rounds INTEGER NOT NULL DEFAULT 0 CHECK (review_rounds >= 0),
    -- Its right ended while the step was accepted. Reopening work cannot restore it.
    retired INTEGER NOT NULL DEFAULT 0 CHECK (retired IN (0, 1)),
    -- Set until the tool identifies the same payer again, or the owner gives another approval.
    unidentified INTEGER NOT NULL DEFAULT 0 CHECK (unidentified IN (0, 1, 2)),
    -- Zero pending, then the generation explicitly approved to keep its conversation’s model.
    keep_model INTEGER,
    -- A null account inherits the entire choice, as before steps could name their own agent.
    agent TEXT,
    person TEXT,
    model TEXT,
    effort TEXT,
    -- A late check ended the automatic starts of this change while others kept their yes.
    request_stop TEXT,
    -- It had its turn and rested, because the owner keeps starts for a person.
    rested INTEGER NOT NULL DEFAULT 0 CHECK (rested IN (0, 1)),
    PRIMARY KEY (number, phase),
    FOREIGN KEY (number) REFERENCES beforehand (number),
    FOREIGN KEY (space, phase) REFERENCES phases (space, id)
) STRICT;

-- One yes never reaches over the approval of the design, nor into another task.
CREATE TRIGGER IF NOT EXISTS a_start_beforehand_stays_on_its_side BEFORE INSERT ON beforehand_phases
WHEN NOT EXISTS (SELECT 1 FROM beforehand b
    JOIN phases p ON p.space = b.space AND p.task = b.task AND p.designs = b.designs
    WHERE b.number = new.number AND p.space = new.space AND p.id = new.phase)
BEGIN
    SELECT RAISE(ABORT, 'a yes to the brief starts no building, and one to the design no designing');
END;

-- What the owner chose for the time when an account reaches its limit, if that is more than to be
-- asked. See `limit.rs` in core. `onto` is where it goes on: the account itself, or the backup. The two
-- persons are who was signed in to each then, as in `beforehand`. `known_as` is the same as far as the
-- tool says it when somebody asks it for that, which is more than each run says. One that ended stays ended.
CREATE TABLE IF NOT EXISTS limit_choices (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    account TEXT NOT NULL,
    step TEXT NOT NULL CHECK (step IN ('reset', 'lighter', 'backup')),
    onto TEXT NOT NULL,
    model TEXT,
    effort TEXT,
    person TEXT,
    onto_person TEXT,
    known_as TEXT,
    onto_known_as TEXT,
    -- A time of the one clock.
    at INTEGER NOT NULL,
    by TEXT NOT NULL,
    sign_in_end TEXT,
    ended TEXT CHECK (ended IN ('taken_back', 'account', 'person', 'budget', 'asks_first', 'model')),
    FOREIGN KEY (space, account) REFERENCES accounts (space, id),
    FOREIGN KEY (space, onto) REFERENCES accounts (space, id),
    CHECK ((step = 'backup') = (onto <> account)),
    CHECK (step <> 'reset' OR (model IS NULL AND effort IS NULL)),
    CHECK (step <> 'lighter' OR model IS NOT NULL)
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS one_limit_choice ON limit_choices (space, account)
    WHERE ended IS NULL;

-- Whoever changes one of the two accounts can do it in many ways, and each ends the consent.
CREATE TRIGGER IF NOT EXISTS limit_choices_end AFTER UPDATE OF kind, by_use, budget, balanced ON accounts BEGIN
    UPDATE limit_choices SET ended = CASE
        WHEN old.kind <> new.kind OR old.by_use IS NOT new.by_use THEN 'account'
        WHEN new.budget = 'not_set' THEN 'budget'
        ELSE 'asks_first' END
    WHERE space = new.space AND ended IS NULL AND (account = new.id OR onto = new.id)
        AND (old.kind <> new.kind OR old.by_use IS NOT new.by_use
            OR (new.budget = 'not_set' AND old.budget <> 'not_set')
            OR (new.balanced = 0 AND old.balanced = 1));
END;

-- Only what can still matter to the plan when a project is deleted. A hit has its end
-- and reset, a recovery its start and no reset. Neither names a project or run.
CREATE TABLE IF NOT EXISTS plan_limits (
    signed_in TEXT,
    space TEXT NOT NULL,
    account TEXT NOT NULL,
    asked_model TEXT,
    models TEXT CHECK (models IS NULL OR json_valid(models)),
    at TEXT NOT NULL,
    until_at INTEGER,
    guessed INTEGER NOT NULL CHECK (guessed IN (0, 1)),
    lighter INTEGER NOT NULL CHECK (lighter IN (0, 1)),
    FOREIGN KEY (space, account) REFERENCES accounts (space, id)
) STRICT;

-- A run on a task that ended at the limit of its account while such a choice held. `next` is the
-- generation that went on because of it, and it is written in the step that makes that worker.
CREATE TABLE IF NOT EXISTS after_limits (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    choice INTEGER NOT NULL,
    -- The last time of the one clock before it ended.
    at INTEGER NOT NULL,
    -- The version of the task's plan then.
    plan INTEGER NOT NULL,
    -- Why nothing can follow although a choice held, see `limit.rs` in core.
    asks TEXT CHECK (asks IN ('no_time', 'two_resets', 'stepped', 'same_model', 'next_is_limited')),
    -- The owner wants to be asked after all, for this run only.
    asked_by TEXT,
    next INTEGER,
    -- The latest generation in an unbroken chain of interrupts, news and answers after next.
    continued INTEGER CHECK (continued IS NULL OR (next IS NOT NULL AND continued > next)),
    PRIMARY KEY (space, phase, generation),
    FOREIGN KEY (space, phase, generation) REFERENCES runs (space, phase, generation),
    FOREIGN KEY (choice) REFERENCES limit_choices (number),
    CHECK (next IS NULL OR (next = generation + 1 AND asked_by IS NULL AND asks IS NULL))
) STRICT;

CREATE TRIGGER IF NOT EXISTS limit_choices_insert AFTER INSERT ON limit_choices BEGIN
    INSERT INTO changes (space) VALUES (new.space);
END;

CREATE TRIGGER IF NOT EXISTS limit_choices_update AFTER UPDATE ON limit_choices BEGIN
    INSERT INTO changes (space) VALUES (new.space);
END;

CREATE TRIGGER IF NOT EXISTS after_limits_insert AFTER INSERT ON after_limits BEGIN
    INSERT INTO changes (space, project, task) SELECT space, project, task
        FROM phase_owners WHERE space = new.space AND phase = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS after_limits_update AFTER UPDATE ON after_limits BEGIN
    INSERT INTO changes (space, project, task) SELECT space, project, task
        FROM phase_owners WHERE space = new.space AND phase = new.phase;
END;

-- Each run that Orchard started after another one of the same phase, because the yes `number` still
-- covered that. The run before it is the one with the generation before. `n` counts the tries of that yes
-- over all changes of the task, though each change has as many as the yes says, or is NULL if it is none. `failed` has the checks that failed then, as [name, attempt, output],
-- because another run of a check takes its output away. Nothing changes a row later.
CREATE TABLE IF NOT EXISTS went_on (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL CHECK (generation > 1),
    number INTEGER NOT NULL,
    n INTEGER CHECK (n > 0),
    because TEXT NOT NULL CHECK (because IN ('checks', 'no_result')),
    failed TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(failed)),
    PRIMARY KEY (space, phase, generation),
    UNIQUE (number, n),
    FOREIGN KEY (space, phase, generation) REFERENCES runs (space, phase, generation),
    FOREIGN KEY (number) REFERENCES beforehand (number),
    CHECK ((because = 'checks') = (json_array_length(failed) > 0))
) STRICT;

CREATE TRIGGER IF NOT EXISTS beforehand_insert AFTER INSERT ON beforehand BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

CREATE TRIGGER IF NOT EXISTS beforehand_update AFTER UPDATE ON beforehand BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

-- The owner paused a project. It is paused as long as its newest one has no end. `at` is a time of the
-- one clock.
CREATE TABLE IF NOT EXISTS pauses (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    project TEXT NOT NULL,
    at INTEGER NOT NULL,
    by TEXT NOT NULL,
    ended_at INTEGER,
    ended_by TEXT,
    FOREIGN KEY (space, project) REFERENCES projects (space, id),
    CHECK ((ended_at IS NULL) = (ended_by IS NULL))
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS paused_once ON pauses (space, project) WHERE ended_at IS NULL;

-- The owner archived the project, with the tap that began this pause. It is archived as long
-- as the pause lasts and they did not bring it back, so whatever is out of sight is paused as well.
CREATE TABLE IF NOT EXISTS archives (
    pause INTEGER PRIMARY KEY,
    back_at INTEGER,
    back_by TEXT,
    FOREIGN KEY (pause) REFERENCES pauses (number),
    CHECK ((back_at IS NULL) = (back_by IS NULL))
) STRICT;

CREATE VIEW IF NOT EXISTS archived_projects AS
SELECT p.space, p.project, p.number AS pause, p.at, p.by FROM archives r
JOIN pauses p ON p.number = r.pause WHERE r.back_at IS NULL AND p.ended_at IS NULL;

CREATE TRIGGER IF NOT EXISTS archives_insert AFTER INSERT ON archives BEGIN
    INSERT INTO changes (space, project) SELECT space, project FROM pauses WHERE number = new.pause;
END;

CREATE TRIGGER IF NOT EXISTS archives_update AFTER UPDATE ON archives BEGIN
    INSERT INTO changes (space, project) SELECT space, project FROM pauses WHERE number = new.pause;
END;

-- A project that the owner deleted, until the Host has removed its folders too. `runs` names each of its
-- runs, because their folders are called after them and nothing else knows them any more.
CREATE TABLE IF NOT EXISTS deletions (
    space TEXT NOT NULL,
    project TEXT NOT NULL,
    runs TEXT NOT NULL CHECK (json_valid(runs)),
    -- The conversations of which something may be kept: phase, run, account and the tool's ID.
    conversations TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(conversations)),
    PRIMARY KEY (space, project)
) STRICT;

-- What the owner said about one task during a pause: it goes on, or it is held again. The newest word
-- of that pause counts.
CREATE TABLE IF NOT EXISTS pause_words (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    pause INTEGER NOT NULL,
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    goes_on INTEGER NOT NULL CHECK (goes_on IN (0, 1)),
    FOREIGN KEY (pause) REFERENCES pauses (number),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id)
) STRICT;

CREATE INDEX IF NOT EXISTS pause_words_by_task ON pause_words (space, task, pause, number);

-- The tasks for which a pause counts now.
CREATE VIEW IF NOT EXISTS held_tasks AS
SELECT t.space, t.project, t.id AS task FROM tasks t
JOIN pauses p ON p.space = t.space AND p.project = t.project AND p.ended_at IS NULL
WHERE coalesce((SELECT w.goes_on FROM pause_words w WHERE w.space = t.space AND w.task = t.id
    AND w.pause = p.number ORDER BY w.number DESC LIMIT 1), 0) = 0;

-- A number for each task that goes up whenever the owner lets it go on or holds it, and whenever what
-- they approved to start by itself is saved or ends. Letting a task go on also lets go of that.
CREATE VIEW IF NOT EXISTS task_paces AS
SELECT t.space, t.id AS task,
    (SELECT count(*) FROM pause_words w WHERE w.space = t.space AND w.task = t.id)
    + (SELECT count(*) + count(b.ended) FROM beforehand b
        WHERE b.space = t.space AND b.task = t.id) AS pace
FROM tasks t;

CREATE TRIGGER IF NOT EXISTS pauses_insert AFTER INSERT ON pauses BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
END;

CREATE TRIGGER IF NOT EXISTS pauses_update AFTER UPDATE ON pauses BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
END;

CREATE TRIGGER IF NOT EXISTS pause_words_insert AFTER INSERT ON pause_words BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
    INSERT INTO changes (space, project) SELECT space, project FROM pauses WHERE number = new.pause;
END;

-- A list of new tasks that a Lead proposed, see `contracts/proposal`. Nothing changes it later.
-- `message` is the owner's message that it is for, so that two wishes have two lists. Of those for the
-- same message the newest one is open until the owner decides, and so for those without a message.
-- `list` is what the Lead sent. `workflows` has each workflow that it names, and `checks` the
-- project's checks, both as they were then.
CREATE TABLE IF NOT EXISTS proposals (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    project TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    call TEXT NOT NULL CHECK (call <> ''),
    account TEXT NOT NULL,
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    list TEXT NOT NULL CHECK (json_valid(list)),
    workflows TEXT NOT NULL CHECK (json_valid(workflows)),
    checks TEXT NOT NULL CHECK (json_valid(checks)),
    message INTEGER REFERENCES lead_messages (seq),
    UNIQUE (space, number),
    UNIQUE (space, phase, generation, call),
    FOREIGN KEY (space, project) REFERENCES projects (space, id),
    FOREIGN KEY (space, account) REFERENCES accounts (space, id),
    FOREIGN KEY (space, phase, generation) REFERENCES runs (space, phase, generation)
) STRICT;

CREATE INDEX IF NOT EXISTS proposals_by_project ON proposals (space, project, number);

-- What became of one. `decided_by` is the role and `who` the person, `permission` is what allowed it.
-- Only the owner decides, with a tap of their own. This is a table of its own so that another role
-- can be added without touching the lists. `starts` has the account of each line that starts by
-- itself, as the owner chose it.
CREATE TABLE IF NOT EXISTS proposal_decisions (
    space TEXT NOT NULL,
    number INTEGER NOT NULL,
    accepted INTEGER NOT NULL CHECK (accepted IN (0, 1)),
    decided_by TEXT NOT NULL CHECK (decided_by = 'owner'),
    permission TEXT NOT NULL CHECK (permission = 'own_tap'),
    who TEXT NOT NULL,
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    starts TEXT NOT NULL CHECK (json_valid(starts)),
    PRIMARY KEY (space, number),
    FOREIGN KEY (space, number) REFERENCES proposals (space, number)
) STRICT;

-- The task that each line became. `publication` is the approval that came with the list.
CREATE TABLE IF NOT EXISTS proposal_tasks (
    space TEXT NOT NULL,
    number INTEGER NOT NULL,
    line TEXT NOT NULL,
    task TEXT NOT NULL,
    publication INTEGER,
    PRIMARY KEY (space, number, line),
    UNIQUE (space, task),
    FOREIGN KEY (space, number) REFERENCES proposal_decisions (space, number),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id),
    FOREIGN KEY (space, task, publication) REFERENCES publications (space, task, number)
) STRICT;

CREATE TRIGGER IF NOT EXISTS proposals_insert AFTER INSERT ON proposals BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
END;

CREATE TRIGGER IF NOT EXISTS proposal_decisions_insert AFTER INSERT ON proposal_decisions BEGIN
    INSERT INTO changes (space, project) SELECT space, project FROM proposals
        WHERE number = new.number;
END;

-- The owner keeps an action for a person, see decision 021. Without a project it is for the space, and
-- with an initiative only for that. `at` and `ended_at` are times of the one clock. Saying it anew is
-- another number, so an old page never ends a newer one.
CREATE TABLE IF NOT EXISTS needs_person (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    project TEXT,
    initiative TEXT,
    action TEXT NOT NULL,
    at INTEGER NOT NULL,
    by TEXT NOT NULL,
    ended_at INTEGER,
    ended_by TEXT,
    -- The one change that must not be merged. It is no setting of a place then.
    artifact TEXT CHECK (artifact IS NULL OR (project IS NULL AND action = 'merge')),
    FOREIGN KEY (space, project) REFERENCES projects (space, id),
    FOREIGN KEY (space, initiative, project) REFERENCES initiatives (space, id, project),
    CHECK (initiative IS NULL OR project IS NOT NULL),
    CHECK ((ended_at IS NULL) = (ended_by IS NULL))
) STRICT;

-- Until when a task was in an initiative that kept its push or its pull request for a person. What
-- waited then stays with the owner.
CREATE TABLE IF NOT EXISTS opening_needed_person (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    until INTEGER NOT NULL,
    PRIMARY KEY (space, task),
    FOREIGN KEY (space, task) REFERENCES tasks (space, id)
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS needs_person_once ON needs_person
    (space, coalesce(project, ''), coalesce(initiative, ''), coalesce(artifact, ''), action)
    WHERE ended_at IS NULL;

CREATE TRIGGER IF NOT EXISTS needs_person_insert AFTER INSERT ON needs_person BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, coalesce(new.artifact, new.project, ''));
END;

CREATE TRIGGER IF NOT EXISTS needs_person_update AFTER UPDATE ON needs_person BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, coalesce(new.artifact, new.project, ''));
END;

-- A project shows its initiatives.
CREATE TRIGGER IF NOT EXISTS initiatives_insert AFTER INSERT ON initiatives BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
END;

CREATE TRIGGER IF NOT EXISTS initiatives_update AFTER UPDATE ON initiatives BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
END;

-- It is complete once the last worker of its tasks is confirmed stopped.
CREATE TRIGGER IF NOT EXISTS workers_stopped AFTER UPDATE OF stopped ON workers
WHEN old.stopped <> new.stopped BEGIN
    INSERT INTO changes (space, project) SELECT p.space, p.project FROM phases p
        JOIN members m ON m.space = p.space AND m.task = p.task
        WHERE p.space = new.space AND p.id = new.phase;
END;

-- Permission for one published change. A receipt stays attached even if the owner withdraws
-- permission. Only that receipt can say what became of a request that already left.
CREATE TABLE IF NOT EXISTS merge_yes (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    sending TEXT NOT NULL,
    artifact TEXT NOT NULL,
    result TEXT NOT NULL,
    design INTEGER NOT NULL,
    head TEXT NOT NULL,
    base TEXT NOT NULL,
    difference TEXT NOT NULL,
    evidence TEXT NOT NULL,
    terms TEXT NOT NULL,
    comparison TEXT NOT NULL CHECK (json_type(comparison) = 'object'),
    who TEXT NOT NULL,
    at INTEGER NOT NULL,
    ready_action TEXT,
    merge_action TEXT,
    ended TEXT,
    FOREIGN KEY (space, task, design) REFERENCES publications (space, task, number),
    FOREIGN KEY (space, sending) REFERENCES sendings (space, id),
    FOREIGN KEY (space, artifact) REFERENCES artifacts (space, id),
    FOREIGN KEY (space, result) REFERENCES results (space, id),
    FOREIGN KEY (space, ready_action) REFERENCES artifact_actions (space, id),
    FOREIGN KEY (space, merge_action) REFERENCES artifact_actions (space, id)
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS one_merge_yes ON merge_yes (space, artifact) WHERE ended IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS one_merge_sending ON merge_yes (space, sending) WHERE ended IS NULL;

CREATE TRIGGER IF NOT EXISTS merge_yes_insert AFTER INSERT ON merge_yes BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

CREATE TRIGGER IF NOT EXISTS merge_yes_update AFTER UPDATE ON merge_yes BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

-- An unanswered request can still merge. Only a known failure frees the
-- owner to approve another attempt, and only for the matching queue entry.
CREATE TRIGGER IF NOT EXISTS merge_yes_left_queue AFTER UPDATE OF state ON action_requests
WHEN new.state = 'failed' AND old.state IN ('asked', 'running', 'no_answer') BEGIN
    UPDATE merge_yes SET ended = 'left_queue'
        WHERE space = new.space AND artifact = new.artifact AND merge_action = new.action
            AND ended IS NULL;
END;

-- Taking a decision back and then making the same decision again must never bring a yes back.
CREATE TRIGGER IF NOT EXISTS merge_yes_reopened AFTER UPDATE OF decision, superseded ON results
WHEN new.superseded > old.superseded OR new.decision = 'sent_back' BEGIN
    UPDATE merge_yes SET ended = 'result' WHERE space = new.space AND ended IS NULL
        AND (result = new.id OR new.id IN (SELECT value FROM json_each(comparison, '$.results')));
END;

CREATE TRIGGER IF NOT EXISTS merge_yes_new_design AFTER INSERT ON publications BEGIN
    UPDATE merge_yes SET ended = 'design' WHERE space = new.space AND task = new.task AND ended IS NULL;
END;

CREATE TRIGGER IF NOT EXISTS merge_yes_dropped AFTER INSERT ON drops BEGIN
    UPDATE merge_yes SET ended = 'dropped' WHERE space = new.space AND task = new.task AND ended IS NULL;
END;

CREATE TRIGGER IF NOT EXISTS merge_yes_new_sending AFTER UPDATE OF later, artifact, stood, as_sent ON sendings
WHEN new.later IS NOT NULL OR new.stood IS NOT 'open' OR NOT new.as_sent OR new.artifact IS NOT old.artifact BEGIN
    UPDATE merge_yes SET ended = CASE new.stood WHEN 'merged' THEN 'merged' WHEN 'closed' THEN 'closed'
            ELSE 'change' END
        WHERE space = new.space AND sending = new.id AND ended IS NULL;
END;

CREATE TRIGGER IF NOT EXISTS merge_yes_new_head AFTER UPDATE OF version, drafted_again, fields, data ON artifacts
WHEN new.version <> old.version OR new.drafted_again <> old.drafted_again
    OR new.fields->>'state' IN ('merged', 'closed')
    OR new.fields->>'base' IS NOT old.fields->>'base'
    OR new.data->>'account' IS NOT old.data->>'account' BEGIN
    UPDATE merge_yes SET ended = CASE
            WHEN new.version <> old.version THEN 'head'
            WHEN new.drafted_again <> old.drafted_again THEN 'draft'
            WHEN new.fields->>'state' IN ('merged','closed') THEN new.fields->>'state'
            ELSE 'terms' END
        WHERE space = new.space AND artifact = new.id AND ended IS NULL;
END;

CREATE TRIGGER IF NOT EXISTS sendings_insert AFTER INSERT ON sendings BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

CREATE TRIGGER IF NOT EXISTS sendings_update AFTER UPDATE ON sendings BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

-- Whatever Orchard sent as a draft, and each commit that went onto one. `link` is where that is, as far
-- as anybody knows.
CREATE VIEW IF NOT EXISTS drafts_sent AS
SELECT s.space, s.id, s.task, s.artifact, s.commit_id,
    lower('https://' || s.host || '/' || s.repository || '/pull/' || coalesce(s.number, s.onto)) AS link
FROM sendings s
WHERE s.draft = 1 OR s.is_draft = 1 OR s.by_design IS NOT NULL
    OR s.onto IS NOT NULL AND EXISTS (SELECT 1 FROM sendings d WHERE d.space = s.space AND d.task = s.task
        AND (d.host, d.repository, d.number) = (s.host, s.repository, s.onto)
        AND (d.draft = 1 OR d.is_draft = 1 OR d.by_design IS NOT NULL));

-- Whether one that only has the same commit is it too depends on its kind, so each reading looks at that.
CREATE VIEW IF NOT EXISTS artifacts_sent_as_drafts AS
SELECT a.space, a.id, d.task FROM artifacts a JOIN drafts_sent d ON d.space = a.space
    AND (d.artifact = a.id OR d.link = lower(a.link));

CREATE TRIGGER IF NOT EXISTS drafts_marked_insert AFTER INSERT ON artifacts WHEN new.was_draft = 0 BEGIN
    UPDATE artifacts SET was_draft = 1 WHERE space = new.space AND id = new.id
        AND (EXISTS (SELECT 1 FROM artifacts_sent_as_drafts d WHERE d.space = new.space AND d.id = new.id)
            OR EXISTS (SELECT 1 FROM artifacts o WHERE o.space = new.space AND o.was_draft = 1
                AND lower(o.link) = lower(new.link)));
END;

CREATE TRIGGER IF NOT EXISTS drafts_marked_update AFTER UPDATE OF link ON artifacts
WHEN new.was_draft = 0 AND new.link IS NOT old.link BEGIN
    UPDATE artifacts SET was_draft = 1 WHERE space = new.space AND id = new.id
        AND (EXISTS (SELECT 1 FROM artifacts_sent_as_drafts d WHERE d.space = new.space AND d.id = new.id)
            OR EXISTS (SELECT 1 FROM artifacts o WHERE o.space = new.space AND o.was_draft = 1
                AND lower(o.link) = lower(new.link)));
END;

-- Two kinds can know the same thing.
CREATE TRIGGER IF NOT EXISTS drafts_marked_same AFTER UPDATE OF was_draft, link ON artifacts
WHEN new.was_draft = 1 AND new.link IS NOT NULL BEGIN
    UPDATE artifacts SET was_draft = 1
    WHERE space = new.space AND was_draft = 0 AND lower(link) = lower(new.link);
END;

-- A new row is no draft anywhere yet, or a commit onto one that is marked already.
CREATE TRIGGER IF NOT EXISTS drafts_marked_known AFTER UPDATE OF artifact, number, is_draft ON sendings
BEGIN
    UPDATE artifacts SET was_draft = 1 WHERE space = new.space AND was_draft = 0 AND id IN
        (SELECT id FROM artifacts_sent_as_drafts WHERE space = new.space AND task = new.task);
END;

CREATE VIEW IF NOT EXISTS linked_or_sent AS
SELECT space, task, artifact FROM artifact_links
UNION SELECT space, task, id FROM artifacts_sent_as_drafts
UNION SELECT a.space, s.task, a.id FROM artifacts a JOIN sendings s ON s.space = a.space
    AND s.commit_id = a.version AND a.version <> '';

-- What a task has outside. An artifact that is no longer linked counts too, because another task can have it,
-- and so does the same pull request under another kind. For taking a yes away, the same commit is
-- enough even when the addresses never matched. It never gives the other entry a right.
CREATE VIEW IF NOT EXISTS artifacts_of_tasks AS
SELECT space, task, artifact FROM linked_or_sent
UNION SELECT t.space, t.task, m.other FROM linked_or_sent t
    JOIN same_changes m ON m.space = t.space AND m.artifact = t.artifact
UNION SELECT t.space, t.task, b.id FROM linked_or_sent t
    JOIN artifacts a ON a.space = t.space AND a.id = t.artifact AND a.version <> ''
    JOIN artifacts b ON b.space = a.space AND b.version = a.version;

-- Of which changes an artifact is the pull request, also under another kind. What Orchard sent and nobody linked
-- yet is known by its address, and everything else by `same_changes`. Never one after the other: the address can
-- lead to an entry that was the same as another pull request.
CREATE VIEW IF NOT EXISTS changes_of_artifacts AS
SELECT s.space, s.task, s.line, b.id AS artifact, s.id AS sending FROM sendings s
JOIN artifacts b ON b.space = s.space AND (b.id = s.artifact
    OR b.id IN (SELECT m.other FROM same_changes m WHERE m.space = s.space AND m.artifact = s.artifact)
    OR s.artifact IS NULL AND lower(b.link) = lower('https://' || s.host || '/' || s.repository || '/pull/'
        || coalesce(s.number, s.onto)));

-- The owner opened the work again, so their yes was to something else than what comes now. The pull
-- request of another change of this task is still what they saw. Another task that has it says nothing
-- about that.
CREATE TRIGGER IF NOT EXISTS draft_yes_sent_back AFTER UPDATE OF decision, superseded ON results
WHEN new.superseded > old.superseded OR new.decision = 'sent_back' BEGIN
    UPDATE draft_yeses SET ended = 'opened_again' WHERE space = new.space AND ended IS NULL AND artifact IN
        (SELECT t.artifact FROM artifacts_of_tasks t JOIN phases p ON p.space = t.space AND p.task = t.task
            WHERE p.space = new.space AND p.id = new.phase
            AND (EXISTS (SELECT 1 FROM changes_of_artifacts c WHERE c.space = t.space
                    AND c.artifact = t.artifact AND c.line = p.line)
                OR EXISTS (SELECT 1 FROM linked_changes c WHERE c.space = t.space
                    AND c.artifact = t.artifact AND c.line = p.line)
                OR NOT EXISTS (SELECT 1 FROM changes_of_artifacts c WHERE c.space = t.space
                        AND c.artifact = t.artifact AND c.task = p.task AND c.line <> p.line)
                    AND NOT EXISTS (SELECT 1 FROM linked_changes c WHERE c.space = t.space
                        AND c.artifact = t.artifact AND c.task = p.task AND c.line <> p.line)));
END;

CREATE TRIGGER IF NOT EXISTS draft_yes_new_design AFTER INSERT ON publications BEGIN
    UPDATE draft_yeses SET ended = 'opened_again' WHERE space = new.space AND ended IS NULL AND artifact IN
        (SELECT artifact FROM artifacts_of_tasks WHERE space = new.space AND task = new.task);
END;

CREATE TRIGGER IF NOT EXISTS draft_yes_brought_back AFTER UPDATE OF taken_back ON left_out
WHEN new.taken_back IS NOT NULL AND old.taken_back IS NULL BEGIN
    UPDATE draft_yeses SET ended = 'opened_again' WHERE space = new.space AND ended IS NULL AND artifact IN
        (SELECT t.artifact FROM artifacts_of_tasks t
            JOIN results r ON r.space = t.space AND r.id = new.result
            JOIN phases p ON p.space = r.space AND p.id = r.phase
            WHERE t.space = new.space AND t.task = new.task
            AND (EXISTS (SELECT 1 FROM changes_of_artifacts c WHERE c.space = t.space
                    AND c.artifact = t.artifact AND c.line = p.line)
                OR EXISTS (SELECT 1 FROM linked_changes c WHERE c.space = t.space
                    AND c.artifact = t.artifact AND c.line = p.line)
                OR NOT EXISTS (SELECT 1 FROM changes_of_artifacts c WHERE c.space = t.space
                        AND c.artifact = t.artifact AND c.task = p.task AND c.line <> p.line)
                    AND NOT EXISTS (SELECT 1 FROM linked_changes c WHERE c.space = t.space
                        AND c.artifact = t.artifact AND c.task = p.task AND c.line <> p.line)));
END;

CREATE TRIGGER IF NOT EXISTS draft_yes_dropped AFTER INSERT ON drops BEGIN
    UPDATE draft_yeses SET ended = 'opened_again' WHERE space = new.space AND ended IS NULL AND artifact IN
        (SELECT artifact FROM artifacts_of_tasks WHERE space = new.space AND task = new.task);
END;

-- What the owner accepted is there already as a draft, so it counts as sent.
CREATE TRIGGER IF NOT EXISTS drafts_accepted AFTER UPDATE OF decision ON results
WHEN new.decision = 'accepted' BEGIN
    UPDATE sendings SET result = (SELECT t.result FROM task_results t WHERE t.space = sendings.space
        AND t.task = sendings.task AND t.line = sendings.line)
    WHERE space = new.space AND by_design IS NOT NULL AND state <> 'set_aside' AND later IS NULL
        AND line = (SELECT p.line FROM phases p WHERE p.space = new.space AND p.id = new.phase)
        AND files = (SELECT t.files FROM task_results t WHERE t.space = sendings.space
            AND t.task = sendings.task AND t.line = sendings.line);
END;

CREATE TRIGGER IF NOT EXISTS drafts_left_out AFTER INSERT ON left_out BEGIN
    UPDATE sendings SET result = new.result
    WHERE space = new.space AND by_design IS NOT NULL AND state <> 'set_aside' AND later IS NULL
        AND task = new.task
        AND files = (SELECT t.files FROM task_results t
            WHERE t.space = new.space AND t.task = new.task AND t.line = sendings.line
                AND t.result = new.result);
END;

CREATE TRIGGER IF NOT EXISTS drafts_insert AFTER INSERT ON sendings BEGIN
    INSERT INTO sending_results (space, sending, commit_id, result, first)
        VALUES (new.space, new.id, new.commit_id, new.result, 1);
    UPDATE sendings SET result = coalesce((SELECT t.result FROM task_results t
        WHERE t.space = new.space AND t.task = new.task AND t.line = new.line
            AND t.files = new.files), result)
    WHERE new.by_design IS NOT NULL AND space = new.space AND id = new.id;
END;

CREATE TRIGGER IF NOT EXISTS draft_rights_insert AFTER INSERT ON draft_rights BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

CREATE TRIGGER IF NOT EXISTS draft_rights_update AFTER UPDATE ON draft_rights BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

CREATE TRIGGER IF NOT EXISTS create_wishes_insert AFTER INSERT ON create_wishes BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

CREATE TRIGGER IF NOT EXISTS create_wishes_update AFTER UPDATE ON create_wishes BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

CREATE TRIGGER IF NOT EXISTS left_out_insert AFTER INSERT ON left_out BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

CREATE TRIGGER IF NOT EXISTS left_out_update AFTER UPDATE ON left_out BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

CREATE TRIGGER IF NOT EXISTS drops_insert AFTER INSERT ON drops BEGIN
    INSERT INTO changes (space, project) SELECT space, project FROM tasks
        WHERE space = new.space AND id = new.task;
END;

CREATE TRIGGER IF NOT EXISTS drops_update AFTER UPDATE ON drops BEGIN
    INSERT INTO changes (space, project) SELECT space, project FROM tasks
        WHERE space = new.space AND id = new.task;
END;

CREATE TRIGGER IF NOT EXISTS resting_rules_insert AFTER INSERT ON resting_rules BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

CREATE TRIGGER IF NOT EXISTS resting_rules_update AFTER UPDATE ON resting_rules BEGIN
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

CREATE TRIGGER IF NOT EXISTS resting_rules_delete AFTER DELETE ON resting_rules BEGIN
    INSERT INTO changes (space, task) VALUES (old.space, old.task);
END;

CREATE TRIGGER IF NOT EXISTS members_insert AFTER INSERT ON members BEGIN
    INSERT INTO changes (space, project) VALUES (new.space, new.project);
    INSERT INTO changes (space, task) VALUES (new.space, new.task);
END;

CREATE TRIGGER IF NOT EXISTS members_delete AFTER DELETE ON members BEGIN
    INSERT INTO changes (space, project) VALUES (old.space, old.project);
    INSERT INTO changes (space, task) VALUES (old.space, old.task);
END;

-- The owner ended a run at work so that the same agent goes on with their words first. The row is the
-- right to start that one run, and it is used up once: `started` is the run that began with it. It ends
-- unused as soon as anything else happens there, and then the words wait like all others. Whose account,
-- choices and sign-in it is for stands with the run. `message` is the delivery of a note, or the number
-- of a message to a Lead or in a thread.
CREATE TABLE IF NOT EXISTS interrupts (
    space TEXT NOT NULL,
    phase TEXT NOT NULL,
    generation INTEGER NOT NULL,
    message INTEGER NOT NULL,
    by TEXT NOT NULL,
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    started INTEGER CHECK (started > generation),
    ended TEXT CHECK (ended IN ('stopped', 'paused', 'dropped', 'new_design', 'lead_changed',
        'refreshed', 'changed', 'overtaken', 'taken_back', 'limit', 'signed_in', 'not_confirmed', 'too_late',
        'edits', 'not_same', 'refused', 'gone_back')),
    -- Orchard's own sentence for the owner, where `ended` alone does not say it.
    says TEXT NOT NULL DEFAULT '',
    -- The same moment on the one clock. Empty for one from before that was written down.
    turn INTEGER,
    PRIMARY KEY (space, phase, generation),
    FOREIGN KEY (space, phase, generation) REFERENCES runs (space, phase, generation),
    CHECK (started IS NULL OR ended IS NULL)
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS one_interrupt ON interrupts (space, phase)
    WHERE started IS NULL AND ended IS NULL;

CREATE TRIGGER IF NOT EXISTS interrupts_insert AFTER INSERT ON interrupts BEGIN
    INSERT INTO changes (space, project, task) SELECT space, project, task
        FROM phase_owners WHERE space = new.space AND phase = new.phase;
END;

CREATE TRIGGER IF NOT EXISTS interrupts_update AFTER UPDATE ON interrupts BEGIN
    INSERT INTO changes (space, project, task) SELECT space, project, task
        FROM phase_owners WHERE space = new.space AND phase = new.phase;
END;

-- Whoever begins there otherwise has the words by then. The start that uses the right says so before.
CREATE TRIGGER IF NOT EXISTS interrupts_overtaken AFTER INSERT ON workers BEGIN
    UPDATE interrupts SET ended = 'overtaken' WHERE space = new.space AND phase = new.phase
        AND started IS NULL AND ended IS NULL;
END;

CREATE TRIGGER IF NOT EXISTS interrupts_paused AFTER INSERT ON pauses BEGIN
    UPDATE interrupts SET ended = 'paused' WHERE space = new.space AND started IS NULL
        AND ended IS NULL AND phase IN (SELECT id FROM phases WHERE space = new.space
            AND project = new.project);
END;

CREATE TRIGGER IF NOT EXISTS interrupts_held AFTER INSERT ON pause_words WHEN new.goes_on = 0 BEGIN
    UPDATE interrupts SET ended = 'paused' WHERE space = new.space AND started IS NULL
        AND ended IS NULL AND phase IN (SELECT id FROM phases WHERE space = new.space
            AND task = new.task);
END;

CREATE TRIGGER IF NOT EXISTS interrupts_dropped AFTER INSERT ON drops BEGIN
    UPDATE interrupts SET ended = 'dropped' WHERE space = new.space AND started IS NULL
        AND ended IS NULL AND phase IN (SELECT id FROM phases WHERE space = new.space
            AND task = new.task);
END;

CREATE TRIGGER IF NOT EXISTS interrupts_designed AFTER INSERT ON publications BEGIN
    UPDATE interrupts SET ended = 'new_design' WHERE space = new.space AND started IS NULL
        AND ended IS NULL AND phase IN (SELECT id FROM phases WHERE space = new.space
            AND task = new.task);
END;

CREATE TRIGGER IF NOT EXISTS interrupts_left_out AFTER INSERT ON left_out BEGIN
    UPDATE interrupts SET ended = 'changed' WHERE space = new.space AND started IS NULL
        AND ended IS NULL AND phase IN (SELECT id FROM phases WHERE space = new.space
            AND task = new.task);
END;

CREATE TRIGGER IF NOT EXISTS interrupts_undone AFTER UPDATE OF redo_after ON phases BEGIN
    UPDATE interrupts SET ended = 'changed' WHERE space = new.space AND phase = new.id
        AND started IS NULL AND ended IS NULL;
END;

CREATE TRIGGER IF NOT EXISTS interrupts_lead_changed
AFTER UPDATE OF lead_account, lead_model, lead_effort ON projects
WHEN old.lead_account IS NOT new.lead_account OR old.lead_model IS NOT new.lead_model
    OR old.lead_effort IS NOT new.lead_effort BEGIN
    UPDATE interrupts SET ended = 'lead_changed' WHERE space = new.space AND started IS NULL
        AND ended IS NULL AND phase IN (SELECT id FROM phases WHERE space = new.space
            AND project = new.id AND task IS NULL);
END;

CREATE TRIGGER IF NOT EXISTS interrupts_refreshed AFTER INSERT ON lead_marks
WHEN new.what = 'refreshed' BEGIN
    UPDATE interrupts SET ended = 'refreshed' WHERE space = new.space AND started IS NULL
        AND ended IS NULL AND phase IN (SELECT id FROM phases WHERE space = new.space
            AND project = new.project AND task IS NULL);
END;

-- A task from before there were plans waits for nothing, and what it reached by then is no news. One
-- statement, so an interrupted upgrade leaves each task with a plan or without one, and the next
-- start adds those that are missing.
INSERT INTO plans (space, task, announced)
SELECT t.space, t.id, CASE
    WHEN NOT EXISTS (SELECT 1 FROM publications b WHERE b.space = t.space AND b.task = t.id)
        THEN NULL
    WHEN EXISTS (SELECT 1 FROM phases p WHERE p.space = t.space AND p.task = t.id
        AND NOT EXISTS (SELECT 1 FROM results r WHERE r.space = p.space AND r.phase = p.id
            AND r.decision = 'accepted' AND r.superseded = 0)) THEN 'design_approved'
    ELSE 'accepted' END
FROM tasks t WHERE NOT EXISTS (SELECT 1 FROM plans p WHERE p.space = t.space AND p.task = t.id);

-- A link is never reused. Its number fences a tap and a prepared action across a revoke and regrant.
CREATE TABLE IF NOT EXISTS link_access (
    active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1)),
    space TEXT NOT NULL,
    link TEXT NOT NULL,
    action TEXT NOT NULL CHECK (action IN ('comment','change')),
    scope TEXT NOT NULL,
    owner TEXT NOT NULL,
    at INTEGER NOT NULL,
    PRIMARY KEY (space,link,action),
    FOREIGN KEY (space,link) REFERENCES artifact_links(space,id)
) STRICT;

-- What was published before Orchard kept the create response. This is a question, never a right.
CREATE TABLE IF NOT EXISTS earlier_publications (
    declined INTEGER NOT NULL DEFAULT 0 CHECK (declined IN (0,1)),
    space TEXT NOT NULL,
    link TEXT NOT NULL,
    through INTEGER NOT NULL,
    kind_number INTEGER NOT NULL,
    PRIMARY KEY (space,link),
    FOREIGN KEY (space,link) REFERENCES artifact_links(space,id)
) STRICT;

CREATE TRIGGER IF NOT EXISTS end_link_access AFTER UPDATE OF ended ON artifact_links
WHEN new.ended IS NOT NULL BEGIN
    DELETE FROM link_access WHERE space=new.space AND link=new.id;
    DELETE FROM earlier_publications WHERE space=new.space AND link=new.id;
END;

-- A previous selection can be offered again, but only a fresh tap can grant it.

CREATE TRIGGER IF NOT EXISTS access_skipped AFTER INSERT ON left_out
WHEN EXISTS (SELECT 1 FROM accepted_tasks WHERE space=new.space AND task=new.task) BEGIN
    UPDATE artifact_links SET number=number+1 WHERE space=new.space AND ended IS NULL AND task=new.task
        AND id IN (SELECT link FROM link_access WHERE space=new.space AND active);
    UPDATE link_access SET active=0 WHERE space=new.space AND link IN
        (SELECT id FROM artifact_links WHERE space=new.space AND task=new.task);
    DELETE FROM earlier_publications WHERE space=new.space AND link IN
        (SELECT id FROM artifact_links WHERE space=new.space AND task=new.task);
END;

CREATE TRIGGER IF NOT EXISTS access_approved AFTER INSERT ON publications BEGIN
    UPDATE artifact_links SET number=number+1 WHERE space=new.space AND ended IS NULL AND task=new.task
        AND id IN (SELECT link FROM link_access WHERE space=new.space AND active);
    UPDATE link_access SET active=0 WHERE space=new.space AND link IN
        (SELECT id FROM artifact_links WHERE space=new.space AND task=new.task);
    DELETE FROM earlier_publications WHERE space=new.space AND link IN
        (SELECT id FROM artifact_links WHERE space=new.space AND task=new.task);
END;

CREATE TRIGGER IF NOT EXISTS access_archived AFTER INSERT ON archives BEGIN
    UPDATE artifact_links SET number=number+1 WHERE ended IS NULL
        AND (space,id) IN (SELECT space,link FROM link_access)
        AND (space,task) IN (SELECT t.space,t.id FROM tasks t JOIN pauses p
            ON p.space=t.space AND p.project=t.project WHERE p.number=new.pause);
    DELETE FROM link_access WHERE (space,link) IN
        (SELECT l.space,l.id FROM artifact_links l JOIN tasks t ON t.space=l.space AND t.id=l.task
        JOIN pauses p ON p.space=t.space AND p.project=t.project WHERE p.number=new.pause);
    DELETE FROM earlier_publications WHERE (space,link) IN
        (SELECT l.space,l.id FROM artifact_links l JOIN tasks t ON t.space=l.space AND t.id=l.task
        JOIN pauses p ON p.space=t.space AND p.project=t.project WHERE p.number=new.pause);
END;

CREATE TRIGGER IF NOT EXISTS access_dropped AFTER INSERT ON drops BEGIN
    UPDATE artifact_links SET number=number+1 WHERE space=new.space AND ended IS NULL AND task=new.task
        AND id IN (SELECT link FROM link_access WHERE space=new.space);
    DELETE FROM link_access WHERE space=new.space AND link IN
        (SELECT id FROM artifact_links WHERE space=new.space AND task=new.task);
    DELETE FROM earlier_publications WHERE space=new.space AND link IN
        (SELECT id FROM artifact_links WHERE space=new.space AND task=new.task);
END;

CREATE TRIGGER IF NOT EXISTS access_accepted AFTER UPDATE OF decision, superseded ON results
WHEN new.decision IS 'accepted' AND new.superseded=0
    AND EXISTS (SELECT 1 FROM task_results r JOIN accepted_tasks t ON t.space=r.space AND t.task=r.task
        WHERE r.space=new.space AND r.result=new.id) BEGIN
    UPDATE artifact_links SET number=number+1 WHERE space=new.space AND ended IS NULL
        AND id IN (SELECT link FROM link_access WHERE space=new.space)
        AND task IN (SELECT task FROM task_results WHERE space=new.space AND result=new.id);
    DELETE FROM link_access WHERE space=new.space AND link IN
        (SELECT id FROM artifact_links WHERE space=new.space AND task IN (SELECT task FROM task_results WHERE space=new.space AND result=new.id));
    DELETE FROM earlier_publications WHERE space=new.space AND link IN
        (SELECT id FROM artifact_links WHERE space=new.space AND task IN (SELECT task FROM task_results WHERE space=new.space AND result=new.id));
END;

-- Settlement sees the final set of changes and steps. An approval alone can leave
-- every change accepted, even if no result or merge decision changed.
CREATE TRIGGER IF NOT EXISTS access_done AFTER UPDATE OF done ON plans
WHEN (new.done IS NOT NULL AND old.done IS NULL)
    OR (EXISTS (SELECT 1 FROM artifact_links l JOIN link_access a ON a.space=l.space AND a.link=l.id
            WHERE l.space=new.space AND l.task=new.task AND a.active)
        AND (new.done IS NOT NULL OR EXISTS (SELECT 1 FROM accepted_tasks WHERE space=new.space AND task=new.task)))
BEGIN
    UPDATE artifact_links SET number=number+1 WHERE space=new.space AND ended IS NULL AND task=new.task
        AND id IN (SELECT link FROM link_access WHERE space=new.space);
    DELETE FROM link_access WHERE space=new.space AND link IN
        (SELECT id FROM artifact_links WHERE space=new.space AND task=new.task);
    DELETE FROM earlier_publications WHERE space=new.space AND link IN
        (SELECT id FROM artifact_links WHERE space=new.space AND task=new.task);
END;

CREATE TRIGGER IF NOT EXISTS access_completed AFTER UPDATE OF confirmed ON initiatives WHEN new.confirmed IS NOT NULL AND old.confirmed IS NULL BEGIN
    UPDATE artifact_links SET number=number+1 WHERE space=new.space AND ended IS NULL
        AND id IN (SELECT link FROM link_access WHERE space=new.space)
        AND task IN (SELECT task FROM members WHERE space=new.space AND initiative=new.id);
    DELETE FROM link_access WHERE space=new.space AND link IN
        (SELECT id FROM artifact_links WHERE space=new.space AND task IN (SELECT task FROM members WHERE space=new.space AND initiative=new.id));
    DELETE FROM earlier_publications WHERE space=new.space AND link IN
        (SELECT id FROM artifact_links WHERE space=new.space AND task IN (SELECT task FROM members WHERE space=new.space AND initiative=new.id));
END;

-- Removing a narrow rule can expose an older one. It was not what ran before the update.
CREATE TRIGGER IF NOT EXISTS earlier_rule_ended AFTER UPDATE OF ended_at ON action_rules
WHEN old.ended_at IS NULL AND new.ended_at IS NOT NULL BEGIN
    DELETE FROM earlier_publications WHERE space=new.space AND link IN
        (SELECT l.id FROM artifact_links l JOIN tasks t ON t.space=l.space AND t.id=l.task
            JOIN artifacts a ON a.space=l.space AND a.id=l.artifact
            WHERE l.space=new.space AND t.project=new.project AND a.kind=new.kind
            AND (new.task IS NULL OR l.task=new.task) AND (new.artifact IS NULL OR l.artifact=new.artifact));
END;

CREATE TRIGGER IF NOT EXISTS earlier_override_changed AFTER INSERT ON kind_overrides BEGIN
    DELETE FROM earlier_publications WHERE space=new.space AND link IN
        (SELECT l.id FROM artifact_links l JOIN artifacts a ON a.space=l.space AND a.id=l.artifact
            WHERE l.space=new.space AND a.kind=new.kind);
END;

CREATE TRIGGER IF NOT EXISTS earlier_request_closed AFTER UPDATE OF stood ON sendings
WHEN old.stood='open' AND new.stood IS NOT 'open' BEGIN
    DELETE FROM earlier_publications WHERE space=new.space AND link IN
        (SELECT id FROM artifact_links WHERE space=new.space AND task=new.task AND artifact=new.artifact);
END;

-- A force push back to the same commit must not revive an old question or its answer.
CREATE TRIGGER IF NOT EXISTS reviews_of_another_version AFTER UPDATE OF version, gone ON artifacts
WHEN new.version <> old.version OR new.gone > old.gone BEGIN
    UPDATE review_questions SET ended=CAST(unixepoch('subsec')*1000 AS INTEGER)
    WHERE space=new.space AND ended IS NULL AND seq IN
        (SELECT seq FROM artifact_news WHERE space=new.space AND artifact=new.id);
    UPDATE review_rights SET since=(SELECT coalesce(max(seq),0) FROM events)
    WHERE space=new.space AND ended IS NULL AND task IN
        (SELECT task FROM sendings WHERE space=new.space AND artifact=new.id);
END;

CREATE TRIGGER IF NOT EXISTS reviews_without_a_draft AFTER UPDATE OF ended_at ON draft_rights
WHEN new.ended_at IS NOT NULL BEGIN
    UPDATE review_rights SET ended=new.ended_at WHERE draft=new.number AND ended IS NULL;
END;

CREATE TRIGGER IF NOT EXISTS reviews_without_a_start AFTER UPDATE OF ended ON beforehand
WHEN new.ended IS NOT NULL BEGIN
    UPDATE review_rights SET ended=CAST(unixepoch('subsec')*1000 AS INTEGER)
    WHERE starts_with=new.number AND ended IS NULL;
END;

-- End the process as for a log reader. An interrupted assessment cannot become an answer.
CREATE TRIGGER IF NOT EXISTS reviews_taken_back AFTER UPDATE OF ended ON review_rights
WHEN new.ended IS NOT NULL AND old.ended IS NULL BEGIN
    UPDATE run_deadlines SET at=min(at,unixepoch()) WHERE space=new.space AND phase IN
        (SELECT phase FROM review_batches WHERE allowed_by=new.number);
    UPDATE workers SET state='fenced' WHERE space=new.space AND state='active' AND phase IN
        (SELECT phase FROM review_batches WHERE allowed_by=new.number);
END;

-- Only restrictions. The task keeps its original workflow snapshot, including
-- review requirements. The comparison belongs to one line of one proposal.
CREATE TABLE IF NOT EXISTS task_limits (
    space TEXT NOT NULL,
    task TEXT NOT NULL,
    workflow TEXT NOT NULL CHECK(json_valid(workflow)),
    asks TEXT NOT NULL DEFAULT '[]' CHECK(json_valid(asks)),
    current_limits TEXT NOT NULL DEFAULT '[]' CHECK(json_valid(current_limits)),
    changed_at INTEGER NOT NULL DEFAULT 0,
    changed TEXT,
    revision TEXT NOT NULL DEFAULT (lower(hex(randomblob(16)))),
    PRIMARY KEY (space,task),
    FOREIGN KEY (space,task) REFERENCES tasks(space,id) ON DELETE CASCADE
) STRICT;

-- A restored rule cannot reactivate a link grant. A fresh approval starts unticked.
CREATE TRIGGER IF NOT EXISTS limits_revoke AFTER UPDATE OF changed ON task_limits
WHEN new.changed IS NOT NULL BEGIN
    INSERT INTO clock(only,last) VALUES (1,1) ON CONFLICT(only) DO UPDATE SET last=last+1;
    UPDATE task_limits SET changed_at=(SELECT last FROM clock)
        WHERE space=new.space AND task=new.task;
    UPDATE artifact_links SET number=number+1 WHERE space=new.space AND task=new.task AND ended IS NULL;
    UPDATE artifacts SET reading=reading+1 WHERE space=new.space AND id IN
        (SELECT artifact FROM artifact_links WHERE space=new.space AND task=new.task AND ended IS NULL);
    UPDATE artifact_actions SET kept=1, why=new.changed,
        reading=(SELECT reading FROM artifacts WHERE space=new.space AND id=artifact_actions.artifact)
        WHERE space=new.space AND state='asks' AND artifact IN
        (SELECT artifact FROM artifact_links WHERE space=new.space AND task=new.task AND ended IS NULL);
    DELETE FROM link_access WHERE space=new.space AND link IN
        (SELECT id FROM artifact_links WHERE space=new.space AND task=new.task);
END;

-- Until the first yes, even a draft with no limits must show the new terms.
-- A yes to the brief already fixes the workflow for the task.
CREATE TRIGGER IF NOT EXISTS limits_workflow AFTER INSERT ON workflow_versions BEGIN
    INSERT INTO task_limits(space,task,workflow,changed,current_limits)
    SELECT t.space,t.id,'[]','The workflow changed.',(
            SELECT json_group_array(DISTINCT a.value||':'||json_extract(p.value,'$.name'))
            FROM workflow_versions v, json_each(v.snapshot,'$.workflow.phases') p, json_each(p.value,'$.askMe') a
            WHERE v.space=new.space AND v.workflow=new.workflow
                AND v.scope IN ('',t.project)
                AND v.revision=(SELECT max(revision) FROM workflow_versions
                    WHERE space=v.space AND workflow=v.workflow AND scope=v.scope)
        )
    FROM tasks t WHERE t.space=new.space AND json_extract(t.snapshot,'$.workflow.id')=new.workflow
        AND (t.project=new.scope OR new.scope='')
        AND NOT EXISTS (SELECT 1 FROM publications p WHERE p.space=t.space AND p.task=t.id)
        AND NOT EXISTS (SELECT 1 FROM brief_yes b WHERE b.space=t.space AND b.task=t.id)
    ON CONFLICT(space,task) DO UPDATE SET changed=excluded.changed,
        revision=lower(hex(randomblob(16))),current_limits=excluded.current_limits;
END;

CREATE TRIGGER IF NOT EXISTS limits_person AFTER INSERT ON needs_person
WHEN new.artifact IS NULL BEGIN
    UPDATE task_limits SET changed='A limit changed.', revision=lower(hex(randomblob(16)))
    WHERE space=new.space AND (new.project IS NULL OR task IN
        (SELECT id FROM tasks t WHERE t.space=new.space AND t.project=new.project
        AND (new.initiative IS NULL OR t.id IN (SELECT task FROM members
        WHERE space=new.space AND initiative=new.initiative))));
END;

CREATE TRIGGER IF NOT EXISTS limits_person_removed AFTER UPDATE OF ended_at ON needs_person
WHEN new.artifact IS NULL AND old.ended_at IS NOT new.ended_at BEGIN
    UPDATE task_limits SET changed='A limit changed.', revision=lower(hex(randomblob(16)))
    WHERE space=new.space AND (new.project IS NULL OR task IN
        (SELECT id FROM tasks t WHERE t.space=new.space AND t.project=new.project
        AND (new.initiative IS NULL OR t.id IN (SELECT task FROM members
        WHERE space=new.space AND initiative=new.initiative))));
END;

CREATE TRIGGER IF NOT EXISTS limits_sign_in AFTER UPDATE OF ended ON beforehand
WHEN old.ended IS NULL AND new.ended IN ('account','signed_in') BEGIN
    UPDATE task_limits SET changed='An account changed.', revision=lower(hex(randomblob(16)))
    WHERE space=new.space AND task=new.task;
END;

CREATE TRIGGER IF NOT EXISTS limits_account AFTER UPDATE OF kind,by_use,balanced,budget ON accounts
WHEN old.kind IS NOT new.kind OR old.by_use IS NOT new.by_use OR old.balanced IS NOT new.balanced
    OR (old.budget IS NOT new.budget AND new.budget='not_set') BEGIN
    UPDATE task_limits SET changed='An account changed.', revision=lower(hex(randomblob(16)))
    WHERE space=new.space AND task IN (SELECT b.task FROM beforehand b
        LEFT JOIN beforehand_phases p ON b.number=p.number
        WHERE b.space=new.space AND (b.account=new.id OR p.agent=new.id));
END;
