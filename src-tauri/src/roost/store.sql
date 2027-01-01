-- v69. Local execution records do not cascade away with source/project/workspace deletion.
CREATE TABLE roost_tasks (
    id TEXT PRIMARY KEY NOT NULL,
    legacy_card_id TEXT UNIQUE,
    source_host TEXT, source_node_id TEXT, repository TEXT, issue_number INTEGER,
    current_revision_id TEXT,
    archived_at INTEGER,
    UNIQUE(source_host, source_node_id),
    CHECK ((source_host IS NULL AND source_node_id IS NULL AND repository IS NULL AND issue_number IS NULL)
        OR (source_host IS NOT NULL AND source_node_id IS NOT NULL AND repository IS NOT NULL AND issue_number > 0)),
    FOREIGN KEY(current_revision_id, id) REFERENCES roost_revisions(id, task_id) DEFERRABLE INITIALLY DEFERRED
);
CREATE INDEX roost_tasks_archive ON roost_tasks(archived_at, id);
CREATE TABLE roost_revisions (
    id TEXT PRIMARY KEY NOT NULL,
    task_id TEXT NOT NULL REFERENCES roost_tasks(id),
    predecessor_id TEXT,
    source_snapshot_id TEXT REFERENCES roost_snapshots(id),
    title TEXT NOT NULL, instructions TEXT NOT NULL,
    criteria TEXT NOT NULL CHECK(json_valid(criteria) AND json_type(criteria)='array'),
    project_id TEXT, created_at INTEGER NOT NULL,
    UNIQUE(id, task_id),
    FOREIGN KEY(predecessor_id, task_id) REFERENCES roost_revisions(id, task_id)
);
CREATE INDEX roost_revisions_task ON roost_revisions(task_id, created_at, id);
CREATE TABLE roost_initiatives (
    id TEXT PRIMARY KEY NOT NULL,
    source_host TEXT NOT NULL, source_node_id TEXT NOT NULL,
    repository TEXT NOT NULL, issue_number INTEGER NOT NULL CHECK(issue_number > 0),
    integration_task_id TEXT NOT NULL REFERENCES roost_tasks(id),
    UNIQUE(source_host, source_node_id)
);
CREATE TABLE roost_members (
    initiative_id TEXT NOT NULL REFERENCES roost_initiatives(id),
    task_id TEXT NOT NULL REFERENCES roost_tasks(id),
    PRIMARY KEY(initiative_id, task_id)
);
CREATE TABLE roost_snapshots (
    id TEXT PRIMARY KEY NOT NULL,
    initiative_id TEXT NOT NULL REFERENCES roost_initiatives(id),
    observed_at INTEGER NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('complete','partial','unavailable')),
    observation TEXT NOT NULL CHECK(json_valid(observation))
);
CREATE INDEX roost_snapshots_initiative ON roost_snapshots(initiative_id, observed_at, id);
CREATE TABLE roost_assignments (
    id TEXT PRIMARY KEY NOT NULL,
    task_id TEXT REFERENCES roost_tasks(id),
    initiative_id TEXT REFERENCES roost_initiatives(id),
    role TEXT NOT NULL CHECK(role IN ('build','test','review')),
    version INTEGER NOT NULL CHECK(version > 0),
    selection TEXT NOT NULL CHECK(json_valid(selection)),
    created_at INTEGER NOT NULL,
    CHECK(task_id IS NULL OR initiative_id IS NULL)
);
CREATE UNIQUE INDEX roost_assignment_version ON roost_assignments(coalesce(task_id,''), coalesce(initiative_id,''), role, version);
CREATE TABLE roost_workspaces (
    id TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL, folder TEXT NOT NULL, branch TEXT NOT NULL, base_commit TEXT NOT NULL,
    owner TEXT NOT NULL CHECK(owner IN ('roost','goal','external')),
    state TEXT NOT NULL CHECK(state IN ('available','missing','archived'))
);
CREATE UNIQUE INDEX roost_workspace_available ON roost_workspaces(folder) WHERE state='available';
CREATE TABLE roost_attempts (
    id TEXT PRIMARY KEY NOT NULL,
    task_revision_id TEXT NOT NULL REFERENCES roost_revisions(id),
    workspace_id TEXT NOT NULL REFERENCES roost_workspaces(id),
    plan_id TEXT NOT NULL UNIQUE,
    agent_id TEXT NOT NULL,
    job TEXT NOT NULL CHECK(job IN ('build','test','review','fix')),
    created_at INTEGER NOT NULL
);
CREATE INDEX roost_attempts_revision ON roost_attempts(task_revision_id, created_at, id);
CREATE TABLE roost_attempt_events (
    attempt_id TEXT NOT NULL REFERENCES roost_attempts(id),
    sequence INTEGER NOT NULL CHECK(sequence >= 0),
    state TEXT NOT NULL CHECK(state IN ('prepared','starting','running','waiting','reconciling','finished','failed','stopped','launchFailed')),
    session TEXT CHECK(session IS NULL OR json_valid(session)),
    at INTEGER NOT NULL,
    PRIMARY KEY(attempt_id, sequence)
);
CREATE TABLE roost_deliverables (
    id TEXT PRIMARY KEY NOT NULL,
    task_revision_id TEXT NOT NULL REFERENCES roost_revisions(id),
    workspace_id TEXT REFERENCES roost_workspaces(id),
    kind TEXT NOT NULL CHECK(kind IN ('commit','contractArtifact')),
    revision TEXT NOT NULL, reference TEXT NOT NULL,
    UNIQUE(id, task_revision_id)
);
CREATE TABLE roost_acceptances (
    id TEXT PRIMARY KEY NOT NULL,
    task_revision_id TEXT NOT NULL REFERENCES roost_revisions(id),
    deliverable_id TEXT NOT NULL,
    scope TEXT NOT NULL CHECK(scope IN ('package','contract')), gate_id TEXT,
    actor_id TEXT NOT NULL, reason TEXT NOT NULL,
    evidence_ids TEXT NOT NULL CHECK(json_valid(evidence_ids) AND json_type(evidence_ids)='array'),
    limitations TEXT NOT NULL CHECK(json_valid(limitations) AND json_type(limitations)='array'),
    accepted_at INTEGER NOT NULL,
    CHECK((scope='package' AND gate_id IS NULL) OR (scope='contract' AND gate_id IS NOT NULL)),
    FOREIGN KEY(deliverable_id, task_revision_id) REFERENCES roost_deliverables(id, task_revision_id)
);
CREATE TABLE roost_revocations (
    id TEXT PRIMARY KEY NOT NULL,
    acceptance_id TEXT NOT NULL REFERENCES roost_acceptances(id),
    actor_id TEXT NOT NULL, reason TEXT NOT NULL, at INTEGER NOT NULL
);
CREATE TABLE roost_overrides (
    id TEXT PRIMARY KEY NOT NULL,
    task_id TEXT NOT NULL REFERENCES roost_tasks(id),
    base_snapshot_id TEXT NOT NULL REFERENCES roost_snapshots(id),
    supersedes_id TEXT,
    operation TEXT NOT NULL CHECK(json_valid(operation)),
    actor_id TEXT NOT NULL, reason TEXT NOT NULL, created_at INTEGER NOT NULL,
    UNIQUE(id, task_id),
    FOREIGN KEY(supersedes_id, task_id) REFERENCES roost_overrides(id, task_id)
);
CREATE TABLE roost_history (
    sequence INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id TEXT NOT NULL REFERENCES roost_tasks(id),
    kind TEXT NOT NULL, entity_id TEXT NOT NULL, at INTEGER NOT NULL
);
CREATE INDEX roost_history_task ON roost_history(task_id, sequence);
-- Legacy observations are not attempts: their original task revision and episode are unknown.
CREATE TABLE roost_legacy_starts (
    sequence INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id TEXT NOT NULL REFERENCES roost_tasks(id),
    card TEXT NOT NULL, folder TEXT NOT NULL, job TEXT NOT NULL, commit_id TEXT NOT NULL,
    session TEXT NOT NULL, branch TEXT NOT NULL, at INTEGER NOT NULL,
    stopped INTEGER NOT NULL, tool TEXT NOT NULL,
    captured_at INTEGER NOT NULL DEFAULT (unixepoch()*1000),
    observation TEXT NOT NULL CHECK(observation IN ('imported','inserted','updated','removed'))
);
CREATE INDEX roost_legacy_starts_task ON roost_legacy_starts(task_id, sequence);

