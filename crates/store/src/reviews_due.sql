-- Decides: rights, start
-- Repeated before reserving a run, handing it the brief, and sending an answer.
-- A read-only step may have accepted the same files after the builder.
SELECT payer.budget, (SELECT waiting FROM review_referrals o WHERE o.space=a.space
    AND o.allowed_by=a.number AND o.seq=n.seq) AS waiting, a.number AS permission, a.starts_with, h.keep_model IS NOT NULL AS same_model, fix.number IS NOT NULL AS repair,
    repaired.seq IS NOT NULL AS repaired, a.task, a.builder, a.publication, a.rounds, a.answer, a.owner,
    a.starts-(SELECT count(*) FROM review_batches b WHERE b.allowed_by=a.number) AS left,
    coalesce(h.agent,f.account) AS account, iif(h.agent IS NULL,f.signed_in,h.person) AS person,
    iif(h.agent IS NULL,f.asked_model,h.model) AS model, iif(h.agent IS NULL,f.asked_effort,h.effort) AS effort,
    s.id AS sending, s.commit_id, r.id AS result, l.id AS link, d.id AS artifact, d.digest, d.theirs,
    d.reading, d.data->>'account' AS viewer, n.seq, n.entry, n.by_id, max(n.at) OVER (PARTITION BY a.number,s.id) AS at, d.read_at, r.generation AS built, r.files AS built_files,
    g.binds->>'account' AS posting, g.binds->>'base' AS base, s.branch, g.binds->>'repository' AS repository,
    c.value->>'id' AS thread, proof.value->>'updated' AS updated, c.value->'comments' AS entries,
    q.batch, q.opinion, q.words, q.updated AS was, q.conversation, coalesce(q.action,repaired.action) AS action, x.state AS sent,
    w.state='active' AS active, b.head AS read_head, b.result AS read_result, b.link AS read_link,
    b.sending AS read_sending, b.phase AS reader, b.generation,
    EXISTS (SELECT 1 FROM review_batches z JOIN workers v ON v.space=z.space AND v.phase=z.phase
        AND v.generation=z.generation WHERE z.allowed_by=a.number AND v.state='active') AS working
FROM review_rights a
LEFT JOIN repair_rights fix ON fix.number=a.number
JOIN phases p ON p.space=a.space AND p.task=a.task AND p.id=a.builder AND NOT p.read_only
JOIN beforehand f ON f.number=a.starts_with AND f.task=a.task AND f.space=a.space AND f.ended IS NULL
JOIN beforehand_phases h ON h.number=f.number AND h.phase=p.id AND NOT h.retired AND h.request_stop IS NULL
JOIN accounts payer ON payer.space=a.space AND payer.id=coalesce(h.agent,f.account)
JOIN plans plan ON plan.space=a.space AND plan.task=a.task AND plan.done IS NULL AND plan.version=f.plan
JOIN draft_rights g ON g.space=a.space AND g.task=a.task AND g.number=a.draft AND g.ended_at IS NULL
JOIN kind_yes y ON y.space=a.space AND y.number=a.kind_yes AND y.kind=g.kind AND y.ended_at IS NULL
JOIN results r ON r.space=p.space AND r.phase=p.id AND r.publication=a.publication
    AND r.decision='accepted' AND (NOT r.superseded OR ?3 IS NOT NULL)
LEFT JOIN task_results t ON t.space=a.space AND t.task=a.task AND t.line=p.line AND t.files=r.files AND NOT t.is_out
JOIN sendings s ON s.space=a.space AND s.task=a.task AND s.line=p.line AND s.files=r.files
    AND s.by_design=a.draft AND s.state='opened' AND s.stood='open' AND s.later IS NULL AND s.as_sent AND s.is_draft
    AND s.commit_id<>'' AND s.verified AND s.by_us AND NOT s.let_be AND s.unsure_since IS NULL
    AND s.host=g.binds->>'host' AND s.repository=g.binds->>'repository' AND s.base=g.binds->>'base'
    AND s.public=g.binds->>'public' AND s.internal=g.binds->>'internal'
LEFT JOIN sending_results sr ON sr.space=s.space AND sr.sending=s.id AND sr.commit_id=s.commit_id AND sr.result=t.result
JOIN artifacts d ON d.space=s.space AND d.id=s.artifact AND d.version=s.commit_id
    AND d.kind=g.kind AND d.digest=y.digest AND d.fields->>'state'='open' AND d.fields->>'draft'=1
    AND NOT d.gone AND d.why IS NULL AND d.kept=d.looks AND d.hold IN ('none','no')
    AND d.read_at IS NOT NULL AND json_valid(d.data) AND d.data->>'account' IS NOT NULL
JOIN artifact_links l ON l.space=d.space AND l.artifact=d.id AND l.task=a.task AND l.confirmed AND l.ended IS NULL
JOIN json_each(d.data,'$.conversations') c ON c.value->>'resolved'=0
    AND c.value->>'partial'=0 AND c.value->>'id'<>''
