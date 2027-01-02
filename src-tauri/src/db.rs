//! Local persistence: conversations, messages and settings in one SQLite file
//! under the app's data directory.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::AppResult;
use crate::mcp::ServerConfig;
use crate::ollama::{DEFAULT_KEEP_ALIVE, DEFAULT_VRAM_BUDGET};

pub const SETTING_VRAM_BUDGET: &str = "vram_budget_gb";
pub const SETTING_KEEP_ALIVE: &str = "ollama_keep_alive";
pub const SETTING_EMBEDDING_MODEL: &str = "embedding_model";
pub const SETTING_SHELL_SANDBOX: &str = "shell_sandbox";
pub const SETTING_TOKEN_LENS: &str = "token_lens";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimePrefs {
    /// `"auto"` or a number of gigabytes.
    pub vram_budget: String,
    /// A duration such as `15m`, or `-1` to keep the model loaded.
    pub keep_alive: String,
    /// Ollama embedding model for the code index. Empty until the user picks one.
    pub embedding_model: String,
    /// `"on"`, `"off"`, or empty for the platform default (on for macOS).
    pub shell_sandbox: String,
    /// `"on"`, `"off"`, or empty. Empty means token probabilities are recorded.
    pub token_lens: String,
}

/// Empty and anything other than an explicit off means the token lens is on.
pub fn token_lens_enabled(value: &str) -> bool {
    !matches!(value.trim(), "off" | "false" | "0")
}