-- Preserve all known card identities. Unknown external bodies/revisions remain NULL.
INSERT INTO roost_tasks(id, legacy_card_id)
SELECT lower(hex(randomblob(16))), card FROM (
    SELECT 'roost-' || number AS card FROM board_cards
    UNION SELECT card FROM board_ready
    UNION SELECT card FROM board_crew WHERE card <> ''
    UNION SELECT card FROM board_starts
);
INSERT INTO roost_revisions(id, task_id, title, instructions, criteria, project_id, created_at)
SELECT lower(hex(randomblob(16))), t.id, c.title, c.note, '[]', c.project_id, unixepoch()*1000
FROM board_cards c JOIN roost_tasks t ON t.legacy_card_id='roost-' || c.number;
UPDATE roost_tasks SET current_revision_id=(SELECT id FROM roost_revisions WHERE task_id=roost_tasks.id);
INSERT INTO roost_assignments(id, task_id, role, version, selection, created_at)
SELECT lower(hex(randomblob(16))), t.id, c.job, 1,
    CASE WHEN json_type(CASE WHEN json_valid(c.who) THEN c.who ELSE 'null' END)='array' AND NOT EXISTS(SELECT 1 FROM json_each(CASE WHEN json_valid(c.who) THEN c.who ELSE '[]' END) WHERE type<>'text') THEN json_object('kind','override','agentIds',json(c.who)) ELSE json_object('kind','legacyUnknown','raw',c.who) END, unixepoch()*1000
