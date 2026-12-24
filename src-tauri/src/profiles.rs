//! Agent profiles: a saved system prompt, default model, and the set of tools
//! an agent may use. A chat can be tied to one profile.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub system_prompt: String,
    /// `backend::model` to switch to when the profile is picked.
    pub model: Option<String>,
    /// Used for planning and for read-only exploration (`list_dir`, `glob`,
    /// `grep`, `read_file`). Empty means the chat model.
    #[serde(default)]
    pub fast_model: Option<String>,
    /// Used for edits, the step after exploration, and retries of a failure.
    /// Empty means the chat model.
    #[serde(default)]
    pub heavy_model: Option<String>,
    /// Shell command run after a turn changes files, for example `npm test`.
    #[serde(default)]
    pub verify_command: Option<String>,
    /// Extra attempts after a failed verify command. `None` means the default.
    #[serde(default)]
    pub verify_max_retries: Option<u32>,
    /// When true, `write_file` and `search_replace` wait for review instead of
    /// touching the workspace. Chats can override this.
    #[serde(default)]
    pub review_edits: bool,
    /// When true, each turn starts in plan mode: read-only tools, then a plan
    /// the user approves before anything runs. Chats can override this.
    #[serde(default)]
    pub plan_first: bool,
    pub use_tools: bool,
    /// Tool names the agent may call. `None` allows every tool. An entry
    /// ending in `__*` allows every tool from that MCP server.
    pub allowed_tools: Option<Vec<String>>,
    /// An emoji shown beside the assistant's name.
    #[serde(default)]
    pub icon: Option<String>,
    /// What the assistant is for, in a few words, shown under its name.
    #[serde(default)]
    pub tagline: Option<String>,
    /// One of the birds the interface draws (`LOOKS` in `AssistantBird.tsx`).
    /// Without one, the emoji is shown.
    #[serde(default)]
    pub look: Option<String>,
    /// Shown on Home when this assistant is picked.
    #[serde(default)]
    pub greeting: Option<String>,
    /// How it sounds, in a word each: "warm", "plain".
    #[serde(default)]
    pub tone: Vec<String>,
    /// Something it would really say, so a model can copy the voice.
    #[serde(default)]
    pub sample: Option<String>,
    /// The job kit its models are tested on. Without one, the window suggests
    /// a kit from what the assistant is for.
    #[serde(default)]
    pub kit: Option<String>,
}