pub(crate) const MIGRATIONS: &[&str] = &[
    // v1
    r#"
    CREATE TABLE conversations (
        id          TEXT PRIMARY KEY,
        title       TEXT NOT NULL,
        model       TEXT,
        created_at  TEXT NOT NULL,
        updated_at  TEXT NOT NULL
    );
    CREATE TABLE messages (
        id               TEXT PRIMARY KEY,
        conversation_id  TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
        role             TEXT NOT NULL,
        content          TEXT NOT NULL,
        model            TEXT,
        created_at       TEXT NOT NULL
    );
    CREATE INDEX idx_messages_conversation ON messages(conversation_id, created_at);
    CREATE TABLE settings (
        key    TEXT PRIMARY KEY,
        value  TEXT NOT NULL
    );
    "#,
    // v2: agent mode
    r#"
    ALTER TABLE conversations ADD COLUMN workspace TEXT;
    ALTER TABLE messages ADD COLUMN tool_calls TEXT;
    ALTER TABLE messages ADD COLUMN tool_call_id TEXT;
    ALTER TABLE messages ADD COLUMN tool_name TEXT;
    ALTER TABLE messages ADD COLUMN tool_ok INTEGER;
    "#,
    // v3: MCP servers
    r#"
    CREATE TABLE mcp_servers (
        id          TEXT PRIMARY KEY,
        name        TEXT NOT NULL UNIQUE,
        command     TEXT NOT NULL,
        args        TEXT NOT NULL,
        env         TEXT NOT NULL,
        enabled     INTEGER NOT NULL,
        created_at  TEXT NOT NULL
    );
    "#,
    // v4: agent profiles
    r#"
    CREATE TABLE profiles (
        id             TEXT PRIMARY KEY,
        name           TEXT NOT NULL,
        system_prompt  TEXT NOT NULL,
        model          TEXT,
        use_tools      INTEGER NOT NULL,
        allowed_tools  TEXT,
        created_at     TEXT NOT NULL
    );
    ALTER TABLE conversations ADD COLUMN profile_id TEXT;
    "#,
    // v5: side-by-side comparisons share a group id
    r#"
    ALTER TABLE conversations ADD COLUMN compare_group TEXT;
    "#,
    // v6: fast/heavy routing, verify command, per-step route, edit checkpoints
    r#"
    ALTER TABLE profiles ADD COLUMN fast_model TEXT;
    ALTER TABLE profiles ADD COLUMN heavy_model TEXT;
    ALTER TABLE profiles ADD COLUMN verify_command TEXT;
    ALTER TABLE profiles ADD COLUMN verify_max_retries INTEGER;
    ALTER TABLE messages ADD COLUMN route TEXT;
    CREATE TABLE checkpoints (
        id               TEXT PRIMARY KEY,
        conversation_id  TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
        message_id       TEXT NOT NULL,
        tool_call_id     TEXT,
        path             TEXT NOT NULL,
        existed          INTEGER NOT NULL,
        content          BLOB,
        reverted         INTEGER NOT NULL DEFAULT 0,
        created_at       TEXT NOT NULL
    );
    CREATE INDEX idx_checkpoints_turn ON checkpoints(conversation_id, message_id);
    "#,
    // v7: local code index (chunks, embeddings, file hashes)
    r#"
    CREATE TABLE code_files (
        workspace     TEXT NOT NULL,
        path          TEXT NOT NULL,
        content_hash  TEXT NOT NULL,
        model         TEXT NOT NULL,
        indexed_at    TEXT NOT NULL,
        PRIMARY KEY (workspace, path)
    );
    CREATE TABLE code_chunks (
        id            INTEGER PRIMARY KEY,
        workspace     TEXT NOT NULL,
        path          TEXT NOT NULL,
        start_line    INTEGER NOT NULL,
        end_line      INTEGER NOT NULL,
        content       TEXT NOT NULL,
        content_hash  TEXT NOT NULL,
        embedding     BLOB NOT NULL,
        model         TEXT NOT NULL
    );
    CREATE INDEX idx_code_chunks_ws_path ON code_chunks(workspace, path);
    CREATE TABLE code_index_meta (
        workspace   TEXT PRIMARY KEY,
        model       TEXT NOT NULL,
        truncated   INTEGER NOT NULL,
        updated_at  TEXT NOT NULL
    );
    "#,
    // v8: remote Streamable HTTP MCP servers
    r#"
    ALTER TABLE mcp_servers ADD COLUMN url TEXT;
    ALTER TABLE mcp_servers ADD COLUMN headers TEXT NOT NULL DEFAULT '{}';
    ALTER TABLE mcp_servers ADD COLUMN auth_token TEXT;
    "#,
    // v9: optional review mode, and pending changesets (turn review + bake-off apply)
    r#"
    ALTER TABLE profiles ADD COLUMN review_edits INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE conversations ADD COLUMN review_edits INTEGER;
    CREATE TABLE changesets (
        id               TEXT PRIMARY KEY,
        conversation_id  TEXT,
        message_id       TEXT,
        workspace        TEXT NOT NULL,
        source           TEXT NOT NULL,
        bakeoff_run_id   TEXT,
        status           TEXT NOT NULL,
        verify_command   TEXT,
        verify_ok        INTEGER,
        verify_output    TEXT,
        feedback         TEXT,
        created_at       TEXT NOT NULL,
        resolved_at      TEXT
    );
    CREATE INDEX idx_changesets_conv ON changesets(conversation_id, created_at);
    CREATE TABLE changeset_files (
        id             TEXT PRIMARY KEY,
        changeset_id   TEXT NOT NULL,
        path           TEXT NOT NULL,
        existed        INTEGER NOT NULL,
        original       TEXT NOT NULL,
        proposed       TEXT NOT NULL,
        binary         INTEGER NOT NULL DEFAULT 0,
        deleted        INTEGER NOT NULL DEFAULT 0,
        status         TEXT NOT NULL,
        applied_hunks  TEXT,
        result_text    TEXT,
        UNIQUE (changeset_id, path)
    );
    "#,
    // v10: model bake-off history
    r#"
    CREATE TABLE bakeoffs (
        id           TEXT PRIMARY KEY,
        prompt       TEXT NOT NULL,
        workspace    TEXT NOT NULL,
        profile_id   TEXT,
        use_tools    INTEGER NOT NULL,
        created_at   TEXT NOT NULL
    );
    CREATE TABLE bakeoff_runs (
        id                  TEXT PRIMARY KEY,
        bakeoff_id          TEXT NOT NULL,
        model               TEXT NOT NULL,
        ordinal             INTEGER NOT NULL,
        verify_ok           INTEGER,
        steps               INTEGER NOT NULL,
        tool_calls          INTEGER NOT NULL,
        additions           INTEGER NOT NULL,
        deletions           INTEGER NOT NULL,
        tokens_per_second   REAL,
        wall_ms             INTEGER NOT NULL,
        errors              INTEGER NOT NULL,
        json_repairs        INTEGER NOT NULL,
        diff                TEXT NOT NULL,
        error               TEXT,
        created_at          TEXT NOT NULL
    );
    CREATE INDEX idx_bakeoff_runs ON bakeoff_runs(bakeoff_id, ordinal);
    CREATE TABLE bakeoff_files (
        id         TEXT PRIMARY KEY,
        run_id     TEXT NOT NULL,
        path       TEXT NOT NULL,
        existed    INTEGER NOT NULL,
        original   TEXT NOT NULL,
        proposed   TEXT NOT NULL,
        binary     INTEGER NOT NULL DEFAULT 0,
        deleted    INTEGER NOT NULL DEFAULT 0
    );
    "#,
    // v11: Hugging Face cache, harness traces, probe history
    r#"
    CREATE TABLE hub_cache (
        key         TEXT PRIMARY KEY,
        body        TEXT NOT NULL,
        fetched_at  TEXT NOT NULL
    );
    CREATE TABLE harness_traces (
        id               TEXT PRIMARY KEY,
        conversation_id  TEXT,
        source           TEXT NOT NULL,
        title            TEXT NOT NULL,
        model            TEXT,
        created_at       TEXT NOT NULL,
        steps            TEXT NOT NULL
    );
    CREATE INDEX idx_traces_conv ON harness_traces(conversation_id, created_at);
    CREATE TABLE probe_sessions (
        id          TEXT PRIMARY KEY,
        title       TEXT NOT NULL,
        models      TEXT NOT NULL,
        created_at  TEXT NOT NULL
    );
    CREATE TABLE probe_results (
        id                  TEXT PRIMARY KEY,
        session_id          TEXT NOT NULL,
        probe_id            TEXT NOT NULL,
        category            TEXT NOT NULL,
        model               TEXT NOT NULL,
        score               REAL NOT NULL,
        passed              INTEGER NOT NULL,
        latency_ms          INTEGER NOT NULL,
        tokens_per_second   REAL,
        output              TEXT NOT NULL,
        trace_id            TEXT,
        detail              TEXT NOT NULL,
        error               TEXT
    );
    CREATE INDEX idx_probe_results_session ON probe_results(session_id);
    "#,
    // v12: fork branches. Older step JSON has no request, and stays readable.
    r#"
    ALTER TABLE harness_traces ADD COLUMN parent_id TEXT;
    ALTER TABLE harness_traces ADD COLUMN fork_step INTEGER;
    ALTER TABLE harness_traces ADD COLUMN fork_edits TEXT;
    ALTER TABLE harness_traces ADD COLUMN fork_files TEXT;
    ALTER TABLE harness_traces ADD COLUMN fork_workspace TEXT;
    "#,
    // v13: harness A/B experiments
    r#"
    CREATE TABLE lab_experiments (
        id            TEXT PRIMARY KEY,
        title         TEXT NOT NULL,
        model         TEXT NOT NULL,
        model_digest  TEXT,
        dial          TEXT,
        differing     TEXT NOT NULL,
        confounded    INTEGER NOT NULL,
        repetitions   INTEGER NOT NULL,
        variant_a     TEXT NOT NULL,
        variant_b     TEXT NOT NULL,
        probe_ids     TEXT NOT NULL,
        created_at    TEXT NOT NULL,
        updated_at    TEXT NOT NULL
    );
    CREATE TABLE lab_trials (
        id                  TEXT PRIMARY KEY,
        experiment_id       TEXT NOT NULL,
        variant             TEXT NOT NULL,
        probe_id            TEXT NOT NULL,
        title               TEXT NOT NULL,
        category            TEXT NOT NULL,
        repetition          INTEGER NOT NULL,
        passed              INTEGER NOT NULL,
        score               REAL NOT NULL,
        repair_rate         REAL,
        tokens_per_second   REAL,
        latency_ms          INTEGER NOT NULL,
        prompt_tokens       INTEGER,
        steps               INTEGER NOT NULL,
        trace_id            TEXT
    );
    CREATE INDEX idx_lab_trials_experiment ON lab_trials(experiment_id);
    "#,
    // v14: compact token probabilities on assistant messages
    r#"
    ALTER TABLE messages ADD COLUMN tokens TEXT;
    "#,
    // v15: reproducibility, experiment cards, probe packs, and prediction guesses.
    // New columns are nullable, so rows from earlier versions read back as unknown.
    r#"
    ALTER TABLE probe_results ADD COLUMN repro TEXT;
    ALTER TABLE probe_results ADD COLUMN ttft_ns INTEGER;
    ALTER TABLE probe_results ADD COLUMN vram_bytes INTEGER;
    ALTER TABLE bakeoff_runs ADD COLUMN repro TEXT;
    ALTER TABLE lab_experiments ADD COLUMN repro TEXT;
    CREATE TABLE experiment_cards (
        id          TEXT PRIMARY KEY,
        kind        TEXT NOT NULL,
        title       TEXT NOT NULL,
        body        TEXT NOT NULL,
        created_at  TEXT NOT NULL
    );
    CREATE TABLE probe_pack_state (
        id          TEXT PRIMARY KEY,
        enabled     INTEGER NOT NULL,
        git_url     TEXT,
        updated_at  TEXT NOT NULL
    );
    CREATE TABLE predictions (
        id          TEXT PRIMARY KEY,
        session_id  TEXT,
        kind        TEXT NOT NULL,
        probe_id    TEXT NOT NULL,
        guess       TEXT NOT NULL,
        correct     INTEGER,
        detail      TEXT,
        created_at  TEXT NOT NULL
    );
    CREATE INDEX idx_predictions_kind ON predictions(kind, created_at);
    "#,
    // v16: model lineage and recall-map history. New tables only, so older rows stay readable.
    r#"
    CREATE TABLE lineage_edges (
        child_id    TEXT NOT NULL,
        parent_id   TEXT NOT NULL,
        relation    TEXT NOT NULL,
        citation    TEXT NOT NULL,
        inferred    INTEGER NOT NULL,
        fetched_at  TEXT NOT NULL,
        PRIMARY KEY (child_id, parent_id, relation)
    );
    CREATE INDEX idx_lineage_parent ON lineage_edges(parent_id);
    CREATE TABLE recall_runs (
        id          TEXT PRIMARY KEY,
        model       TEXT NOT NULL,
        body        TEXT NOT NULL,
        created_at  TEXT NOT NULL
    );
    CREATE INDEX idx_recall_runs_model ON recall_runs(model, created_at);
    "#,
    // v17: local lesson progress. The body is a JSON document, not a script.
    r#"
    CREATE TABLE lesson_progress (
        lesson_id   TEXT PRIMARY KEY,
        body        TEXT NOT NULL,
        updated_at  TEXT NOT NULL
    );
    "#,
    // v18: plan mode. Off by default on profiles; chats inherit unless overridden.
    r#"
    ALTER TABLE profiles ADD COLUMN plan_first INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE conversations ADD COLUMN plan_first INTEGER;
    "#,
    // v19: images on user messages, as a JSON array of base64 strings.
    r#"
    ALTER TABLE messages ADD COLUMN images TEXT;
    "#,
    // v20: the git commit made when a changeset was applied, or why it failed.
    r#"
    ALTER TABLE changesets ADD COLUMN commit_sha TEXT;
    ALTER TABLE changesets ADD COLUMN commit_error TEXT;
    "#,
    // v21: Goal mode. The body is a JSON document (goal::Goal), not a script.
    r#"
    CREATE TABLE goals (
        id               TEXT PRIMARY KEY,
        conversation_id  TEXT NOT NULL,
        body             TEXT NOT NULL,
        created_at       TEXT NOT NULL,
        updated_at       TEXT NOT NULL
    );
    CREATE INDEX idx_goals_conversation ON goals(conversation_id, created_at);
    "#,
    // v22: folders a chat may use besides its own (folders.rs).
    r#"
    CREATE TABLE chat_folders (
        conversation_id  TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
        path             TEXT NOT NULL,
        created_at       TEXT NOT NULL,
        PRIMARY KEY (conversation_id, path)
    );
    "#,
    // v23: versions of a turn (branches.rs). A message with a branch_id is a
    // stored version, hidden from the chat until it is switched back in.
    r#"
    CREATE TABLE message_branches (
        id               TEXT PRIMARY KEY,
        conversation_id  TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
        anchor_id        TEXT NOT NULL,
        created_at       TEXT NOT NULL
    );
    CREATE INDEX idx_branches_conversation ON message_branches(conversation_id, anchor_id);
    ALTER TABLE messages ADD COLUMN branch_id TEXT;
    CREATE INDEX idx_messages_branch ON messages(branch_id);
    "#,
    // v24: pin and archive chats, where a chat's title came from, and a
    // full-text index over what people and models wrote (search.rs).
    r#"
    ALTER TABLE conversations ADD COLUMN pinned_at TEXT;
    ALTER TABLE conversations ADD COLUMN archived_at TEXT;
    ALTER TABLE conversations ADD COLUMN title_source TEXT;
    CREATE VIRTUAL TABLE messages_fts USING fts5(
        content,
        conversation_id UNINDEXED,
        message_id UNINDEXED,
        tokenize = 'unicode61 remove_diacritics 2'
    );
    INSERT INTO messages_fts (content, conversation_id, message_id)
        SELECT content, conversation_id, id FROM messages
        WHERE role IN ('user', 'assistant') AND content <> '';
    CREATE TRIGGER messages_fts_insert AFTER INSERT ON messages
        WHEN new.role IN ('user', 'assistant') AND new.content <> ''
    BEGIN
        INSERT INTO messages_fts (content, conversation_id, message_id)
        VALUES (new.content, new.conversation_id, new.id);
    END;
    CREATE TRIGGER messages_fts_delete AFTER DELETE ON messages
    BEGIN
        DELETE FROM messages_fts WHERE message_id = old.id;
    END;
    CREATE TRIGGER messages_fts_update AFTER UPDATE OF content ON messages
    BEGIN
        DELETE FROM messages_fts WHERE message_id = old.id;
        INSERT INTO messages_fts (content, conversation_id, message_id)
        SELECT new.content, new.conversation_id, new.id
        WHERE new.role IN ('user', 'assistant') AND new.content <> '';
    END;
    "#,
    // v25: files attached to a user message (attach.rs), as a JSON array
    // of {name, kind, size, text, pages, truncated}.
    "ALTER TABLE messages ADD COLUMN attachments TEXT;",
    // v26: projects (projects.rs). A project groups chats and gives them a
    // folder, instructions and files; deleting one leaves its chats outside.
    r#"
    CREATE TABLE projects (
        id            TEXT PRIMARY KEY,
        name          TEXT NOT NULL,
        instructions  TEXT NOT NULL DEFAULT '',
        workspace     TEXT,
        model         TEXT,
        files         TEXT NOT NULL DEFAULT '[]',
        created_at    TEXT NOT NULL,
        updated_at    TEXT NOT NULL
    );
    ALTER TABLE conversations ADD COLUMN project_id TEXT REFERENCES projects(id) ON DELETE SET NULL;
    CREATE INDEX idx_conversations_project ON conversations(project_id);
    "#,
    // v27: an assistant's icon, and memories
    // (memory.rs). A memory outlives the chat it came from.
    r#"
    ALTER TABLE profiles ADD COLUMN icon TEXT;
    CREATE TABLE memories (
        id               TEXT PRIMARY KEY,
        text             TEXT NOT NULL,
        conversation_id  TEXT,
        created_at       TEXT NOT NULL,
        updated_at       TEXT NOT NULL
    );
    "#,
    // v28: Sleep mode (night.rs). A night reviews recent chats while the
    // person is away; what it learns is filed in project wikis or waits in
    // Morning review as memory proposals.
    r#"
    CREATE TABLE sleep_nights (
        id          TEXT PRIMARY KEY,
        started_at  TEXT NOT NULL,
        ended_at    TEXT,
        trigger     TEXT NOT NULL,
        status      TEXT NOT NULL,
        model       TEXT NOT NULL,
        since       TEXT,
        summary     TEXT NOT NULL DEFAULT '',
        error       TEXT,
        stages      TEXT NOT NULL DEFAULT '[]',
        report      TEXT,
        seen_at     TEXT
    );
    CREATE TABLE sleep_proposals (
        id          TEXT PRIMARY KEY,
        night_id    TEXT NOT NULL REFERENCES sleep_nights(id) ON DELETE CASCADE,
        target      TEXT NOT NULL,
        op          TEXT NOT NULL,
        project_id  TEXT,
        payload     TEXT NOT NULL,
        status      TEXT NOT NULL,
        decided_at  TEXT,
        created_at  TEXT NOT NULL
    );
    CREATE INDEX idx_sleep_proposals_night ON sleep_proposals(night_id);
    CREATE TABLE sleep_wiki_writes (
        night_id    TEXT NOT NULL REFERENCES sleep_nights(id) ON DELETE CASCADE,
        project_id  TEXT NOT NULL,
        path        TEXT NOT NULL,
        hash        TEXT NOT NULL,
        existed     INTEGER NOT NULL,
        undone_at   TEXT,
        PRIMARY KEY (night_id, project_id, path)
    );
    "#,
    // v29: Sleep reads only what's new (per-chat progress) and keeps what it
    // learned as a graph of facts tied to their sources and files.
    r#"
    CREATE TABLE sleep_chats (
        chat_id         TEXT PRIMARY KEY,
        last_message_id TEXT NOT NULL,
        prefix_hash     TEXT NOT NULL,
        summary         TEXT NOT NULL DEFAULT '',
        digested_at     TEXT NOT NULL
    );
    CREATE TABLE sleep_facts (
        id            TEXT PRIMARY KEY,
        project_id    TEXT NOT NULL DEFAULT '',
        page          TEXT,
        title         TEXT,
        kind          TEXT NOT NULL DEFAULT 'fact',
        text          TEXT NOT NULL,
        confidence    REAL NOT NULL DEFAULT 0.7,
        first_seen    TEXT NOT NULL,
        last_seen     TEXT NOT NULL,
        seen_count    INTEGER NOT NULL DEFAULT 1,
        status        TEXT NOT NULL DEFAULT 'active',
        superseded_by TEXT,
        reason        TEXT,
        sources       TEXT NOT NULL DEFAULT '[]',
        chats         TEXT NOT NULL DEFAULT '[]',
        files         TEXT NOT NULL DEFAULT '[]',
        checked_at    TEXT,
        night_id      TEXT,
        filed         INTEGER NOT NULL DEFAULT 0,
        embedding     BLOB,
        embed_model   TEXT
    );
    CREATE INDEX idx_sleep_facts_project ON sleep_facts(project_id, status);
    "#,
    // v30: usage per model step (usage.rs), so a project can show what its
    // chats cost in model time and tokens. No foreign key: a row outlives a
    // deleted chat so totals don't jump.
    r#"
    CREATE TABLE usage (
        id              INTEGER PRIMARY KEY AUTOINCREMENT,
        conversation_id TEXT NOT NULL,
        model           TEXT NOT NULL,
        prompt_tokens   INTEGER,
        output_tokens   INTEGER,
        model_ms        INTEGER,
        wall_ms         INTEGER NOT NULL,
        created_at      TEXT NOT NULL
    );
    CREATE INDEX idx_usage_conversation ON usage(conversation_id, created_at);
    "#,
    // v31: a project's goal, and the first steps suggested for it
    // (starters.rs) as a JSON array of {title, brief}.
    r#"
    ALTER TABLE projects ADD COLUMN goal TEXT NOT NULL DEFAULT '';
    ALTER TABLE projects ADD COLUMN starters TEXT NOT NULL DEFAULT '[]';
    "#,
    // v32: threads (threads.rs). A thread is a project chat with a state;
    // plain chats keep thread_state NULL.
    r#"
    ALTER TABLE conversations ADD COLUMN thread_state TEXT;
    ALTER TABLE conversations ADD COLUMN thread_brief TEXT;
    ALTER TABLE conversations ADD COLUMN thread_report TEXT;
    ALTER TABLE conversations ADD COLUMN thread_branch TEXT;
    ALTER TABLE conversations ADD COLUMN thread_base TEXT;
    ALTER TABLE conversations ADD COLUMN thread_root TEXT;
    ALTER TABLE conversations ADD COLUMN queue_pos INTEGER;
    "#,
    // v33: the project chat (desk.rs): working-style dials and the
    // coordinator's model on the project, and the chat's own messages, kept
    // apart from conversations so it never shows up as a chat.
    r#"
    ALTER TABLE projects ADD COLUMN style TEXT;
    ALTER TABLE projects ADD COLUMN coordinator_model TEXT;
    CREATE TABLE desk_messages (
        id TEXT PRIMARY KEY,
        project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        role TEXT NOT NULL,
        text TEXT NOT NULL,
        actions TEXT NOT NULL DEFAULT '[]',
        thread_id TEXT,
        created_at TEXT NOT NULL
    );
    CREATE INDEX desk_messages_project ON desk_messages(project_id, created_at);
    "#,
    // v34: a project's self-improvement charter (charter.rs): the honing
    // interview, the draft and its approval, as one JSON document.
    r#"
    CREATE TABLE ratchets (
        project_id TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
        state TEXT NOT NULL,
        data TEXT NOT NULL,
        updated_at TEXT NOT NULL
    );
    "#,
    // v35: cached bench runs for the fitness harness (fitness.rs), keyed by
    // what decides a result: binary, model build, tasks, tier and repeat.
    r#"
    CREATE TABLE fitness_runs (
        key TEXT PRIMARY KEY,
        binary_hash TEXT NOT NULL,
        model TEXT NOT NULL,
        tier INTEGER NOT NULL,
        repeat INTEGER NOT NULL,
        rows TEXT NOT NULL,
        created_at TEXT NOT NULL
    );
    "#,
    // v36: the self-improvement backlog (ratchet_backlog.rs). `dedupe` names
    // what an item is about, so collecting again updates it.
    r#"
    CREATE TABLE ratchet_items (
        id TEXT PRIMARY KEY,
        project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        dedupe TEXT NOT NULL,
        state TEXT NOT NULL,
        rank REAL NOT NULL,
        data TEXT NOT NULL,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        UNIQUE (project_id, dedupe)
    );
    CREATE INDEX idx_ratchet_items_project ON ratchet_items(project_id, state, rank);
    "#,
    // v37: self-improvement cycles (ratchet.rs), and which fitness runs used
    // a settings overlay, so the backlog reads only plain baseline runs.
    r#"
    CREATE TABLE ratchet_cycles (
        id TEXT PRIMARY KEY,
        project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        item_id TEXT,
        status TEXT NOT NULL,
        data TEXT NOT NULL,
        started_at TEXT NOT NULL,
        finished_at TEXT
    );
    CREATE INDEX idx_ratchet_cycles_project ON ratchet_cycles(project_id, started_at);
    ALTER TABLE fitness_runs ADD COLUMN settings TEXT;
    "#,
    // v38: evidence-backed cross-project hypotheses from nightly synthesis.
    r#"CREATE TABLE sleep_ideas (
        id TEXT PRIMARY KEY, night_id TEXT NOT NULL REFERENCES sleep_nights(id) ON DELETE CASCADE,
        status TEXT NOT NULL DEFAULT 'pending', dedupe TEXT NOT NULL UNIQUE,
        data TEXT NOT NULL, created_at TEXT NOT NULL
    );"#,
    // v39: one task per kept idea and destination project.
    r#"CREATE TABLE sleep_idea_tasks (
        idea_id TEXT NOT NULL REFERENCES sleep_ideas(id) ON DELETE CASCADE,
        project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        thread_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
        PRIMARY KEY (idea_id, project_id)
    );"#,
    // v40: recipe framework — manifests, resumable runs, typed artifacts, revisions.
    r#"
    CREATE TABLE recipes (
        id            TEXT PRIMARY KEY,
        version       TEXT NOT NULL,
        source        TEXT NOT NULL,
        folder_path   TEXT NOT NULL,
        manifest_json TEXT NOT NULL,
        enabled       INTEGER NOT NULL DEFAULT 1,
        installed_at  TEXT NOT NULL,
        updated_at    TEXT NOT NULL
    );
    CREATE TABLE recipe_runs (
        id              TEXT PRIMARY KEY,
        recipe_id       TEXT NOT NULL REFERENCES recipes(id) ON DELETE CASCADE,
        conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
        title           TEXT NOT NULL,
        mode            TEXT NOT NULL DEFAULT 'full',
        current_stage   TEXT NOT NULL,
        status          TEXT NOT NULL DEFAULT 'in_progress',
        params_json     TEXT NOT NULL DEFAULT '{}',
        exclude_sleep   INTEGER NOT NULL DEFAULT 1,
        exclude_global_memory INTEGER NOT NULL DEFAULT 1,
        created_at      TEXT NOT NULL,
        updated_at      TEXT NOT NULL
    );
    CREATE INDEX idx_recipe_runs_recipe ON recipe_runs(recipe_id, updated_at);
    CREATE INDEX idx_recipe_runs_conv ON recipe_runs(conversation_id);
    CREATE TABLE recipe_stage_artifacts (
        id           TEXT PRIMARY KEY,
        run_id       TEXT NOT NULL REFERENCES recipe_runs(id) ON DELETE CASCADE,
        stage_id     TEXT NOT NULL,
        artifact_key TEXT NOT NULL,
        payload_json TEXT NOT NULL,
        version      INTEGER NOT NULL DEFAULT 1,
        updated_at   TEXT NOT NULL,
        UNIQUE(run_id, stage_id, artifact_key)
    );
    CREATE TABLE recipe_revisions (
        id            TEXT PRIMARY KEY,
        run_id        TEXT NOT NULL REFERENCES recipe_runs(id) ON DELETE CASCADE,
        stage_id      TEXT NOT NULL,
        action_type   TEXT NOT NULL,
        rationale     TEXT NOT NULL,
        diff_json     TEXT NOT NULL,
        snapshot_json TEXT NOT NULL,
        created_at    TEXT NOT NULL
    );
    "#,
    // v41: settings tuned to each model (tuning.rs), and tool probes run with
    // the tools described in the prompt. Those stay out of probe_results,
    // which holds built-in tool calls only.
    r#"
    CREATE TABLE model_tuning (
        model       TEXT PRIMARY KEY,
        enabled     INTEGER NOT NULL DEFAULT 1,
        overrides   TEXT NOT NULL DEFAULT '{}',
        dials       TEXT NOT NULL,
        measured    INTEGER NOT NULL DEFAULT 0,
        source      TEXT NOT NULL,
        computed_at TEXT NOT NULL
    );
    CREATE TABLE prompt_tool_results (
        id         TEXT PRIMARY KEY,
        session_id TEXT NOT NULL,
        model      TEXT NOT NULL,
        probe_id   TEXT NOT NULL,
        passed     INTEGER NOT NULL,
        detail     TEXT NOT NULL,
        error      TEXT,
        created_at TEXT NOT NULL
    );
    CREATE INDEX idx_prompt_tool_results_model ON prompt_tool_results(model);
    "#,
    // v42: suggestions to carry on with a bigger model (handoff.rs), and what
    // came of each: waiting, accepted, declined, or passed over.
    r#"
    CREATE TABLE handoffs (
        id              TEXT PRIMARY KEY,
        conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
        cause           TEXT NOT NULL,
        from_model      TEXT NOT NULL,
        to_model        TEXT NOT NULL,
        reason          TEXT NOT NULL,
        status          TEXT NOT NULL,
        created_at      TEXT NOT NULL,
        decided_at      TEXT
    );
    CREATE INDEX idx_handoffs_conversation ON handoffs(conversation_id);
    "#,
    // v43: backlog items that belong to no project: suggestions about a model's
    // settings (ratchet_learning.rs). SQLite can't drop a NOT NULL in place, so
    // the table is copied, all or nothing.
    r#"
    BEGIN;
    CREATE TABLE ratchet_items_new (
        id TEXT PRIMARY KEY,
        project_id TEXT REFERENCES projects(id) ON DELETE CASCADE,
        dedupe TEXT NOT NULL,
        state TEXT NOT NULL,
        rank REAL NOT NULL,
        data TEXT NOT NULL,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        UNIQUE (project_id, dedupe)
    );
    INSERT INTO ratchet_items_new
        SELECT id, project_id, dedupe, state, rank, data, created_at, updated_at FROM ratchet_items;
    DROP TABLE ratchet_items;
    ALTER TABLE ratchet_items_new RENAME TO ratchet_items;
    CREATE INDEX idx_ratchet_items_project ON ratchet_items(project_id, state, rank);
    CREATE UNIQUE INDEX idx_ratchet_items_everywhere ON ratchet_items(dedupe) WHERE project_id IS NULL;
    COMMIT;
    "#,
    // v44: calls Pip wrote down (listen/meeting.rs). A call is a chat with a
    // transcript beside it, and goes when the chat goes.
    r#"
    CREATE TABLE meetings (
        conversation_id TEXT PRIMARY KEY REFERENCES conversations(id) ON DELETE CASCADE,
        app             TEXT NOT NULL,
        live            INTEGER NOT NULL,
        started_at      TEXT NOT NULL,
        seconds         REAL NOT NULL DEFAULT 0
    );
    CREATE TABLE meeting_lines (
        id              INTEGER PRIMARY KEY,
        conversation_id TEXT NOT NULL REFERENCES meetings(conversation_id) ON DELETE CASCADE,
        who             TEXT NOT NULL,
        start           REAL NOT NULL,
        end             REAL NOT NULL,
        text            TEXT NOT NULL
    );
    CREATE INDEX idx_meeting_lines ON meeting_lines(conversation_id, start);
    "#,
    // v45: assistants you can recognise (a line about them, a bird, a greeting),
    // and who wrote each reply. The name is kept so an old reply still says it
    // after the assistant is renamed or deleted.
    r#"
    ALTER TABLE profiles ADD COLUMN tagline TEXT;
    ALTER TABLE profiles ADD COLUMN look TEXT;
    ALTER TABLE profiles ADD COLUMN greeting TEXT;
    ALTER TABLE messages ADD COLUMN speaker_id TEXT;
    ALTER TABLE messages ADD COLUMN speaker_name TEXT;
    "#,
    // v46: who said what on a call. Voices on the other side have numbers,
    // and names once the person gives them.
    r#"
    ALTER TABLE meeting_lines ADD COLUMN speaker INTEGER;
    CREATE TABLE meeting_names (
        conversation_id TEXT NOT NULL REFERENCES meetings(conversation_id) ON DELETE CASCADE,
        speaker         INTEGER NOT NULL,
        name            TEXT NOT NULL,
        PRIMARY KEY (conversation_id, speaker)
    );
    "#,
    // v47: how an assistant sounds: a few tone words, and something it would say.
    r#"
    ALTER TABLE profiles ADD COLUMN tone TEXT;
    ALTER TABLE profiles ADD COLUMN sample TEXT;
    "#,
    // v48: the job kit an assistant's models are tested on.
    r#"
    ALTER TABLE profiles ADD COLUMN kit TEXT;
    "#,
    // v49: chats and projects brought in from a ChatGPT or Claude export.
    // import_id is the id from that export, so importing the same file twice
    // leaves one copy.
    r#"
    ALTER TABLE conversations ADD COLUMN import_source TEXT;
    ALTER TABLE conversations ADD COLUMN import_id TEXT;
    CREATE UNIQUE INDEX idx_conversations_import
        ON conversations(import_source, import_id)
        WHERE import_id IS NOT NULL AND import_source IS NOT NULL;
    ALTER TABLE projects ADD COLUMN import_source TEXT;
    ALTER TABLE projects ADD COLUMN import_id TEXT;
    CREATE UNIQUE INDEX idx_projects_import
        ON projects(import_source, import_id)
        WHERE import_id IS NOT NULL AND import_source IS NOT NULL;
    "#,
    // v50: Auto (auto.rs). How long each step loaded, read and wrote; whether
    // Pip picks a chat's model, beside the real model it last used; and each
    // choice with its reasons. `watch` rows are what Auto would have picked in
    // a chat where a person chose. None of them hold any of the message.
    r#"
    ALTER TABLE usage ADD COLUMN load_ms INTEGER;
    ALTER TABLE usage ADD COLUMN prompt_ms INTEGER;
    ALTER TABLE usage ADD COLUMN output_ms INTEGER;
    CREATE INDEX idx_usage_model ON usage(model, id);
    ALTER TABLE conversations ADD COLUMN auto_model INTEGER NOT NULL DEFAULT 0;
    CREATE TABLE auto_choices (
        id              TEXT PRIMARY KEY,
        conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
        message_id      TEXT,
        mode            TEXT NOT NULL,
        picked          TEXT NOT NULL,
        used            TEXT NOT NULL,
        reason          TEXT NOT NULL,
        choice          TEXT NOT NULL,
        created_at      TEXT NOT NULL
    );
    CREATE INDEX idx_auto_choices_conversation ON auto_choices(conversation_id, created_at);
    "#,
    // v51: visible memory and context (memory.rs, seen.rs). Memories can be
    // pinned and scoped to a project; each assistant answer keeps a compact
    // record of what went into the prompt.
    r#"
    ALTER TABLE memories ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE memories ADD COLUMN project_id TEXT;
    ALTER TABLE memories ADD COLUMN last_used_at TEXT;
    ALTER TABLE memories ADD COLUMN source_kind TEXT NOT NULL DEFAULT 'person';
    ALTER TABLE memories ADD COLUMN source_id TEXT;
    UPDATE memories SET source_kind = 'chat', source_id = conversation_id
        WHERE conversation_id IS NOT NULL AND conversation_id <> 'sleep';
    UPDATE memories SET source_kind = 'dream', source_id = conversation_id
        WHERE conversation_id = 'sleep';
    CREATE TABLE chat_omits (
        conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
        kind            TEXT NOT NULL,
        ref             TEXT NOT NULL,
        PRIMARY KEY (conversation_id, kind, ref)
    );
    CREATE TABLE context_records (
        id               TEXT PRIMARY KEY,
        conversation_id  TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
        message_id       TEXT NOT NULL UNIQUE REFERENCES messages(id) ON DELETE CASCADE,
        window           INTEGER NOT NULL,
        used             INTEGER NOT NULL,
        truncated        INTEGER NOT NULL DEFAULT 0,
        compacted        INTEGER NOT NULL DEFAULT 0,
        parts            TEXT NOT NULL,
        created_at       TEXT NOT NULL
    );
    CREATE INDEX idx_context_records_conversation ON context_records(conversation_id, created_at);
    "#,
    // v52: activity history (activity_log.rs). Live jobs still come from
    // activity.rs; this table keeps what finished, what a quit interrupted,
    // and which finished items the person has already seen or cleared.
    r#"
    CREATE TABLE activity_log (
        id          TEXT PRIMARY KEY,
        kind        TEXT NOT NULL,
        title       TEXT NOT NULL,
        detail      TEXT NOT NULL DEFAULT '',
        model       TEXT,
        project_id  TEXT,
        chat_id     TEXT,
        started_at  INTEGER NOT NULL,
        ended_at    INTEGER,
        state       TEXT NOT NULL,
        outcome     TEXT,
        summary     TEXT NOT NULL DEFAULT '',
        reason      TEXT NOT NULL DEFAULT '',
        can_retry   INTEGER NOT NULL DEFAULT 0,
        seen        INTEGER NOT NULL DEFAULT 0,
        cleared     INTEGER NOT NULL DEFAULT 0,
        terminal    INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX idx_activity_log_ended ON activity_log(ended_at DESC);
    CREATE INDEX idx_activity_log_open ON activity_log(state, cleared);
    "#,
    // v53: work assistants do on a schedule (jobs.rs), each run of it, and the
    // email a run looked at, so it isn't judged twice and can be put back.
    r#"
    CREATE TABLE assistant_jobs (
        id          TEXT PRIMARY KEY,
        profile_id  TEXT NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
        kind        TEXT NOT NULL,
        task        TEXT NOT NULL,
        days        TEXT NOT NULL,
        times       TEXT NOT NULL,
        model       TEXT,
        enabled     INTEGER NOT NULL DEFAULT 1,
        handled_at  TEXT NOT NULL,
        created_at  TEXT NOT NULL
    );
    CREATE TABLE assistant_runs (
        id          TEXT PRIMARY KEY,
        job_id      TEXT NOT NULL REFERENCES assistant_jobs(id) ON DELETE CASCADE,
        started_at  TEXT NOT NULL,
        ended_at    TEXT,
        state       TEXT NOT NULL,
        summary     TEXT NOT NULL DEFAULT '',
        chat_id     TEXT REFERENCES conversations(id) ON DELETE SET NULL,
        trial       INTEGER NOT NULL DEFAULT 0,
        looked      INTEGER NOT NULL DEFAULT 0,
        label_id    TEXT
    );
    CREATE INDEX idx_assistant_runs_job ON assistant_runs(job_id, started_at DESC);
    CREATE TABLE assistant_run_mail (
        run_id      TEXT NOT NULL REFERENCES assistant_runs(id) ON DELETE CASCADE,
        job_id      TEXT NOT NULL,
        thread_id   TEXT NOT NULL,
        mark        TEXT NOT NULL,
        sender      TEXT NOT NULL,
        address     TEXT NOT NULL,
        subject     TEXT NOT NULL,
        why         TEXT NOT NULL DEFAULT '',
        state       TEXT NOT NULL
    );
    CREATE INDEX idx_assistant_run_mail_run ON assistant_run_mail(run_id);
    CREATE INDEX idx_assistant_run_mail_seen ON assistant_run_mail(job_id, thread_id);
    CREATE INDEX idx_assistant_run_mail_back ON assistant_run_mail(address, state);
    "#,
    // v54: emails a chat took out of the inbox (connect/gmail.rs), so that Undo
    // can bring back exactly those. Gmail's ids only, nothing they say.
    r#"
    CREATE TABLE mail_moves (
        id              TEXT PRIMARY KEY,
        conversation_id TEXT REFERENCES conversations(id) ON DELETE SET NULL,
        moved_at        TEXT NOT NULL,
        emails          INTEGER NOT NULL,
        label_id        TEXT,
        messages        TEXT NOT NULL,
        labelled        TEXT NOT NULL,
        state           TEXT NOT NULL
    );
    "#,
    // v55: a full-text index over what was said in calls (listen/library.rs).
    // The words stay in meeting_lines; the index only points at them.
    r#"
    CREATE VIRTUAL TABLE meeting_lines_fts USING fts5(
        text,
        content = 'meeting_lines',
        content_rowid = 'id',
        tokenize = 'unicode61 remove_diacritics 2'
    );
    INSERT INTO meeting_lines_fts (meeting_lines_fts) VALUES ('rebuild');
    CREATE TRIGGER meeting_lines_fts_insert AFTER INSERT ON meeting_lines
    BEGIN
        INSERT INTO meeting_lines_fts (rowid, text) VALUES (new.id, new.text);
    END;
    CREATE TRIGGER meeting_lines_fts_delete AFTER DELETE ON meeting_lines
    BEGIN
        INSERT INTO meeting_lines_fts (meeting_lines_fts, rowid, text) VALUES ('delete', old.id, old.text);
    END;
    CREATE TRIGGER meeting_lines_fts_update AFTER UPDATE OF text ON meeting_lines
    BEGIN
        INSERT INTO meeting_lines_fts (meeting_lines_fts, rowid, text) VALUES ('delete', old.id, old.text);
        INSERT INTO meeting_lines_fts (rowid, text) VALUES (new.id, new.text);
    END;
    "#,
    // v56: a call's notes, how far the writing is, and an index over them
    // (listen/notes.rs). `parts` holds what was read of a long call so far.
    r#"
    CREATE TABLE meeting_notes (
        conversation_id TEXT PRIMARY KEY REFERENCES meetings(conversation_id) ON DELETE CASCADE,
        state           TEXT NOT NULL,
        problem         TEXT,
        model           TEXT,
        anywhere        INTEGER NOT NULL DEFAULT 0,
        parts           TEXT NOT NULL DEFAULT '[]',
        parts_done      INTEGER NOT NULL DEFAULT 0,
        parts_total     INTEGER NOT NULL DEFAULT 0,
        edited          INTEGER NOT NULL DEFAULT 0,
        asked_at        TEXT NOT NULL,
        written_at      TEXT
    );
    CREATE TABLE meeting_items (
        id              INTEGER PRIMARY KEY,
        conversation_id TEXT NOT NULL REFERENCES meeting_notes(conversation_id) ON DELETE CASCADE,
        kind            TEXT NOT NULL,
        text            TEXT NOT NULL,
        owner           TEXT,
        due             TEXT,
        at              REAL,
        done            INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX idx_meeting_items ON meeting_items(conversation_id, id);
    CREATE VIRTUAL TABLE meeting_items_fts USING fts5(
        text,
        owner,
        content = 'meeting_items',
        content_rowid = 'id',
        tokenize = 'unicode61 remove_diacritics 2'
    );
    CREATE TRIGGER meeting_items_fts_insert AFTER INSERT ON meeting_items
    BEGIN
        INSERT INTO meeting_items_fts (rowid, text, owner) VALUES (new.id, new.text, new.owner);
    END;
    CREATE TRIGGER meeting_items_fts_delete AFTER DELETE ON meeting_items
    BEGIN
        INSERT INTO meeting_items_fts (meeting_items_fts, rowid, text, owner) VALUES ('delete', old.id, old.text, old.owner);
    END;
    CREATE TRIGGER meeting_items_fts_update AFTER UPDATE OF text, owner ON meeting_items
    BEGIN
        INSERT INTO meeting_items_fts (meeting_items_fts, rowid, text, owner) VALUES ('delete', old.id, old.text, old.owner);
        INSERT INTO meeting_items_fts (rowid, text, owner) VALUES (new.id, new.text, new.owner);
    END;
    "#,
    // v57: what each file looked like when the turn was done with it, so that
    // "Revert this turn" can tell when it has changed since.
    "ALTER TABLE checkpoints ADD COLUMN after_hash TEXT;",
    // v58: physical model requests are separate from logical harness steps.
    // Historical request counts remain unknown rather than guessed.
    "ALTER TABLE usage ADD COLUMN model_requests INTEGER;
     ALTER TABLE usage ADD COLUMN logical_step_id TEXT;",
    // v59: chats a companion began, so another app can list and reopen them.
    // Older chats stay unmarked: there is no reliable way to tell a companion
    // chat from one begun in the app.
    "CREATE TABLE companion_chats (
        conversation_id TEXT PRIMARY KEY REFERENCES conversations(id) ON DELETE CASCADE
    );",
    // v60: when a job began to wait for the person, so Roost can put the
    // longest wait first (roost.rs). Empty while it isn't waiting.
    "ALTER TABLE activity_log ADD COLUMN waiting_since INTEGER;",
    // v61: work that other tools on this Mac did (roost/outside.rs), a row for
    // each stretch from start to end. What a tool asked is never kept here.
    r#"
    CREATE TABLE outside_work (
        id          TEXT PRIMARY KEY,
        source      TEXT NOT NULL,
        app         TEXT NOT NULL,
        session     TEXT NOT NULL,
        folder      TEXT NOT NULL,
        title       TEXT NOT NULL,
        asks        TEXT NOT NULL DEFAULT '',
        stage       TEXT NOT NULL,
        started_at  INTEGER NOT NULL,
        since       INTEGER,
        seen_at     INTEGER NOT NULL,
        ended_at    INTEGER
    );
    CREATE INDEX idx_outside_work_open ON outside_work(source, session, ended_at);
    CREATE INDEX idx_outside_work_ended ON outside_work(ended_at);
    "#,
    // v62: the cards on Roost's board that the person wants next
    // (roost/board.rs). The card's id is `owner/name#12`, and nothing else from
    // GitHub is kept.
    "CREATE TABLE board_ready (card TEXT PRIMARY KEY, at INTEGER NOT NULL);",
    // v63: which assistants the person wants on a card, or on every card of a
    // column when `card` is empty. `job` is `build` or `check`, and `who` a JSON
    // list of their keys.
    "CREATE TABLE board_crew (
        card TEXT NOT NULL,
        job  TEXT NOT NULL,
        who  TEXT NOT NULL,
        PRIMARY KEY (card, job)
    );",
    // v64: checking became two jobs, `test` and `review`. Whoever was chosen to
    // check does both until the person says otherwise.
    "INSERT INTO board_crew (card, job, who) SELECT card, 'review', who FROM board_crew WHERE job = 'check';
     UPDATE board_crew SET job = 'test' WHERE job = 'check';",
    // v65: cards the person writes in Roost (roost/own.rs). A number is never
    // used twice, since branches are named after it.
    "CREATE TABLE board_cards (
        number     INTEGER PRIMARY KEY AUTOINCREMENT,
        title      TEXT NOT NULL,
        note       TEXT NOT NULL DEFAULT '',
        project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
        since      INTEGER NOT NULL,
        done_at    INTEGER
    );",
    // v66: the last session of Claude Code that Roost started for a card, and
    // the copy it works in (roost/start.rs). Without a session, it never ran.
    "CREATE TABLE board_starts (
        card    TEXT PRIMARY KEY,
        session TEXT NOT NULL,
        folder  TEXT NOT NULL,
        branch  TEXT NOT NULL,
        at      INTEGER NOT NULL,
        stopped INTEGER NOT NULL DEFAULT 0
    );",
    // v67: a card can have a start for each job, and for testing and reviewing
    // one for each commit. So a start is known by its copy.
    "CREATE TABLE board_starts_by_copy (
        folder  TEXT PRIMARY KEY,
        card    TEXT NOT NULL,
        job     TEXT NOT NULL,
        commit_id TEXT NOT NULL DEFAULT '',
        session TEXT NOT NULL,
        branch  TEXT NOT NULL,
        at      INTEGER NOT NULL,
        stopped INTEGER NOT NULL DEFAULT 0
    );
    INSERT INTO board_starts_by_copy (folder, card, job, session, branch, at, stopped)
        SELECT folder, card, 'build', session, branch, at, stopped FROM board_starts;
    DROP TABLE board_starts;
    ALTER TABLE board_starts_by_copy RENAME TO board_starts;",
    // v68: Codex can be started too. Every start before was Claude Code's.
    "ALTER TABLE board_starts ADD COLUMN tool TEXT NOT NULL DEFAULT 'claude-code';",
    // v69: durable Roost identities, revisions and retained execution history.
    include_str!("roost/store.sql"),
    // v70: a pointer to each "Always allow" rule Roost added to Claude Code's
    // own settings (roost/answer.rs). The rule itself lives there, not here;
    // this is only what the Connections list shows and Remove acts on.
    "CREATE TABLE roost_always_allow (
        id      TEXT PRIMARY KEY,
        command TEXT NOT NULL,
        scope   TEXT NOT NULL,
        project TEXT NOT NULL DEFAULT '',
        path    TEXT NOT NULL,
        at      INTEGER NOT NULL
    );",
];