FROM board_crew c LEFT JOIN roost_tasks t ON t.legacy_card_id=c.card AND c.card<>'';
INSERT INTO roost_legacy_starts(task_id,card,folder,job,commit_id,session,branch,at,stopped,tool,observation)
SELECT t.id,s.card,s.folder,s.job,s.commit_id,s.session,s.branch,s.at,s.stopped,s.tool,'imported'
FROM board_starts s JOIN roost_tasks t ON t.legacy_card_id=s.card;

CREATE TRIGGER roost_revisions_no_update BEFORE UPDATE ON roost_revisions
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_revisions_no_delete BEFORE DELETE ON roost_revisions
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_snapshots_no_update BEFORE UPDATE ON roost_snapshots
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_snapshots_no_delete BEFORE DELETE ON roost_snapshots
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_assignments_no_update BEFORE UPDATE ON roost_assignments
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_assignments_no_delete BEFORE DELETE ON roost_assignments
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_attempts_no_update BEFORE UPDATE ON roost_attempts
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_attempts_no_delete BEFORE DELETE ON roost_attempts
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_attempt_events_no_update BEFORE UPDATE ON roost_attempt_events
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_attempt_events_no_delete BEFORE DELETE ON roost_attempt_events
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_deliverables_no_update BEFORE UPDATE ON roost_deliverables
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_deliverables_no_delete BEFORE DELETE ON roost_deliverables
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_acceptances_no_update BEFORE UPDATE ON roost_acceptances
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_acceptances_no_delete BEFORE DELETE ON roost_acceptances
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_revocations_no_update BEFORE UPDATE ON roost_revocations
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_revocations_no_delete BEFORE DELETE ON roost_revocations
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_overrides_no_update BEFORE UPDATE ON roost_overrides
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_overrides_no_delete BEFORE DELETE ON roost_overrides
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_history_no_update BEFORE UPDATE ON roost_history
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_history_no_delete BEFORE DELETE ON roost_history
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_legacy_starts_no_update BEFORE UPDATE ON roost_legacy_starts
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_legacy_starts_no_delete BEFORE DELETE ON roost_legacy_starts
BEGIN SELECT RAISE(ABORT, 'Roost history is immutable'); END;

CREATE TRIGGER roost_revisions_history AFTER INSERT ON roost_revisions WHEN NEW.task_id IS NOT NULL
BEGIN INSERT INTO roost_history(task_id,kind,entity_id,at) VALUES(NEW.task_id,'revision',NEW.id,NEW.created_at); END;

CREATE TRIGGER roost_assignments_history AFTER INSERT ON roost_assignments WHEN NEW.task_id IS NOT NULL
BEGIN INSERT INTO roost_history(task_id,kind,entity_id,at) VALUES(NEW.task_id,'assignment',NEW.id,NEW.created_at); END;