JOIN json_each(c.value) proof ON proof.type='object'
    AND proof.key=CASE c.value->>'outdated' WHEN 0 THEN 'request' WHEN 1 THEN 'earlierRequest' END
    AND proof.value->>'updated'<>'' AND proof.value->>'viewer'=g.binds->>'account'
JOIN artifact_news n ON n.space=d.space AND n.artifact=d.id AND n.sort='line_comment' AND NOT n.older AND n.action IS NULL
    AND n.entry=proof.value->>'entry' AND n.entry=c.value->>'$.comments[#-1]'
    AND n.by_id=proof.value->>'writer' AND n.by_id<>g.binds->>'account'
JOIN artifact_entries e ON e.space=n.space AND e.artifact=n.artifact AND e.id=n.entry
    AND e.here AND e.sort=n.sort AND e.by_id=n.by_id AND e.text=n.text AND e.reply_to IS n.reply_to
JOIN news_people u ON u.space=d.space AND u.kind=d.kind AND u.person=n.by_id AND NOT u.everyone AND n.seq>u.since
LEFT JOIN review_questions q ON q.space=a.space AND q.seq=n.seq
LEFT JOIN review_batches b ON b.space=q.space AND b.id=q.batch
LEFT JOIN workers w ON w.space=b.space AND w.phase=b.phase AND w.generation=b.generation
LEFT JOIN review_repairs repaired ON repaired.space=q.space AND repaired.seq=q.seq
LEFT JOIN artifact_actions x ON x.space=q.space AND x.id=coalesce(q.action,repaired.action)
WHERE a.space=?1 AND a.ended IS NULL AND (?2 IS NULL OR a.task=?2)
AND (c.value->>'outdated'=0 OR repaired.seq IS NOT NULL)
AND (q.seq IS NULL OR (b.allowed_by=a.number AND q.thread=c.value->>'id'))
AND (
    -- A repair worker may still be waiting for room. Only the exact retired result and
    -- original sending can authorize that launch. Nothing else may use the retired result.
    (?3 IS NOT NULL AND repaired.seq=?3 AND r.id=b.result AND r.superseded
        AND s.id=b.sending AND b.head=s.commit_id AND q.ended IS NULL AND fix.number IS NOT NULL)
    OR (?3 IS NULL AND sr.result IS NOT NULL AND (
        (repaired.seq IS NULL AND q.ended IS NULL AND n.version=d.version AND n.seq>a.since)
        OR (repaired.seq IS NOT NULL AND fix.number IS NOT NULL AND q.opinion='inside'
            AND r.generation=repaired.generation AND r.files<>(SELECT files FROM results WHERE space=b.space AND id=b.result)
            AND s.commit_id<>b.head AND s.artifact=(SELECT artifact FROM sendings WHERE space=b.space AND id=b.sending)
            AND s.branch=(SELECT branch FROM sendings WHERE space=b.space AND id=b.sending))
    ))
)
AND NOT EXISTS (SELECT 1 FROM review_referrals o WHERE o.space=a.space AND o.allowed_by=a.number AND o.thread=c.value->>'id' AND (o.waiting IS NULL OR o.seq<>n.seq))
AND EXISTS (SELECT 1 FROM json_each(a.reviewers) WHERE value=n.by_id)
AND a.overrides=(SELECT coalesce(max(number),0) FROM kind_overrides WHERE space=g.space AND kind=g.kind)
AND NOT EXISTS (SELECT 1 FROM kind_overrides WHERE space=g.space AND kind=g.kind AND number=a.overrides AND ended_at>=a.at)
AND a.publication=(SELECT max(number) FROM publications WHERE space=a.space AND task=a.task)
AND a.revision=(SELECT max(number) FROM revisions WHERE space=a.space AND task=a.task)
AND f.number=(SELECT max(number) FROM beforehand WHERE space=a.space AND task=a.task AND answers IS NULL)
AND NOT EXISTS (SELECT 1 FROM pauses WHERE space=a.space AND project=p.project AND number>a.pause)
AND EXISTS (SELECT 1 FROM sendings o WHERE o.space=s.space AND o.task=s.task AND o.line=s.line
    AND o.artifact=s.artifact AND o.by_design=a.draft AND o.created AND o.onto IS NULL AND o.state='opened')
AND NOT EXISTS (SELECT 1 FROM artifact_links other WHERE other.space=l.space AND other.task=l.task
    AND other.artifact=l.artifact AND other.ended IS NOT NULL)
AND NOT EXISTS (SELECT 1 FROM artifact_news later WHERE later.space=n.space AND later.artifact=n.artifact
    AND later.entry=n.entry AND later.seq>n.seq)
AND NOT EXISTS (SELECT 1 FROM drops WHERE space=a.space AND task=a.task AND (taken_up IS NULL OR at>=a.at))
AND NOT EXISTS (SELECT 1 FROM link_news u WHERE u.space=l.space AND u.link=l.id AND u.seq=n.seq AND u.state='dismissed')
AND NOT EXISTS (SELECT 1 FROM held_tasks WHERE space=a.space AND task=a.task)
AND NOT EXISTS (SELECT 1 FROM left_out WHERE space=a.space AND task=a.task AND at>=a.at)