pub fn open(path: &Path) -> AppResult<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
    migrate(&conn)?;
    Ok(conn)
}

#[cfg(test)]
pub fn open_in_memory() -> AppResult<Connection> {
    // Hundreds of tests want an empty database. Running every migration is
    // most of the work, so it is done once and copied.
    static EMPTY: std::sync::OnceLock<std::sync::Mutex<Connection>> = std::sync::OnceLock::new();
    let empty = EMPTY.get_or_init(|| {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        migrate(&conn).unwrap();
        std::sync::Mutex::new(conn)
    });
    let mut conn = Connection::open_in_memory()?;
    rusqlite::backup::Backup::new(&empty.lock().unwrap(), &mut conn)?.run_to_completion(
        i32::MAX,
        std::time::Duration::ZERO,
        None,
    )?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    Ok(conn)
}

pub(crate) fn migrate(conn: &Connection) -> AppResult<()> {
    apply_migrations(conn, MIGRATIONS.len())
}

fn apply_migrations(conn: &Connection, target: usize) -> AppResult<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    for (i, sql) in MIGRATIONS
        .iter()
        .enumerate()
        .take(target)
        .skip(version as usize)
    {
        // Older migrations include their own transactions. From v69 onward,
        // schema/data and the version marker commit together or roll back.
        if i >= 68 {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", (i + 1) as i64)?;
            tx.commit()?;
        } else {
            conn.execute_batch(sql)?;
            conn.execute_batch(&format!("PRAGMA user_version = {}", i + 1))?;
        }
    }
    Ok(())
}