CREATE TRIGGER roost_attempts_history AFTER INSERT ON roost_attempts WHEN (SELECT task_id FROM roost_revisions WHERE id=NEW.task_revision_id) IS NOT NULL
BEGIN INSERT INTO roost_history(task_id,kind,entity_id,at) VALUES((SELECT task_id FROM roost_revisions WHERE id=NEW.task_revision_id),'attempt',NEW.id,NEW.created_at); END;

CREATE TRIGGER roost_acceptances_history AFTER INSERT ON roost_acceptances WHEN (SELECT task_id FROM roost_revisions WHERE id=NEW.task_revision_id) IS NOT NULL
BEGIN INSERT INTO roost_history(task_id,kind,entity_id,at) VALUES((SELECT task_id FROM roost_revisions WHERE id=NEW.task_revision_id),'acceptance',NEW.id,NEW.accepted_at); END;

CREATE TRIGGER roost_overrides_history AFTER INSERT ON roost_overrides WHEN NEW.task_id IS NOT NULL
BEGIN INSERT INTO roost_history(task_id,kind,entity_id,at) VALUES(NEW.task_id,'override',NEW.id,NEW.created_at); END;

CREATE TRIGGER roost_legacy_starts_history AFTER INSERT ON roost_legacy_starts WHEN NEW.task_id IS NOT NULL
BEGIN INSERT INTO roost_history(task_id,kind,entity_id,at) VALUES(NEW.task_id,'legacyStart',CAST(NEW.sequence AS TEXT),NEW.captured_at); END;

CREATE TRIGGER roost_revocations_history AFTER INSERT ON roost_revocations WHEN (SELECT r.task_id FROM roost_acceptances a JOIN roost_revisions r ON r.id=a.task_revision_id WHERE a.id=NEW.acceptance_id) IS NOT NULL
BEGIN INSERT INTO roost_history(task_id,kind,entity_id,at) VALUES((SELECT r.task_id FROM roost_acceptances a JOIN roost_revisions r ON r.id=a.task_revision_id WHERE a.id=NEW.acceptance_id),'revocation',NEW.id,NEW.at); END;

CREATE TRIGGER roost_archive_history AFTER UPDATE OF archived_at ON roost_tasks
WHEN OLD.archived_at IS NOT NEW.archived_at
BEGIN INSERT INTO roost_history(task_id,kind,entity_id,at)
VALUES(NEW.id,CASE WHEN NEW.archived_at IS NULL THEN 'restored' ELSE 'archived' END, NEW.id, coalesce(NEW.archived_at,unixepoch()*1000)); END;

INSERT INTO roost_history(task_id,kind,entity_id,at) SELECT task_id,'revision',id,created_at FROM roost_revisions;
INSERT INTO roost_history(task_id,kind,entity_id,at) SELECT task_id,'assignment',id,created_at FROM roost_assignments WHERE task_id IS NOT NULL;
INSERT INTO roost_history(task_id,kind,entity_id,at) SELECT task_id,'legacyStart',CAST(sequence AS TEXT),captured_at FROM roost_legacy_starts;

CREATE TRIGGER roost_capture_card_insert AFTER INSERT ON board_cards
BEGIN
 INSERT INTO roost_tasks(id,legacy_card_id) SELECT lower(hex(randomblob(16))),'roost-' || NEW.number WHERE NOT EXISTS(SELECT 1 FROM roost_tasks WHERE legacy_card_id='roost-' || NEW.number);
 INSERT INTO roost_revisions(id,task_id,predecessor_id,title,instructions,criteria,project_id,created_at)
 SELECT lower(hex(randomblob(16))),id,current_revision_id,NEW.title,NEW.note,'[]',NEW.project_id,unixepoch()*1000 FROM roost_tasks WHERE legacy_card_id='roost-' || NEW.number;
 UPDATE roost_tasks SET current_revision_id=(SELECT r.id FROM roost_revisions r WHERE r.task_id=roost_tasks.id AND r.predecessor_id IS roost_tasks.current_revision_id ORDER BY r.rowid DESC LIMIT 1)
 WHERE legacy_card_id='roost-' || NEW.number;
END;