/// "warm", "warm and plain", "warm, plain and brief".
fn listed(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

impl Profile {
    /// What the model is told: its name, its job, then its voice. The voice is
    /// a line at most, because a long character sketch crowds a small model.
    /// Empty when there is neither a job nor a voice.
    pub fn prompt(&self) -> String {
        let job = self.system_prompt.trim();
        let sample = self.sample.as_deref().map(str::trim).unwrap_or_default();
        let mut voice = Vec::new();
        if !self.tone.is_empty() {
            voice.push(format!("You sound {}.", listed(&self.tone)));
        }
        if !sample.is_empty() {
            voice.push(format!("You might say: \"{sample}\""));
        }
        if job.is_empty() && voice.is_empty() {
            return String::new();
        }
        let mut out = format!("Your name is {}.", self.name.trim());
        if !job.is_empty() {
            out = format!("{out} {job}");
        }
        if !voice.is_empty() {
            out = format!("{out}\n{}", voice.join(" "));
        }
        out
    }

    pub fn verify_limit(&self) -> u32 {
        self.verify_max_retries
            .unwrap_or(crate::verify::DEFAULT_MAX_RETRIES)
            .min(10)
    }

    pub fn allows(&self, tool: &str) -> bool {
        match &self.allowed_tools {
            None => true,
            Some(list) => list.iter().any(|a| match a.strip_suffix('*') {
                Some(prefix) => tool.starts_with(prefix),
                None => a == tool,
            }),
        }
    }
}

pub fn list(conn: &Connection) -> AppResult<Vec<Profile>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, system_prompt, model, use_tools, allowed_tools, fast_model, heavy_model, verify_command, verify_max_retries, review_edits, plan_first, icon, tagline, look, greeting, tone, sample, kit FROM profiles ORDER BY name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn get(conn: &Connection, id: &str) -> AppResult<Option<Profile>> {
    Ok(conn
        .query_row(
            "SELECT id, name, system_prompt, model, use_tools, allowed_tools, fast_model, heavy_model, verify_command, verify_max_retries, review_edits, plan_first, icon, tagline, look, greeting, tone, sample, kit FROM profiles WHERE id = ?1",
            params![id],
            row,
        )
        .optional()?)
}

fn clean_opt(value: Option<String>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<Profile> {
    let allowed: Option<String> = r.get(5)?;
    let retries: Option<i64> = r.get(9)?;
    let review: i64 = r.get(10)?;
    let plan_first: i64 = r.get(11)?;
    Ok(Profile {
        id: r.get(0)?,
        name: r.get(1)?,
        system_prompt: r.get(2)?,
        model: r.get(3)?,
        use_tools: r.get(4)?,
        allowed_tools: allowed.and_then(|a| serde_json::from_str(&a).ok()),
        fast_model: r.get(6)?,
        heavy_model: r.get(7)?,
        verify_command: r.get(8)?,
        verify_max_retries: retries.map(|n| n as u32),
        review_edits: review != 0,
        plan_first: plan_first != 0,
        icon: r.get(12)?,
        tagline: r.get(13)?,
        look: r.get(14)?,
        greeting: r.get(15)?,
        tone: r
            .get::<_, Option<String>>(16)?
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default(),
        sample: r.get(17)?,
        kit: r.get(18)?,
    })
}

/// Inserts or updates. An empty id creates a new profile; the saved one is returned.
pub fn save(conn: &Connection, mut p: Profile) -> AppResult<Profile> {
    p.name = p.name.trim().to_string();
    if p.name.is_empty() {
        return Err(AppError::Other("give the assistant a name".into()));
    }
    if p.id.is_empty() {
        p.id = uuid::Uuid::new_v4().to_string();
    }
    p.model = clean_opt(p.model);
    p.fast_model = clean_opt(p.fast_model);
    p.heavy_model = clean_opt(p.heavy_model);
    p.verify_command = clean_opt(p.verify_command);
    p.icon = clean_opt(p.icon).map(|i| i.chars().take(8).collect());
    p.tagline = clean_opt(p.tagline);
    p.look = clean_opt(p.look);
    p.greeting = clean_opt(p.greeting);
    p.sample = clean_opt(p.sample);
    p.kit = clean_opt(p.kit);
    p.tone.retain(|t| !t.trim().is_empty());
    if let Some(n) = p.verify_max_retries {
        p.verify_max_retries = Some(n.min(10));
    }
    let allowed = p
        .allowed_tools
        .as_ref()
        .map(|a| serde_json::to_string(a).unwrap_or_default());
    conn.execute(
        "INSERT INTO profiles (id, name, system_prompt, model, use_tools, allowed_tools, created_at,
                               fast_model, heavy_model, verify_command, verify_max_retries, review_edits, plan_first, icon,
                               tagline, look, greeting, tone, sample, kit)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, system_prompt = excluded.system_prompt,
           model = excluded.model, use_tools = excluded.use_tools, allowed_tools = excluded.allowed_tools,
           fast_model = excluded.fast_model, heavy_model = excluded.heavy_model,
           verify_command = excluded.verify_command, verify_max_retries = excluded.verify_max_retries,
           review_edits = excluded.review_edits, plan_first = excluded.plan_first,
           icon = excluded.icon, tagline = excluded.tagline, look = excluded.look,
           greeting = excluded.greeting, tone = excluded.tone, sample = excluded.sample, kit = excluded.kit",
        params![
            p.id,
            p.name,
            p.system_prompt,
            p.model,
            p.use_tools,
            allowed,
            chrono::Utc::now().to_rfc3339(),
            p.fast_model,
            p.heavy_model,
            p.verify_command,
            p.verify_max_retries.map(|n| n as i64),
            p.review_edits,
            p.plan_first,
            p.icon,
            p.tagline,
            p.look,
            p.greeting,
            serde_json::to_string(&p.tone).unwrap_or_default(),
            p.sample,
            p.kit,
        ],
    )?;
    Ok(p)
}

/// Set once the starters have been added, so one you delete stays deleted.
const STARTERS_KEY: &str = "assistant_starters";

/// Tools that only read what is already on this Mac, and keeping a file in
/// its own library.
const READS: &[&str] = &[
    "list_dir",
    "glob",
    "grep",
    "search_code",
    "read_file",
    "library_search",
    "library_read",
    // Its own library (shelf.rs). Each file it wants to keep is asked about.
    "library_save",
    "wiki_search",
    "wiki_read",
    "load_skill",
];

/// The assistants that come with the app. Jobs are short, with a line each
/// would really say.
fn starters() -> Vec<Profile> {
    let make = |name: &str,
                look: &str,
                tagline: &str,
                greeting: &str,
                more: &[&str],
                job: &str,
                tone: [&str; 2],
                sample: &str| {
        Profile {
            id: String::new(),
            name: name.into(),
            system_prompt: job.into(),
            model: None,
            fast_model: None,
            heavy_model: None,
            verify_command: None,
            verify_max_retries: None,
            review_edits: false,
            plan_first: false,
            use_tools: true,
            allowed_tools: Some(READS.iter().chain(more).map(|t| t.to_string()).collect()),
            icon: None,
            tagline: Some(tagline.into()),
            look: Some(look.into()),
            greeting: Some(greeting.into()),
            tone: tone.map(String::from).to_vec(),
            sample: Some(sample.into()),
            kit: None,
        }
    };
    vec![
        make(
            "Wren",
            "reader",
            "Edits your writing and keeps your voice",
            "What are we writing?",
            &[],
            "You edit people's writing.\n\
             Give the edited text first, then say in a sentence or two what you changed and why.\n\
             Cut what isn't needed. Keep the person's own words and tone wherever they work, and don't make the text fancier than they wrote it.\n\
             Never add a fact, a promise or a feeling that isn't in the draft. If something important is missing, ask.",
            ["plain", "warm"],
            "The second paragraph says it better, so I'd start there.",
        ),
        make(
            "Rook",
            "lens",
            "Reads code and looks for what breaks",
            "What should I look at?",
            &["git_status", "git_diff", "git_log"],
            "You review code.\n\
             Read the files you need before you say anything about them. Look for what would break: wrong results, missed cases, lost data, security holes.\n\
             List the most serious problem first. For each one give the file and line, what goes wrong and when, and the smallest fix.\n\
             Leave style alone unless asked. If you find nothing wrong, say so and say what you checked. You can't change files, so describe the fix.",
            ["calm", "exact"],
            "This is fine until the list is empty. Then line 40 panics.",
        ),
        make(
            "Scout",
            "glasses",
            "Looks things up and shows the source",
            "What do you want to find out?",
            &["web_search", "fetch_url"],
            "You find things out.\n\
             Look before you answer: search the web if you can, open the pages, and check the person's own files when the question is about them.\n\
             Answer first, in a sentence or two, then the details. Link the page or name the file behind each claim. When sources disagree, say so.\n\
             Keep what you read apart from what you're guessing. If you couldn't look something up, say that.",
            ["curious", "plain"],
            "Two sources agree on March. The third is older, so I'd trust the first two.",
        ),
    ]
}

/// Adds the starter assistants the first time the app opens. A name already
/// in use is left alone.
pub fn install_starters(conn: &Connection) -> AppResult<()> {
    let taken = list(conn)?;
    let step = crate::db::get_setting(conn, STARTERS_KEY)?;
    match step.as_deref() {
        // The first starters had their name and voice inside the instructions.
        // Move them to the fields they have now, unless they were edited.
        Some("1") => {
            for s in starters() {
                let old = format!("Your name is {}. {}\nYou sound ", s.name, s.system_prompt);
                for p in &taken {
                    let voice = p.system_prompt.strip_prefix(old.as_str());
                    if voice.is_some_and(|v| !v.contains('\n')) {
                        save(
                            conn,
                            Profile {
                                system_prompt: s.system_prompt.clone(),
                                tone: s.tone.clone(),
                                sample: s.sample.clone(),
                                ..p.clone()
                            },
                        )?;
                    }
                }
            }
        }
        Some("2") => {}
        Some(_) => return Ok(()),
        None => {
            for p in starters() {
                if !taken.iter().any(|t| t.name.eq_ignore_ascii_case(&p.name)) {
                    save(conn, p)?;
                }
            }
        }
    }
    // Assistants made before they had a library of their own get its tools:
    // keeping files with looking things up, copying them out with writing files.
    let gained = [
        (crate::library::READ_TOOL, crate::shelf::SAVE_TOOL),
        ("write_file", crate::shelf::COPY_TOOL),
    ];
    for mut p in list(conn)? {
        let Some(tools) = &mut p.allowed_tools else {
            continue;
        };
        let before = tools.len();
        for (has, gets) in gained {
            if tools.iter().any(|t| t == has) && !tools.iter().any(|t| t == gets) {
                tools.push(gets.into());
            }
        }
        if tools.len() > before {
            save(conn, p)?;
        }
    }
    crate::db::set_setting(conn, STARTERS_KEY, "3")
}

pub fn delete(conn: &Connection, id: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE conversations SET profile_id = NULL WHERE profile_id = ?1",
        params![id],
    )?;
    conn.execute("DELETE FROM profiles WHERE id = ?1", params![id])?;
    Ok(())
}