/// Applies only the first `version` migrations. Tests use this to build an old file.
#[cfg(test)]
pub fn migrate_to(conn: &Connection, version: usize) -> AppResult<()> {
    apply_migrations(conn, version)
}

pub(crate) fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub id: String,
    pub title: String,
    /// When the chat was pinned to the top of the sidebar.
    #[serde(default)]
    pub pinned_at: Option<String>,
    /// When the chat was archived out of the main list.
    #[serde(default)]
    pub archived_at: Option<String>,
    pub model: Option<String>,
    /// Pip picks the model for each message. `model` is the one it last used.
    #[serde(default)]
    pub auto_model: bool,
    pub workspace: Option<String>,
    pub profile_id: Option<String>,
    /// Chats created together by Compare share this id.
    pub compare_group: Option<String>,
    /// `None` inherits the profile. `Some` is a per-chat override.
    pub review_edits: Option<bool>,
    /// `None` inherits the profile's plan mode. `Some` is a per-chat override.
    pub plan_first: Option<bool>,
    /// The project the chat belongs to, if any.
    #[serde(default)]
    pub project_id: Option<String>,
    /// `chatgpt` or `claude` when the chat came from an export.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import_source: Option<String>,
    /// A call was written down in this chat, so it is listed under Meetings.
    #[serde(default)]
    pub meeting: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub conversation_id: String,
    pub role: String,
    pub content: String,
    pub model: Option<String>,
    pub created_at: String,
    /// On assistant messages: the tools the model asked to call.
    pub tool_calls: Option<Vec<StoredToolCall>>,
    /// On tool messages: which call this is the result of.
    pub tool_call_id: Option<String>,
    pub tool_name: Option<String>,
    pub tool_ok: Option<bool>,
    /// `fast`, `heavy`, or absent when the chat model ran the step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// Token probabilities for an assistant reply. Absent on older messages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<crate::tokens::TokenLens>,
    /// Images the user attached, as bare base64.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub images: Option<Vec<String>>,
    /// Files the user attached, with the text read from them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<crate::attach::Attachment>>,
    /// The assistant that wrote this reply. Absent when none was picked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<Speaker>,
}