CREATE TRIGGER roost_capture_card_update AFTER UPDATE ON board_cards WHEN OLD.title IS NOT NEW.title OR OLD.note IS NOT NEW.note OR OLD.project_id IS NOT NEW.project_id
BEGIN
 INSERT INTO roost_tasks(id,legacy_card_id) SELECT lower(hex(randomblob(16))),'roost-' || NEW.number WHERE NOT EXISTS(SELECT 1 FROM roost_tasks WHERE legacy_card_id='roost-' || NEW.number);
 INSERT INTO roost_revisions(id,task_id,predecessor_id,title,instructions,criteria,project_id,created_at)
 SELECT lower(hex(randomblob(16))),id,current_revision_id,NEW.title,NEW.note,'[]',NEW.project_id,unixepoch()*1000 FROM roost_tasks WHERE legacy_card_id='roost-' || NEW.number;
 UPDATE roost_tasks SET current_revision_id=(SELECT r.id FROM roost_revisions r WHERE r.task_id=roost_tasks.id AND r.predecessor_id IS roost_tasks.current_revision_id ORDER BY r.rowid DESC LIMIT 1)
 WHERE legacy_card_id='roost-' || NEW.number;
END;

CREATE TRIGGER roost_capture_card_delete BEFORE DELETE ON board_cards
BEGIN UPDATE roost_tasks SET archived_at=unixepoch()*1000 WHERE legacy_card_id='roost-' || OLD.number; END;
CREATE TRIGGER roost_capture_ready AFTER INSERT ON board_ready
BEGIN INSERT INTO roost_tasks(id,legacy_card_id) SELECT lower(hex(randomblob(16))),NEW.card WHERE NOT EXISTS(SELECT 1 FROM roost_tasks WHERE legacy_card_id=NEW.card); END;

CREATE TRIGGER roost_capture_crew_insert AFTER INSERT ON board_crew
BEGIN
 INSERT INTO roost_tasks(id,legacy_card_id) SELECT lower(hex(randomblob(16))),NEW.card WHERE NEW.card <> '' AND NOT EXISTS(SELECT 1 FROM roost_tasks WHERE legacy_card_id=NEW.card);
 INSERT INTO roost_assignments(id,task_id,role,version,selection,created_at)
 SELECT lower(hex(randomblob(16))),t.id,NEW.job,
  (SELECT coalesce(max(version),0)+1 FROM roost_assignments WHERE task_id IS t.id AND initiative_id IS NULL AND role=NEW.job),
  CASE WHEN json_type(CASE WHEN json_valid(NEW.who) THEN NEW.who ELSE 'null' END)='array' AND NOT EXISTS(SELECT 1 FROM json_each(CASE WHEN json_valid(NEW.who) THEN NEW.who ELSE '[]' END) WHERE type<>'text') THEN json_object('kind','override','agentIds',json(NEW.who)) ELSE json_object('kind','legacyUnknown','raw',NEW.who) END,unixepoch()*1000
 FROM (SELECT 1) LEFT JOIN roost_tasks t ON t.legacy_card_id=NEW.card AND NEW.card<>'';
END;

CREATE TRIGGER roost_capture_crew_update AFTER UPDATE ON board_crew
BEGIN
 INSERT INTO roost_tasks(id,legacy_card_id) SELECT lower(hex(randomblob(16))),NEW.card WHERE NEW.card <> '' AND NOT EXISTS(SELECT 1 FROM roost_tasks WHERE legacy_card_id=NEW.card);
 INSERT INTO roost_assignments(id,task_id,role,version,selection,created_at)
 SELECT lower(hex(randomblob(16))),t.id,NEW.job,
  (SELECT coalesce(max(version),0)+1 FROM roost_assignments WHERE task_id IS t.id AND initiative_id IS NULL AND role=NEW.job),
  CASE WHEN json_type(CASE WHEN json_valid(NEW.who) THEN NEW.who ELSE 'null' END)='array' AND NOT EXISTS(SELECT 1 FROM json_each(CASE WHEN json_valid(NEW.who) THEN NEW.who ELSE '[]' END) WHERE type<>'text') THEN json_object('kind','override','agentIds',json(NEW.who)) ELSE json_object('kind','legacyUnknown','raw',NEW.who) END,unixepoch()*1000
 FROM (SELECT 1) LEFT JOIN roost_tasks t ON t.legacy_card_id=NEW.card AND NEW.card<>'';
END;