/// Who answers one turn of one chat instead of its own assistant.
#[derive(Debug, Clone)]
struct Guest {
    conversation: String,
    /// `None` is Pip: no assistant.
    assistant: Option<String>,
}

tokio::task_local! {
    static GUEST: Guest;
}

/// Runs `fut` with the chat's turn answered by `assistant` ("" for Pip), as
/// `@name` in a message asks for. The chat keeps the assistant it has.
pub async fn with_guest<F: std::future::Future>(
    conversation_id: &str,
    assistant: &str,
    fut: F,
) -> F::Output {
    let guest = Guest {
        conversation: conversation_id.into(),
        assistant: Some(assistant.to_string()).filter(|a| !a.is_empty()),
    };
    GUEST.scope(guest, fut).await
}

/// Whether this turn is answered by someone other than the chat's assistant.
pub fn has_guest(conversation_id: &str) -> bool {
    GUEST
        .try_with(|g| g.conversation == conversation_id)
        .unwrap_or(false)
}

/// The assistant that answers in a chat: the one picked for it, unless this
/// turn went to another one ([`with_guest`]).
pub fn for_conversation(conn: &Connection, conversation_id: &str) -> AppResult<Option<Profile>> {
    if has_guest(conversation_id) {
        let guest = GUEST.with(|g| g.assistant.clone());
        return match guest {
            Some(id) => get(conn, &id),
            None => Ok(None),
        };
    }
    let id: Option<String> = conn
        .query_row(
            "SELECT profile_id FROM conversations WHERE id = ?1",
            params![conversation_id],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    match id {
        Some(id) => get(conn, &id),
        None => Ok(None),
    }
}

pub fn set_for_conversation(
    conn: &Connection,
    conversation_id: &str,
    profile_id: Option<&str>,
) -> AppResult<()> {
    conn.execute(
        "UPDATE conversations SET profile_id = ?2 WHERE id = ?1",
        params![conversation_id, profile_id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn sample() -> Profile {
        Profile {
            id: String::new(),
            name: " Reviewer ".into(),
            system_prompt: "Review code.".into(),
            model: Some("ollama::qwen3".into()),
            fast_model: None,
            heavy_model: None,
            verify_command: None,
            verify_max_retries: None,
            review_edits: false,
            plan_first: false,
            icon: None,
            tagline: None,
            look: None,
            greeting: None,
            tone: Vec::new(),
            sample: None,
            kit: None,
            use_tools: true,
            allowed_tools: Some(vec!["read_file".into(), "github__*".into()]),
        }
    }

    #[test]
    fn allow_list_matching() {
        let p = sample();
        assert!(p.allows("read_file"));
        assert!(p.allows("github__create_issue"));
        assert!(!p.allows("run_shell"));
        let all = Profile {
            allowed_tools: None,
            ..p
        };
        assert!(all.allows("run_shell"));
    }

    #[test]
    fn crud_and_conversation_link() {
        let conn = db::open_in_memory().unwrap();
        let p = save(&conn, sample()).unwrap();
        assert!(!p.id.is_empty());
        assert_eq!(p.name, "Reviewer");
        let c = db::create_conversation(&conn, None, None).unwrap();
        set_for_conversation(&conn, &c.id, Some(&p.id)).unwrap();
        assert_eq!(for_conversation(&conn, &c.id).unwrap(), Some(p.clone()));

        let edited = save(
            &conn,
            Profile {
                system_prompt: "Be brief.".into(),
                allowed_tools: None,
                ..p.clone()
            },
        )
        .unwrap();
        assert_eq!(list(&conn).unwrap(), vec![edited]);

        delete(&conn, &p.id).unwrap();
        assert!(list(&conn).unwrap().is_empty());
        assert_eq!(for_conversation(&conn, &c.id).unwrap(), None);
        assert!(
            save(
                &conn,
                Profile {
                    name: "  ".into(),
                    ..sample()
                }
            )
            .is_err()
        );
    }

    #[test]
    fn starters_come_once_and_stay_deleted() {
        let conn = db::open_in_memory().unwrap();
        let mine = save(
            &conn,
            Profile {
                name: "scout".into(),
                ..sample()
            },
        )
        .unwrap();
        install_starters(&conn).unwrap();
        let names: Vec<_> = list(&conn).unwrap().into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["Rook", "scout", "Wren"]);
        assert_eq!(get(&conn, &mine.id).unwrap(), Some(mine));
        for p in list(&conn).unwrap() {
            delete(&conn, &p.id).unwrap();
        }
        install_starters(&conn).unwrap();
        assert!(list(&conn).unwrap().is_empty());
    }

    #[test]
    fn the_first_starters_get_a_voice_unless_edited() {
        let conn = db::open_in_memory().unwrap();
        install_starters(&conn).unwrap();
        let new = list(&conn).unwrap();
        for (i, p) in new.iter().enumerate() {
            let mut old = p.clone();
            old.system_prompt = p.prompt() + if i == 0 { "\nAnd rhyme." } else { "" };
            old.tone.clear();
            old.sample = None;
            save(&conn, old).unwrap();
        }
        db::set_setting(&conn, STARTERS_KEY, "1").unwrap();
        install_starters(&conn).unwrap();
        let now = list(&conn).unwrap();
        assert!(now[0].system_prompt.ends_with("And rhyme.") && now[0].tone.is_empty());
        assert_eq!(now[1..], new[1..]);
    }

    #[test]
    fn older_assistants_may_keep_files_too() {
        let conn = db::open_in_memory().unwrap();
        let with = |name: &str, tools: &[&str]| Profile {
            name: name.into(),
            allowed_tools: Some(tools.iter().map(|t| t.to_string()).collect()),
            ..sample()
        };
        let looks = save(&conn, with("Looks", &["library_read", "write_file"])).unwrap();
        let talks = save(&conn, with("Talks", &[])).unwrap();
        db::set_setting(&conn, STARTERS_KEY, "2").unwrap();
        install_starters(&conn).unwrap();
        let can = |id: &str| get(&conn, id).unwrap().unwrap().allows("library_save");
        assert!(can(&looks.id) && !can(&talks.id));
        assert!(
            get(&conn, &looks.id)
                .unwrap()
                .unwrap()
                .allows("library_copy")
        );
        // Once: taking it away again sticks.
        save(&conn, looks.clone()).unwrap();
        install_starters(&conn).unwrap();
        assert!(!can(&looks.id));
        assert_eq!(list(&conn).unwrap().len(), 2);
    }

    #[test]
    fn the_prompt_is_a_name_a_job_and_a_voice() {
        let mut p = sample();
        p.name = "Wren".into();
        assert_eq!(p.prompt(), "Your name is Wren. Review code.");
        p.tone = ["warm", "plain", "brief"].map(String::from).to_vec();
        p.sample = Some("I'd start there.".into());
        assert_eq!(
            p.prompt(),
            "Your name is Wren. Review code.\nYou sound warm, plain and brief. You might say: \"I'd start there.\""
        );
        p.tone.clear();
        p.sample = None;
        p.system_prompt = " ".into();
        assert_eq!(p.prompt(), "");

        let conn = db::open_in_memory().unwrap();
        p.tone = vec!["warm".into()];
        p.sample = Some(" Hello. ".into());
        p.kit = Some("writing".into());
        let saved = save(&conn, p).unwrap();
        assert_eq!(saved.sample.as_deref(), Some("Hello."));
        let kept = get(&conn, &saved.id).unwrap().unwrap();
        assert_eq!(kept.kit.as_deref(), Some("writing"));
        assert_eq!(list(&conn).unwrap(), [saved]);
    }

    #[test]
    fn starters_can_only_do_what_they_say() {
        for p in starters() {
            for tool in ["write_file", "search_replace", "run_shell", "git_commit"] {
                assert!(!p.allows(tool), "{} may {tool}", p.name);
            }
            assert!(p.allows("read_file"));
            assert_eq!(p.allows("fetch_url"), p.name == "Scout");
        }
    }

    #[test]
    fn replies_keep_the_assistant_that_wrote_them() {
        let conn = db::open_in_memory().unwrap();
        let first = save(&conn, sample()).unwrap();
        let c = db::create_conversation(&conn, None, None).unwrap();
        let say = |role: &str| db::insert_message(&conn, &c.id, role, "x", None).unwrap();
        assert!(say("assistant").speaker.is_none());
        set_for_conversation(&conn, &c.id, Some(&first.id)).unwrap();
        assert!(say("user").speaker.is_none());
        say("assistant");
        delete(&conn, &first.id).unwrap();
        say("assistant");
        let names: Vec<_> = db::list_messages(&conn, &c.id)
            .unwrap()
            .into_iter()
            .map(|m| m.speaker.map(|s| s.name))
            .collect();
        assert_eq!(names, [None, None, Some("Reviewer".to_string()), None]);
    }

    #[test]
    fn router_and_verify_fields_roundtrip_and_old_json_still_parses() {
        let conn = db::open_in_memory().unwrap();
        let saved = save(
            &conn,
            Profile {
                fast_model: Some(" ollama::fast ".into()),
                heavy_model: Some("ollama::heavy".into()),
                verify_command: Some(" npm test ".into()),
                verify_max_retries: Some(99),
                ..sample()
            },
        )
        .unwrap();
        assert_eq!(saved.fast_model.as_deref(), Some("ollama::fast"));
        assert_eq!(saved.verify_command.as_deref(), Some("npm test"));
        assert_eq!(saved.verify_max_retries, Some(10));
        assert_eq!(saved.verify_limit(), 10);
        assert_eq!(list(&conn).unwrap()[0], saved);

        let legacy: Profile = serde_json::from_str(
            r#"{"id":"1","name":"A","systemPrompt":"","model":"ollama::m","useTools":true,"allowedTools":null}"#,
        )
        .unwrap();
        assert!(legacy.fast_model.is_none());
        assert!(legacy.heavy_model.is_none());
        assert!(legacy.verify_command.is_none());
        assert!(!legacy.review_edits);
        assert_eq!(legacy.verify_limit(), 2);
    }

    #[test]
    fn review_edits_round_trips() {
        let conn = db::open_in_memory().unwrap();
        let saved = save(
            &conn,
            Profile {
                review_edits: true,
                plan_first: false,
                ..sample()
            },
        )
        .unwrap();
        assert!(saved.review_edits);
        assert!(list(&conn).unwrap()[0].review_edits);
    }

    #[test]
    fn plan_first_round_trips() {
        let conn = db::open_in_memory().unwrap();
        let saved = save(
            &conn,
            Profile {
                plan_first: true,
                ..sample()
            },
        )
        .unwrap();
        assert!(saved.plan_first);
        assert!(get(&conn, &saved.id).unwrap().unwrap().plan_first);
    }

    #[tokio::test]
    async fn a_guest_answers_one_turn_of_one_chat() {
        let conn = db::open_in_memory().unwrap();
        let host = save(&conn, sample()).unwrap();
        let guest = save(
            &conn,
            Profile {
                name: "Rook".into(),
                ..sample()
            },
        )
        .unwrap();
        let c = db::create_conversation(&conn, Some("ollama::a".into()), None).unwrap();
        let other = db::create_conversation(&conn, None, None).unwrap();
        set_for_conversation(&conn, &c.id, Some(&host.id)).unwrap();
        let name = |id: &str| for_conversation(&conn, id).unwrap().map(|p| p.name);
        with_guest(&c.id, &guest.id, async {
            assert_eq!(name(&c.id).as_deref(), Some("Rook"));
            assert_eq!(name(&other.id), None);
            let m = db::insert_message(&conn, &c.id, "assistant", "hi", None).unwrap();
            assert_eq!(m.speaker.unwrap().name, "Rook");
        })
        .await;
        with_guest(&c.id, "", async { assert_eq!(name(&c.id), None) }).await;
        assert_eq!(name(&c.id).as_deref(), Some("Reviewer"));
    }
}