/// An assistant as it was when it wrote a reply.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Speaker {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredToolCall {
    pub id: String,
    pub name: String,
    pub arguments: serde_json::Value,
    /// Present when the model emitted a tool call whose JSON did not parse.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parse_error: Option<String>,
    /// Unified diff for `write_file` and `search_replace`, shown instead of the raw arguments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
    /// Extra context for the tool card, such as whether a shell command is sandboxed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Extra fields for agent-mode messages.
#[derive(Default)]
pub struct MessageExtras {
    pub tool_calls: Option<Vec<StoredToolCall>>,
    pub tool_call_id: Option<String>,
    pub tool_name: Option<String>,
    pub tool_ok: Option<bool>,
    pub route: Option<String>,
    pub tokens: Option<crate::tokens::TokenLens>,
    pub images: Option<Vec<String>>,
    pub attachments: Option<Vec<crate::attach::Attachment>>,
}

pub fn list_conversations(conn: &Connection) -> AppResult<Vec<Conversation>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, model, workspace, created_at, updated_at, profile_id, compare_group, review_edits, plan_first, pinned_at, archived_at, project_id, import_source, auto_model, EXISTS (SELECT 1 FROM meetings m WHERE m.conversation_id = conversations.id) FROM conversations WHERE id NOT LIKE 'kit-%' ORDER BY updated_at DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        let review: Option<i64> = r.get(8)?;
        let plan: Option<i64> = r.get(9)?;
        Ok(Conversation {
            id: r.get(0)?,
            title: r.get(1)?,
            pinned_at: r.get(10)?,
            archived_at: r.get(11)?,
            model: r.get(2)?,
            workspace: r.get(3)?,
            created_at: r.get(4)?,
            updated_at: r.get(5)?,
            profile_id: r.get(6)?,
            compare_group: r.get(7)?,
            review_edits: review.map(|n| n != 0),
            plan_first: plan.map(|n| n != 0),
            project_id: r.get(12)?,
            import_source: r.get(13)?,
            auto_model: r.get(14)?,
            meeting: r.get(15)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The chat one try of a kit job runs in. It is deleted when the try ends and
/// never listed, so a test going on beside the window doesn't show in Recents.
pub fn create_job_chat(
    conn: &Connection,
    model: &str,
    workspace: Option<&str>,
) -> AppResult<String> {
    let id = format!("kit-{}", uuid::Uuid::new_v4());
    let ts = now();
    conn.execute(
        "INSERT INTO conversations (id, title, model, workspace, created_at, updated_at) VALUES (?1, 'Kit job', ?2, ?3, ?4, ?4)",
        params![id, model, workspace, ts],
    )?;
    Ok(id)
}

/// Deletes job chats a killed test left behind. One from today may still be running.
pub fn clear_job_chats(conn: &Connection) -> AppResult<()> {
    let before = (chrono::Utc::now() - chrono::Duration::days(1)).to_rfc3339();
    let mut stmt =
        conn.prepare("SELECT id FROM conversations WHERE id LIKE 'kit-%' AND updated_at < ?1")?;
    let old = stmt
        .query_map([before], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    for id in old {
        delete_conversation(conn, &id)?;
    }
    Ok(())
}

pub fn create_conversation(
    conn: &Connection,
    model: Option<String>,
    workspace: Option<String>,
) -> AppResult<Conversation> {
    create_conversation_as(conn, uuid::Uuid::new_v4().to_string(), model, workspace)
}

/// For a chat that has an id before it is here, such as one begun on a phone.
pub fn create_conversation_as(
    conn: &Connection,
    id: String,
    model: Option<String>,
    workspace: Option<String>,
) -> AppResult<Conversation> {
    let ts = now();
    let c = Conversation {
        auto_model: false,
        id,
        title: "New chat".into(),
        pinned_at: None,
        archived_at: None,
        model,
        workspace,
        profile_id: None,
        compare_group: None,
        review_edits: None,
        plan_first: None,
        project_id: None,
        import_source: None,
        meeting: false,
        created_at: ts.clone(),
        updated_at: ts,
    };
    conn.execute(
        "INSERT INTO conversations (id, title, model, workspace, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![c.id, c.title, c.model, c.workspace, c.created_at, c.updated_at],
    )?;
    Ok(c)
}

pub fn set_compare_group(conn: &Connection, id: &str, group: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE conversations SET compare_group = ?2 WHERE id = ?1",
        params![id, group],
    )?;
    Ok(())
}

pub fn get_workspace(conn: &Connection, id: &str) -> AppResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT workspace FROM conversations WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .optional()?
        .flatten())
}