CREATE TRIGGER roost_capture_crew_delete AFTER DELETE ON board_crew
BEGIN
 INSERT INTO roost_tasks(id,legacy_card_id) SELECT lower(hex(randomblob(16))),OLD.card WHERE OLD.card <> '' AND NOT EXISTS(SELECT 1 FROM roost_tasks WHERE legacy_card_id=OLD.card);
 INSERT INTO roost_assignments(id,task_id,role,version,selection,created_at)
 SELECT lower(hex(randomblob(16))),t.id,OLD.job,
  (SELECT coalesce(max(version),0)+1 FROM roost_assignments WHERE task_id IS t.id AND initiative_id IS NULL AND role=OLD.job),
  json_object('kind','inherit'),unixepoch()*1000
 FROM (SELECT 1) LEFT JOIN roost_tasks t ON t.legacy_card_id=OLD.card AND OLD.card<>'';
END;

CREATE TRIGGER roost_capture_start_insert AFTER INSERT ON board_starts
BEGIN
 INSERT INTO roost_tasks(id,legacy_card_id) SELECT lower(hex(randomblob(16))),NEW.card WHERE NOT EXISTS(SELECT 1 FROM roost_tasks WHERE legacy_card_id=NEW.card);
 INSERT INTO roost_legacy_starts(task_id,card,folder,job,commit_id,session,branch,at,stopped,tool,observation)
 SELECT id,NEW.card,NEW.folder,NEW.job,NEW.commit_id,NEW.session,NEW.branch,NEW.at,NEW.stopped,NEW.tool,'inserted'
 FROM roost_tasks WHERE legacy_card_id=NEW.card;
END;

CREATE TRIGGER roost_capture_start_update AFTER UPDATE ON board_starts
BEGIN
 INSERT INTO roost_tasks(id,legacy_card_id) SELECT lower(hex(randomblob(16))),NEW.card WHERE NOT EXISTS(SELECT 1 FROM roost_tasks WHERE legacy_card_id=NEW.card);
 INSERT INTO roost_legacy_starts(task_id,card,folder,job,commit_id,session,branch,at,stopped,tool,observation)
 SELECT id,NEW.card,NEW.folder,NEW.job,NEW.commit_id,NEW.session,NEW.branch,NEW.at,NEW.stopped,NEW.tool,'updated'
 FROM roost_tasks WHERE legacy_card_id=NEW.card;
END;

CREATE TRIGGER roost_capture_start_delete AFTER DELETE ON board_starts
BEGIN
 INSERT INTO roost_tasks(id,legacy_card_id) SELECT lower(hex(randomblob(16))),OLD.card WHERE NOT EXISTS(SELECT 1 FROM roost_tasks WHERE legacy_card_id=OLD.card);
 INSERT INTO roost_legacy_starts(task_id,card,folder,job,commit_id,session,branch,at,stopped,tool,observation)
 SELECT id,OLD.card,OLD.folder,OLD.job,OLD.commit_id,OLD.session,OLD.branch,OLD.at,OLD.stopped,OLD.tool,'removed'
 FROM roost_tasks WHERE legacy_card_id=OLD.card;
END;

-- Record state transitions separately from immutable attempt identity.
CREATE TRIGGER roost_attempt_event_history AFTER INSERT ON roost_attempt_events
BEGIN INSERT INTO roost_history(task_id,kind,entity_id,at)
SELECT r.task_id,'attemptState',NEW.attempt_id || ':' || NEW.sequence,NEW.at
FROM roost_attempts a JOIN roost_revisions r ON r.id=a.task_revision_id WHERE a.id=NEW.attempt_id; END;
CREATE TABLE roost_workspace_events (
    sequence INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id TEXT NOT NULL REFERENCES roost_workspaces(id),
    state TEXT NOT NULL, at INTEGER NOT NULL
);
CREATE TRIGGER roost_workspace_created AFTER INSERT ON roost_workspaces
BEGIN INSERT INTO roost_workspace_events(workspace_id,state,at) VALUES(NEW.id,NEW.state,unixepoch()*1000); END;
CREATE TRIGGER roost_workspace_changed AFTER UPDATE OF state ON roost_workspaces WHEN OLD.state<>NEW.state
BEGIN
 INSERT INTO roost_workspace_events(workspace_id,state,at) VALUES(NEW.id,NEW.state,unixepoch()*1000);
 INSERT INTO roost_history(task_id,kind,entity_id,at)
 SELECT DISTINCT r.task_id,'workspace',NEW.id,unixepoch()*1000
 FROM roost_attempts a JOIN roost_revisions r ON r.id=a.task_revision_id WHERE a.workspace_id=NEW.id;
