// Guards data: both upgrade and go-back start from the same schema without merge holds.
pub const BEFORE_HOLDS: &[&str] = &[
    "DROP VIEW actions_for_owner",
    "CREATE VIEW actions_for_owner AS
    SELECT x.space, x.id, x.artifact FROM open_actions x WHERE x.state IN ('asks', 'unsure')
    UNION ALL
    SELECT r.space, r.action, r.artifact FROM action_requests r
    JOIN artifacts a ON a.space = r.space AND a.id = r.artifact
    WHERE r.replaced = 0 AND (r.state = 'no_answer'
        OR (r.state = 'failed' AND r.stopped = 'last_try'
            AND ((a.gone = 0 AND a.version = r.version) OR a.older_held = 1)))",
    "DROP TABLE merge_failures",
    "DROP TRIGGER sending_result_changed",
    "DROP TRIGGER drafts_insert",
    "DROP TABLE sending_results",
    "CREATE TRIGGER drafts_insert AFTER INSERT ON sendings WHEN new.by_design IS NOT NULL BEGIN
        UPDATE sendings SET result = coalesce((SELECT t.result FROM task_results t
            WHERE t.space = new.space AND t.task = new.task AND t.files = new.files), result)
        WHERE space = new.space AND id = new.id;
    END",
    "DROP VIEW same_changes",
    "DROP TABLE artifact_addresses",
    "ALTER TABLE artifacts DROP COLUMN queue_seen",
    "ALTER TABLE artifacts DROP COLUMN hold",
    "ALTER TABLE artifacts DROP COLUMN look_after_hold",
    "ALTER TABLE artifacts DROP COLUMN merge_after",
    "ALTER TABLE artifact_actions DROP COLUMN merge_send",
    "ALTER TABLE artifact_actions DROP COLUMN merge_grounds",
    "ALTER TABLE artifact_actions DROP COLUMN only_link",
    "ALTER TABLE action_requests DROP COLUMN previous_try",
    "DROP TRIGGER limits_person",
    "DROP TRIGGER limits_person_removed",
    "DROP TRIGGER needs_person_insert",
    "DROP TRIGGER needs_person_update",
    "DROP INDEX needs_person_once",
    "ALTER TABLE needs_person DROP COLUMN artifact",
    "CREATE UNIQUE INDEX needs_person_once ON needs_person
        (space, coalesce(project, ''), coalesce(initiative, ''), action) WHERE ended_at IS NULL",
    "CREATE TRIGGER needs_person_insert AFTER INSERT ON needs_person BEGIN
        INSERT INTO changes (space, project) VALUES (new.space, coalesce(new.project, '')); END",
    "CREATE TRIGGER needs_person_update AFTER UPDATE ON needs_person BEGIN
        INSERT INTO changes (space, project) VALUES (new.space, coalesce(new.project, '')); END",
];