/// `None` inherits the profile's review mode. `Some` forces it on or off for this chat.
pub fn set_review_edits(conn: &Connection, id: &str, mode: Option<bool>) -> AppResult<()> {
    let stored = mode.map(|on| if on { 1 } else { 0 });
    conn.execute(
        "UPDATE conversations SET review_edits = ?2 WHERE id = ?1",
        params![id, stored],
    )?;
    Ok(())
}

pub fn review_edits(conn: &Connection, id: &str) -> AppResult<Option<bool>> {
    let stored: Option<Option<i64>> = conn
        .query_row(
            "SELECT review_edits FROM conversations WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(stored.flatten().map(|n| n != 0))
}

/// `None` inherits the profile's plan mode. `Some` forces it on or off for this chat.
pub fn set_plan_first(conn: &Connection, id: &str, mode: Option<bool>) -> AppResult<()> {
    let stored = mode.map(|on| if on { 1 } else { 0 });
    conn.execute(
        "UPDATE conversations SET plan_first = ?2 WHERE id = ?1",
        params![id, stored],
    )?;
    Ok(())
}

pub fn plan_first(conn: &Connection, id: &str) -> AppResult<Option<bool>> {
    let stored: Option<Option<i64>> = conn
        .query_row(
            "SELECT plan_first FROM conversations WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(stored.flatten().map(|n| n != 0))
}

pub fn set_workspace(conn: &Connection, id: &str, workspace: Option<&str>) -> AppResult<()> {
    conn.execute(
        "UPDATE conversations SET workspace = ?2 WHERE id = ?1",
        params![id, workspace],
    )?;
    Ok(())
}

pub fn rename_conversation(conn: &Connection, id: &str, title: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE conversations SET title = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, title, now()],
    )?;
    Ok(())
}

pub fn touch_conversation(conn: &Connection, id: &str, model: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE conversations SET model = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, model, now()],
    )?;
    Ok(())
}

/// Whether Pip picks this chat's model.
pub fn auto_model(conn: &Connection, id: &str) -> AppResult<bool> {
    Ok(conn.query_row(
        "SELECT auto_model FROM conversations WHERE id = ?1",
        params![id],
        |r| r.get(0),
    )?)
}

pub fn set_auto_model(conn: &Connection, id: &str, on: bool) -> AppResult<()> {
    conn.execute(
        "UPDATE conversations SET auto_model = ?2 WHERE id = ?1",
        params![id, on],
    )?;
    Ok(())
}

/// Moves a chat to the top of the list without changing its model.
pub fn touch_updated(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE conversations SET updated_at = ?2 WHERE id = ?1",
        params![id, now()],
    )?;
    Ok(())
}