END;
CREATE TRIGGER roost_workspace_events_no_update BEFORE UPDATE ON roost_workspace_events
BEGIN SELECT RAISE(ABORT,'Roost history is immutable'); END;
CREATE TRIGGER roost_workspace_events_no_delete BEFORE DELETE ON roost_workspace_events
BEGIN SELECT RAISE(ABORT,'Roost history is immutable'); END;

CREATE INDEX roost_assignment_latest ON roost_assignments(task_id,initiative_id,role,version DESC);
CREATE INDEX roost_deliverables_revision ON roost_deliverables(task_revision_id);
CREATE INDEX roost_acceptances_revision ON roost_acceptances(task_revision_id);
CREATE INDEX roost_revocations_acceptance ON roost_revocations(acceptance_id);
CREATE INDEX roost_overrides_task ON roost_overrides(task_id);
CREATE INDEX roost_workspace_event_page ON roost_workspace_events(workspace_id,sequence);

CREATE TRIGGER roost_revisions_no_replace BEFORE INSERT ON roost_revisions
WHEN EXISTS(SELECT 1 FROM roost_revisions WHERE id=NEW.id)
BEGIN SELECT RAISE(ABORT,'Roost history is immutable'); END;

CREATE TRIGGER roost_snapshots_no_replace BEFORE INSERT ON roost_snapshots
WHEN EXISTS(SELECT 1 FROM roost_snapshots WHERE id=NEW.id)
BEGIN SELECT RAISE(ABORT,'Roost history is immutable'); END;

CREATE TRIGGER roost_assignments_no_replace BEFORE INSERT ON roost_assignments
WHEN EXISTS(SELECT 1 FROM roost_assignments WHERE id=NEW.id) OR EXISTS(SELECT 1 FROM roost_assignments WHERE task_id IS NEW.task_id AND initiative_id IS NEW.initiative_id AND role=NEW.role AND version=NEW.version)
BEGIN SELECT RAISE(ABORT,'Roost history is immutable'); END;

CREATE TRIGGER roost_attempts_no_replace BEFORE INSERT ON roost_attempts
WHEN EXISTS(SELECT 1 FROM roost_attempts WHERE id=NEW.id)
BEGIN SELECT RAISE(ABORT,'Roost history is immutable'); END;

CREATE TRIGGER roost_deliverables_no_replace BEFORE INSERT ON roost_deliverables
WHEN EXISTS(SELECT 1 FROM roost_deliverables WHERE id=NEW.id)
BEGIN SELECT RAISE(ABORT,'Roost history is immutable'); END;

CREATE TRIGGER roost_acceptances_no_replace BEFORE INSERT ON roost_acceptances
WHEN EXISTS(SELECT 1 FROM roost_acceptances WHERE id=NEW.id)
BEGIN SELECT RAISE(ABORT,'Roost history is immutable'); END;

CREATE TRIGGER roost_revocations_no_replace BEFORE INSERT ON roost_revocations
WHEN EXISTS(SELECT 1 FROM roost_revocations WHERE id=NEW.id)
BEGIN SELECT RAISE(ABORT,'Roost history is immutable'); END;

CREATE TRIGGER roost_overrides_no_replace BEFORE INSERT ON roost_overrides
WHEN EXISTS(SELECT 1 FROM roost_overrides WHERE id=NEW.id)
BEGIN SELECT RAISE(ABORT,'Roost history is immutable'); END;

CREATE TRIGGER roost_attempt_events_no_replace BEFORE INSERT ON roost_attempt_events
WHEN EXISTS(SELECT 1 FROM roost_attempt_events WHERE attempt_id=NEW.attempt_id AND sequence=NEW.sequence)
BEGIN SELECT RAISE(ABORT,'Roost history is immutable'); END;
CREATE TRIGGER roost_workspace_identity BEFORE UPDATE OF project_id,folder,branch,base_commit,owner ON roost_workspaces
WHEN OLD.project_id<>NEW.project_id OR OLD.folder<>NEW.folder OR OLD.branch<>NEW.branch OR OLD.base_commit<>NEW.base_commit OR OLD.owner<>NEW.owner
BEGIN SELECT RAISE(ABORT,'A workspace identity cannot be rewritten'); END;