/// A chat's title and last model, for naming a branch and crediting a commit.
pub fn conversation_title_model(
    conn: &Connection,
    id: &str,
) -> AppResult<Option<(String, String)>> {
    Ok(conn
        .query_row(
            "SELECT title, COALESCE(model, '') FROM conversations WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

pub fn conversation_exists(conn: &Connection, id: &str) -> AppResult<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM conversations WHERE id = ?1",
            params![id],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// One saved chat a companion began, for listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanionChat {
    pub id: String,
    pub title: String,
    pub assistant: Option<String>,
    pub updated: String,
}

/// Records that a companion began this chat. Safe to call twice.
pub fn mark_companion_chat(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute(
        "INSERT OR IGNORE INTO companion_chats (conversation_id) VALUES (?1)",
        params![id],
    )?;
    Ok(())
}

pub fn is_companion_chat(conn: &Connection, id: &str) -> AppResult<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM companion_chats WHERE conversation_id = ?1",
            params![id],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

pub fn companion_chat(conn: &Connection, id: &str) -> AppResult<Option<CompanionChat>> {
    Ok(conn
        .query_row(
            "SELECT c.id, c.title, c.profile_id, c.updated_at
             FROM companion_chats m
             JOIN conversations c ON c.id = m.conversation_id
             WHERE c.id = ?1",
            params![id],
            |r| {
                Ok(CompanionChat {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    assistant: r.get(2)?,
                    updated: r.get(3)?,
                })
            },
        )
        .optional()?)
}

/// Saved companion chats, newest first. `limit` is how many to return.
pub fn list_companion_chats(
    conn: &Connection,
    limit: usize,
    offset: usize,
) -> AppResult<Vec<CompanionChat>> {
    let mut stmt = conn.prepare(
        "SELECT c.id, c.title, c.profile_id, c.updated_at
         FROM companion_chats m
         JOIN conversations c ON c.id = m.conversation_id
         WHERE c.id NOT LIKE 'kit-%'
         ORDER BY c.updated_at DESC, c.id DESC
         LIMIT ?1 OFFSET ?2",
    )?;
    let rows = stmt.query_map(params![limit as i64, offset as i64], |r| {
        Ok(CompanionChat {
            id: r.get(0)?,
            title: r.get(1)?,
            assistant: r.get(2)?,
            updated: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn delete_conversation(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute("DELETE FROM conversations WHERE id = ?1", params![id])?;
    Ok(())
}

/// Saved on a tool call whose result never arrived, so the chat can open again.
pub const INTERRUPTED_TOOL: &str = "This step didn't finish. Retry?";

/// Writes a failed tool result for every assistant tool call that has none.
/// Safe to call twice: a call that already has a result is left alone.
pub fn recover_interrupted_tools(conn: &Connection, conversation_id: &str) -> AppResult<usize> {
    let messages = list_messages(conn, conversation_id)?;
    let mut answered = std::collections::HashSet::new();
    for message in &messages {
        if let Some(id) = &message.tool_call_id {
            answered.insert(id.clone());
        }
    }
    let mut recovered = 0;
    for message in &messages {
        if message.role != "assistant" {
            continue;
        }
        let Some(calls) = &message.tool_calls else {
            continue;
        };
        for call in calls {
            if !answered.insert(call.id.clone()) {
                continue;
            }
            insert_message_with(
                conn,
                conversation_id,
                "tool",
                INTERRUPTED_TOOL,
                None,
                MessageExtras {
                    tool_call_id: Some(call.id.clone()),
                    tool_name: Some(call.name.clone()),
                    tool_ok: Some(false),
                    ..Default::default()
                },
            )?;
            recovered += 1;
        }
    }
    Ok(recovered)
}

/// Tool results sit immediately after the assistant call they answer.
/// A recovered result is appended later in the table; the model still needs
/// it next to the call.
pub fn messages_with_tool_results_in_order(messages: &[Message]) -> Vec<Message> {
    let mut by_id = std::collections::HashMap::new();
    let mut call_ids = std::collections::HashSet::new();
    for message in messages {
        if let Some(calls) = &message.tool_calls {
            for call in calls {
                call_ids.insert(call.id.clone());
            }
        }
        if message.role == "tool"
            && let Some(id) = &message.tool_call_id
        {
            by_id.entry(id.clone()).or_insert(message);
        }
    }
    let mut ordered = Vec::with_capacity(messages.len());
    let mut placed = std::collections::HashSet::new();
    for message in messages {
        if message.role == "tool"
            && message
                .tool_call_id
                .as_ref()
                .is_some_and(|id| call_ids.contains(id))
        {
            continue;
        }
        ordered.push(message.clone());
        if let Some(calls) = &message.tool_calls {
            for call in calls {
                if placed.insert(call.id.clone())
                    && let Some(result) = by_id.get(&call.id)
                {
                    ordered.push((*result).clone());
                }
            }
        }
    }
    ordered
}

pub fn list_messages(conn: &Connection, conversation_id: &str) -> AppResult<Vec<Message>> {
    let mut stmt = conn.prepare(
        "SELECT id, conversation_id, role, content, model, created_at,
                tool_calls, tool_call_id, tool_name, tool_ok, route, tokens, images, attachments,
                speaker_id, speaker_name
         FROM messages WHERE conversation_id = ?1 AND branch_id IS NULL ORDER BY rowid ASC",
    )?;
    let rows = stmt.query_map(params![conversation_id], |r| {
        let calls: Option<String> = r.get(6)?;
        let tokens: Option<String> = r.get(11)?;
        let images: Option<String> = r.get(12)?;
        let attachments: Option<String> = r.get(13)?;
        Ok(Message {
            id: r.get(0)?,
            conversation_id: r.get(1)?,
            role: r.get(2)?,
            content: r.get(3)?,
            model: r.get(4)?,
            created_at: r.get(5)?,
            tool_calls: calls.and_then(|c| serde_json::from_str(&c).ok()),
            tool_call_id: r.get(7)?,
            tool_name: r.get(8)?,
            tool_ok: r.get(9)?,
            route: r.get(10)?,
            tokens: tokens.and_then(|raw| serde_json::from_str(&raw).ok()),
            images: images.and_then(|raw| serde_json::from_str(&raw).ok()),
            attachments: attachments.and_then(|raw| serde_json::from_str(&raw).ok()),
            speaker: r
                .get::<_, Option<String>>(14)?
                .zip(r.get(15)?)
                .map(|(id, name)| Speaker { id, name }),
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn insert_message(
    conn: &Connection,
    conversation_id: &str,
    role: &str,
    content: &str,
    model: Option<&str>,
) -> AppResult<Message> {
    insert_message_with(
        conn,
        conversation_id,
        role,
        content,
        model,
        MessageExtras::default(),
    )
}

pub fn insert_message_with(
    conn: &Connection,
    conversation_id: &str,
    role: &str,
    content: &str,
    model: Option<&str>,
    extras: MessageExtras,
) -> AppResult<Message> {
    // Replies carry the assistant picked when they were written, so handing the
    // chat to another one leaves the earlier replies as they were.
    let speaker = if role == "assistant" {
        crate::profiles::for_conversation(conn, conversation_id)?.map(|p| Speaker {
            id: p.id,
            name: p.name,
        })
    } else {
        None
    };
    let m = Message {
        id: uuid::Uuid::new_v4().to_string(),
        conversation_id: conversation_id.into(),
        role: role.into(),
        content: content.into(),
        model: model.map(str::to_string),
        created_at: now(),
        tool_calls: extras.tool_calls,
        tool_call_id: extras.tool_call_id,
        tool_name: extras.tool_name,
        tool_ok: extras.tool_ok,
        route: extras.route,
        tokens: extras.tokens,
        images: extras.images.filter(|i| !i.is_empty()),
        attachments: extras.attachments.filter(|a| !a.is_empty()),
        speaker,
    };
    let calls_json = m
        .tool_calls
        .as_ref()
        .map(|c| serde_json::to_string(c).unwrap_or_default());
    let tokens_json = m
        .tokens
        .as_ref()
        .and_then(|tokens| serde_json::to_string(tokens).ok());
    let images_json = m
        .images
        .as_ref()
        .and_then(|images| serde_json::to_string(images).ok());
    let attachments_json = m
        .attachments
        .as_ref()
        .and_then(|files| serde_json::to_string(files).ok());
    conn.execute(
        "INSERT INTO messages (id, conversation_id, role, content, model, created_at,
                               tool_calls, tool_call_id, tool_name, tool_ok, route, tokens, images, attachments,
                               speaker_id, speaker_name)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
        params![
            m.id,
            m.conversation_id,
            m.role,
            m.content,
            m.model,
            m.created_at,
            calls_json,
            m.tool_call_id,
            m.tool_name,
            m.tool_ok,
            m.route,
            tokens_json,
            images_json,
            attachments_json,
            m.speaker.as_ref().map(|s| &s.id),
            m.speaker.as_ref().map(|s| &s.name)
        ],
    )?;
    Ok(m)
}

pub fn list_mcp_servers(conn: &Connection) -> AppResult<Vec<ServerConfig>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, command, args, env, enabled, url, headers, auth_token
         FROM mcp_servers ORDER BY created_at ASC",
    )?;
    let rows = stmt.query_map([], |r| {
        let args: String = r.get(3)?;
        let env: String = r.get(4)?;
        let headers: String = r.get(7)?;
        Ok(ServerConfig {
            id: r.get(0)?,
            name: r.get(1)?,
            command: r.get(2)?,
            args: serde_json::from_str(&args).unwrap_or_default(),
            env: serde_json::from_str(&env).unwrap_or_default(),
            enabled: r.get(5)?,
            url: r.get(6)?,
            headers: serde_json::from_str(&headers).unwrap_or_default(),
            auth_token: r.get(8)?,
        })
    })?;
    let mut servers: Vec<ServerConfig> = rows.collect::<Result<_, _>>()?;
    // Tokens live in the Keychain (secrets.rs). One saved in the table by an
    // older version moves there the first time it's read.
    for s in &mut servers {
        let account = crate::secrets::mcp_account(&s.id);
        if let Some(token) = s.auth_token.take().filter(|t| !t.trim().is_empty())
            && crate::secrets::set(&account, &token).is_ok()
        {
            conn.execute(
                "UPDATE mcp_servers SET auth_token = NULL WHERE id = ?1",
                params![s.id],
            )?;
        }
        s.auth_token = crate::secrets::get(&account);
    }
    Ok(servers)
}

pub fn insert_mcp_server(conn: &Connection, s: &ServerConfig) -> AppResult<()> {
    let token = s.auth_token.as_deref().filter(|t| !t.trim().is_empty());
    conn.execute(
        "INSERT INTO mcp_servers
            (id, name, command, args, env, enabled, created_at, url, headers, auth_token)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            s.id,
            s.name,
            s.command,
            serde_json::to_string(&s.args).unwrap_or_default(),
            serde_json::to_string(&s.env).unwrap_or_default(),
            s.enabled,
            now(),
            s.url,
            serde_json::to_string(&s.headers).unwrap_or_else(|_| "{}".into()),
            None::<String>,
        ],
    )
    .map_err(|e| match e {
        rusqlite::Error::SqliteFailure(f, _)
            if f.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            crate::error::AppError::Other(format!(
                "an MCP server named `{}` already exists",
                s.name
            ))
        }
        other => other.into(),
    })?;
    if let Some(token) = token
        && let Err(e) = crate::secrets::set(&crate::secrets::mcp_account(&s.id), token)
    {
        conn.execute("DELETE FROM mcp_servers WHERE id = ?1", params![s.id])?;
        return Err(e);
    }
    Ok(())
}

pub fn set_mcp_enabled(conn: &Connection, id: &str, enabled: bool) -> AppResult<()> {
    conn.execute(
        "UPDATE mcp_servers SET enabled = ?2 WHERE id = ?1",
        params![id, enabled],
    )?;
    Ok(())
}

pub fn delete_mcp_server(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute("DELETE FROM mcp_servers WHERE id = ?1", params![id])?;
    crate::secrets::delete(&crate::secrets::mcp_account(id));
    Ok(())
}

/// "on" shows the Lab and learning sections (Explore, Compare, Test, Runs,
/// Lessons) and their links on replies. Missing means off.
pub const SETTING_UI_LAB: &str = "ui_lab";

pub fn ui_lab(conn: &Connection) -> AppResult<bool> {
    Ok(get_setting(conn, SETTING_UI_LAB)?.as_deref() == Some("on"))
}

/// Settings this process reads instead of the stored ones, without saving
/// them: how the fitness harness runs the app with a tune-lane candidate.
/// Set once, at headless start-up, from a vetted file.
static OVERLAY: std::sync::OnceLock<std::collections::HashMap<String, String>> =
    std::sync::OnceLock::new();

/// Replaces an answer's text with its corrected version. The token view
/// belonged to the first draft, so it goes.
pub fn revise_message(
    conn: &Connection,
    conv: &str,
    id: &str,
    content: &str,
) -> AppResult<Message> {
    conn.execute(
        "UPDATE messages SET content = ?1, tokens = NULL WHERE id = ?2 AND conversation_id = ?3",
        params![content, id, conv],
    )?;
    list_messages(conn, conv)?
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| crate::error::AppError::Other("that message is gone".into()))
}

/// Installs the overlay. Returns false if one was already set.
pub fn set_overlay(values: std::collections::HashMap<String, String>) -> bool {
    OVERLAY.set(values).is_ok()
}

pub fn get_setting(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    if let Some(v) = OVERLAY.get().and_then(|m| m.get(key)) {
        return Ok(Some(v.clone()));
    }
    Ok(conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()?)
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub fn delete_setting(conn: &Connection, key: &str) -> AppResult<()> {
    conn.execute("DELETE FROM settings WHERE key = ?1", params![key])?;
    Ok(())
}

pub fn runtime_prefs(conn: &Connection) -> AppResult<RuntimePrefs> {
    Ok(RuntimePrefs {
        vram_budget: get_setting(conn, SETTING_VRAM_BUDGET)?
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_VRAM_BUDGET.into()),
        keep_alive: get_setting(conn, SETTING_KEEP_ALIVE)?
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_KEEP_ALIVE.into()),
        embedding_model: get_setting(conn, SETTING_EMBEDDING_MODEL)?
            .unwrap_or_default()
            .trim()
            .to_string(),
        shell_sandbox: get_setting(conn, SETTING_SHELL_SANDBOX)?
            .unwrap_or_default()
            .trim()
            .to_string(),
        token_lens: get_setting(conn, SETTING_TOKEN_LENS)?
            .unwrap_or_default()
            .trim()
            .to_string(),
    })
}

pub fn set_runtime_prefs(conn: &Connection, prefs: &RuntimePrefs) -> AppResult<()> {
    set_setting(conn, SETTING_VRAM_BUDGET, prefs.vram_budget.trim())?;
    set_setting(conn, SETTING_KEEP_ALIVE, prefs.keep_alive.trim())?;
    set_setting(conn, SETTING_EMBEDDING_MODEL, prefs.embedding_model.trim())?;
    set_setting(conn, SETTING_SHELL_SANDBOX, prefs.shell_sandbox.trim())?;
    set_setting(conn, SETTING_TOKEN_LENS, prefs.token_lens.trim())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem() -> Connection {
        open_in_memory().unwrap()
    }

    #[test]
    fn conversation_roundtrip_and_cascade() {
        let conn = mem();
        let c = create_conversation(&conn, Some("llama3".into()), None).unwrap();
        insert_message(&conn, &c.id, "user", "hi", None).unwrap();
        insert_message(&conn, &c.id, "assistant", "hello", Some("llama3")).unwrap();
        let msgs = list_messages(&conn, &c.id).unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].role, "user");
        rename_conversation(&conn, &c.id, "Greeting").unwrap();
        assert_eq!(list_conversations(&conn).unwrap()[0].title, "Greeting");
        delete_conversation(&conn, &c.id).unwrap();
        assert!(list_messages(&conn, &c.id).unwrap().is_empty());
    }

    #[test]
    fn tool_messages_roundtrip() {
        let conn = mem();
        let c = create_conversation(&conn, None, Some("/tmp/ws".into())).unwrap();
        assert_eq!(
            get_workspace(&conn, &c.id).unwrap().as_deref(),
            Some("/tmp/ws")
        );
        let call = StoredToolCall {
            id: "call-1".into(),
            name: "read_file".into(),
            arguments: serde_json::json!({"path": "a"}),
            parse_error: None,
            diff: None,
            note: None,
        };
        insert_message_with(
            &conn,
            &c.id,
            "assistant",
            "",
            Some("m"),
            MessageExtras {
                tool_calls: Some(vec![call]),
                ..Default::default()
            },
        )
        .unwrap();
        insert_message_with(
            &conn,
            &c.id,
            "tool",
            "contents",
            None,
            MessageExtras {
                tool_call_id: Some("call-1".into()),
                tool_name: Some("read_file".into()),
                tool_ok: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        let msgs = list_messages(&conn, &c.id).unwrap();
        assert_eq!(msgs[0].tool_calls.as_ref().unwrap()[0].name, "read_file");
        assert_eq!(msgs[1].tool_call_id.as_deref(), Some("call-1"));
        assert_eq!(msgs[1].tool_ok, Some(true));
        set_workspace(&conn, &c.id, None).unwrap();
        assert_eq!(get_workspace(&conn, &c.id).unwrap(), None);
    }

    #[test]
    fn mcp_tokens_live_in_the_keychain() {
        let conn = mem();
        let id = format!("tok-{}", uuid::Uuid::new_v4());
        let s = ServerConfig {
            id: id.clone(),
            name: "remote".into(),
            command: String::new(),
            args: vec![],
            env: Default::default(),
            enabled: true,
            url: Some("https://example.com/mcp".into()),
            headers: Default::default(),
            auth_token: Some("sekret".into()),
        };
        insert_mcp_server(&conn, &s).unwrap();
        let stored: Option<String> = conn
            .query_row(
                "SELECT auth_token FROM mcp_servers WHERE id = ?1",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stored, None, "never written to the table");
        assert_eq!(
            list_mcp_servers(&conn).unwrap()[0].auth_token.as_deref(),
            Some("sekret")
        );
        // A token an older version left in the table moves on first read.
        conn.execute(
            "UPDATE mcp_servers SET auth_token = 'old' WHERE id = ?1",
            [&id],
        )
        .unwrap();
        assert_eq!(
            list_mcp_servers(&conn).unwrap()[0].auth_token.as_deref(),
            Some("old")
        );
        let stored: Option<String> = conn
            .query_row(
                "SELECT auth_token FROM mcp_servers WHERE id = ?1",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stored, None);
        delete_mcp_server(&conn, &id).unwrap();
        assert_eq!(crate::secrets::get(&crate::secrets::mcp_account(&id)), None);
    }

    #[test]
    fn mcp_servers_crud() {
        let conn = mem();
        let s = ServerConfig {
            id: "a".into(),
            name: "fs".into(),
            command: "npx".into(),
            args: vec!["-y".into(), "pkg".into()],
            env: [("K".to_string(), "V".to_string())].into(),
            enabled: true,
            url: None,
            headers: Default::default(),
            auth_token: None,
        };
        insert_mcp_server(&conn, &s).unwrap();
        let dup = ServerConfig {
            id: "b".into(),
            ..s.clone()
        };
        assert!(
            insert_mcp_server(&conn, &dup)
                .unwrap_err()
                .to_string()
                .contains("already exists")
        );
        assert_eq!(list_mcp_servers(&conn).unwrap(), vec![s.clone()]);
        set_mcp_enabled(&conn, "a", false).unwrap();
        assert!(!list_mcp_servers(&conn).unwrap()[0].enabled);
        delete_mcp_server(&conn, "a").unwrap();
        assert!(list_mcp_servers(&conn).unwrap().is_empty());
    }

    #[test]
    fn compare_group_roundtrip() {
        let conn = mem();
        let a = create_conversation(&conn, Some("x::a".into()), None).unwrap();
        set_compare_group(&conn, &a.id, "g1").unwrap();
        assert_eq!(
            list_conversations(&conn).unwrap()[0]
                .compare_group
                .as_deref(),
            Some("g1")
        );
    }

    #[test]
    fn settings_upsert() {
        let conn = mem();
        assert_eq!(get_setting(&conn, "k").unwrap(), None);
        set_setting(&conn, "k", "a").unwrap();
        set_setting(&conn, "k", "b").unwrap();
        assert_eq!(get_setting(&conn, "k").unwrap().as_deref(), Some("b"));
    }

    #[test]
    fn migrate_is_idempotent() {
        let conn = mem();
        migrate(&conn).unwrap();
    }

    #[test]
    fn runtime_prefs_default_and_roundtrip() {
        let conn = mem();
        assert_eq!(
            runtime_prefs(&conn).unwrap(),
            RuntimePrefs {
                vram_budget: "auto".into(),
                keep_alive: "15m".into(),
                embedding_model: String::new(),
                shell_sandbox: String::new(),
                token_lens: String::new(),
            }
        );
        set_runtime_prefs(
            &conn,
            &RuntimePrefs {
                vram_budget: "24".into(),
                keep_alive: "-1".into(),
                embedding_model: "nomic-embed-text".into(),
                shell_sandbox: "off".into(),
                token_lens: "off".into(),
            },
        )
        .unwrap();
        assert_eq!(
            runtime_prefs(&conn).unwrap(),
            RuntimePrefs {
                vram_budget: "24".into(),
                keep_alive: "-1".into(),
                embedding_model: "nomic-embed-text".into(),
                shell_sandbox: "off".into(),
                token_lens: "off".into(),
            }
        );
        assert!(!token_lens_enabled("off"));
        assert!(token_lens_enabled(""));
        assert!(token_lens_enabled("on"));
    }

    #[test]
    fn dangling_tool_call_is_marked_interrupted_once() {
        let conn = mem();
        let chat = create_conversation(&conn, Some("ollama::qwen4:latest".into()), None).unwrap();
        insert_message_with(
            &conn,
            &chat.id,
            "assistant",
            "Applying the edit.",
            Some("ollama::qwen4:latest"),
            MessageExtras {
                tool_calls: Some(vec![StoredToolCall {
                    id: "apply0".into(),
                    name: "apply_edit".into(),
                    arguments: serde_json::json!({"index": 0}),
                    parse_error: None,
                    diff: None,
                    note: None,
                }]),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(recover_interrupted_tools(&conn, &chat.id).unwrap(), 1);
        assert_eq!(recover_interrupted_tools(&conn, &chat.id).unwrap(), 0);
        let messages = list_messages(&conn, &chat.id).unwrap();
        let result = messages
            .iter()
            .find(|m| m.tool_call_id.as_deref() == Some("apply0"))
            .unwrap();
        assert_eq!(result.content, INTERRUPTED_TOOL);
        assert_eq!(result.tool_ok, Some(false));
    }

    #[test]
    fn companion_chats_survive_the_upgrade_and_cascade() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        migrate_to(&conn, 58).unwrap();
        let chat = create_conversation(&conn, Some("m".into()), None).unwrap();
        insert_message(&conn, &chat.id, "user", "kept", None).unwrap();
        migrate(&conn).unwrap();
        assert_eq!(list_conversations(&conn).unwrap()[0].title, chat.title);
        assert_eq!(list_messages(&conn, &chat.id).unwrap()[0].content, "kept");
        assert!(!is_companion_chat(&conn, &chat.id).unwrap());
        assert!(list_companion_chats(&conn, 20, 0).unwrap().is_empty());

        mark_companion_chat(&conn, &chat.id).unwrap();
        mark_companion_chat(&conn, &chat.id).unwrap();
        let listed = list_companion_chats(&conn, 20, 0).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, chat.id);
        delete_conversation(&conn, &chat.id).unwrap();
        assert!(!is_companion_chat(&conn, &chat.id).unwrap());
        assert!(list_companion_chats(&conn, 20, 0).unwrap().is_empty());
    }

    #[test]
    fn activity_history_survives_the_upgrade_without_a_wait() {
        let conn = Connection::open_in_memory().unwrap();
        migrate_to(&conn, 59).unwrap();
        conn.execute(
            "INSERT INTO activity_log (id, kind, title, started_at, ended_at, state, outcome)
             VALUES ('a', 'chat', 'Kept', 1, 2, 'done', 'done')",
            [],
        )
        .unwrap();
        migrate(&conn).unwrap();
        assert_eq!(
            crate::activity_log::list_done(&conn).unwrap()[0].title,
            "Kept"
        );
        assert!(crate::activity_log::waits(&conn).unwrap().is_empty());
    }
}
