//! Every test works in a folder of its own under the system's temp folder.

use super::switch::{self, PATIENCE, Why, saved_dir};
use super::*;
use crate::mcp::ServerConfig;
use serde_json::json;

/// `<temp>/data`, with the kinds of things a person's folder holds.
struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        let home = Self(std::env::temp_dir().join(format!("oh-backup-{}", uuid::Uuid::new_v4())));
        std::fs::create_dir_all(home.data()).unwrap();
        home
    }

    fn filled() -> Self {
        let home = Self::new();
        let conn = home.db();
        chat(&conn, "Tomatoes");
        db::set_setting(&conn, "auto_titles", "off").unwrap();
        home.write("wikis/p1/pages/soil.md", "Loam.");
        home.write("assistants/wren/files/style.md", "Plain.");
        home.write("scratch/c1/run.sh", "#!/bin/sh");
        home.write("llm/models/big.gguf", "weights");
        home.write("worktrees/thread/a.txt", "work");
        home.write("activity/x.json", "{}");
        home.write("roost/notes/x.json", "{}");
        home.write("secrets.json", "{\"a\":\"file-secret\"}");
        std::fs::create_dir_all(home.data().join("scratch/c1/.git/refs/heads")).unwrap();
        home
    }

    fn data(&self) -> PathBuf {
        self.0.join("data")
    }
    fn file(&self) -> PathBuf {
        self.0.join("mine.outreinbackup")
    }
    fn db(&self) -> Connection {
        db::open(&self.data().join(DB_FILE)).unwrap()
    }
    fn write(&self, rel: &str, text: &str) {
        let path = self.data().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    fn text(&self, rel: &str) -> Option<String> {
        std::fs::read_to_string(self.data().join(rel)).ok()
    }
    fn save(&self) -> AppResult<Summary> {
        let look = json!({"look": "dark"});
        watched(|w| save(&self.data(), &self.file(), Some(&look), Vec::new(), w))
    }
    fn check(&self) -> AppResult<Summary> {
        watched(|w| check(&self.file(), &self.data(), w))
    }
    fn restore(&self, from: &Path) -> AppResult<Summary> {
        watched(|w| switch::restore(&self.data(), from, Some(&json!({"look": "light"})), w))
    }
    fn settle(&self) {
        switch::settle(&self.data(), Duration::ZERO, true);
    }
    fn titles(&self) -> Vec<String> {
        let conn = self.db();
        let mut stmt = conn
            .prepare("SELECT title FROM conversations ORDER BY title")
            .unwrap();
        let rows = stmt.query_map([], |r| r.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    }
    fn no_leftovers(&self) {
        let left: Vec<_> = std::fs::read_dir(saved_dir(&self.data()))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().into_string().unwrap())
            .filter(|n| n.starts_with("tmp-") || n.starts_with("staged-") || n == "pending.json")
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn watched<T>(work: impl FnOnce(&mut Watch) -> T) -> T {
    let cancel = AtomicBool::new(false);
    work(&mut Watch {
        cancel: &cancel,
        on: &mut |_| {},
    })
}

fn chat(conn: &Connection, title: &str) -> String {
    let c = db::create_conversation(conn, None, None).unwrap();
    conn.execute(
        "UPDATE conversations SET title = ?2 WHERE id = ?1",
        [&c.id, title],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO messages (id, conversation_id, role, content, created_at)
         VALUES (?1, ?2, 'user', 'hello there', '2026-01-01')",
        [&uuid::Uuid::new_v4().to_string(), &c.id],
    )
    .unwrap();
    c.id
}

fn message(r: AppResult<impl Sized>) -> String {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => e.to_string(),
    }
}

/// Rewrites one entry of a zip, or drops it when `with` is `None`.
fn tamper(path: &Path, name: &str, with: Option<&[u8]>) {
    let mut from = ZipArchive::new(File::open(path).unwrap()).unwrap();
    let out = path.with_extension("tampered");
    let mut to = ZipWriter::new(File::create(&out).unwrap());
    for i in 0..from.len() {
        let mut e = from.by_index(i).unwrap();
        let this = e.name().to_string();
        let mut bytes = Vec::new();
        e.read_to_end(&mut bytes).unwrap();
        if this == name {
            match with {
                Some(new) => bytes = new.to_vec(),
                None => continue,
            }
        }
        to.start_file(this, SimpleFileOptions::default()).unwrap();
        to.write_all(&bytes).unwrap();
    }
    to.finish().unwrap();
    std::fs::rename(out, path).unwrap();
}

fn manifest_of(path: &Path) -> serde_json::Value {
    let mut zip = ZipArchive::new(File::open(path).unwrap()).unwrap();
    serde_json::from_reader(zip.by_name(MANIFEST).unwrap()).unwrap()
}

fn edit_manifest(path: &Path, edit: impl FnOnce(&mut serde_json::Value)) {
    let mut m = manifest_of(path);
    edit(&mut m);
    tamper(path, MANIFEST, Some(m.to_string().as_bytes()));
}

#[test]
fn a_backup_restores_on_another_mac() {
    let one = Home::filled();
    let inside = one.data().join("scratch/c1").display().to_string();
    let id = chat(&one.db(), "Inside");
    one.db()
        .execute(
            "UPDATE conversations SET workspace = ?2 WHERE id = ?1",
            [&id, &inside],
        )
        .unwrap();
    one.db()
        .execute(
            "INSERT INTO projects (id, name, workspace, created_at, updated_at)
             VALUES ('p1', 'Garden', '/nowhere/garden', '2026', '2026')",
            [],
        )
        .unwrap();
    let saved = one.save().unwrap();
    assert_eq!((saved.counts.chats, saved.counts.messages), (2, 2));

    let two = Home::new();
    chat(&two.db(), "Already here");
    two.restore(&one.file()).unwrap();
    // Nothing changes until the next start.
    assert_eq!(two.titles(), ["Already here"]);
    two.settle();

    assert_eq!(two.titles(), ["Inside", "Tomatoes"]);
    assert_eq!(two.text("wikis/p1/pages/soil.md").unwrap(), "Loam.");
    assert_eq!(
        two.text("assistants/wren/files/style.md").unwrap(),
        "Plain."
    );
    assert!(two.data().join("scratch/c1/.git/refs/heads").is_dir());
    let setting = db::get_setting(&two.db(), "auto_titles").unwrap();
    assert_eq!(setting.as_deref(), Some("off"));
    // A path into the old folder follows; one outside it is reported.
    let workspace: String = two
        .db()
        .query_row(
            "SELECT workspace FROM conversations WHERE id = ?1",
            [&id],
            |r| r.get(0),
        )
        .unwrap();
    let moved = two.data().join("scratch/c1").display().to_string();
    assert_eq!(workspace, moved);
    let report = switch::report(&two.data()).unwrap();
    assert_eq!(report.what, "restored");
    assert_eq!(report.missing_folders, ["/nowhere/garden"]);
    let look = switch::interface(&two.data()).unwrap();
    assert_eq!(look, json!({"look": "dark"}));
    two.no_leftovers();

    // What was there is set aside, and comes back whole.
    let asides = switch::asides(&two.data());
    assert_eq!(asides.len(), 1);
    assert_eq!((asides[0].why, asides[0].counts.chats), (Why::Restore, 1));
    switch::bring_back(&two.data(), &asides[0].id, None).unwrap();
    two.settle();
    assert_eq!(two.titles(), ["Already here"]);
    let look = switch::interface(&two.data()).unwrap();
    assert_eq!(look, json!({"look": "light"}));
    let asides = switch::asides(&two.data());
    assert_eq!((asides.len(), asides[0].why), (1, Why::Back));
    two.no_leftovers();
}

#[test]
fn models_working_copies_and_keys_stay_out() {
    let home = Home::filled();
    let conn = home.db();
    let backends = json!([{
        "id": "x", "name": "Work server", "apiKey": "key-in-settings",
        "baseUrl": "http://me:url-password@host/v1",
    }]);
    db::set_setting(&conn, "backends", &backends.to_string()).unwrap();
    let server = ServerConfig {
        id: uuid::Uuid::new_v4().to_string(),
        name: "Tickets".into(),
        command: "npx".into(),
        args: ["-y", "tickets", "--api-key", "key-in-args"]
            .map(String::from)
            .to_vec(),
        env: [
            ("TICKETS_PAT".to_string(), "key-in-env".to_string()),
            ("PORT".to_string(), "80".to_string()),
        ]
        .into(),
        enabled: true,
        url: None,
        headers: [("X-Whatever".to_string(), "key-in-header".to_string())].into(),
        auth_token: None,
    };
    db::insert_mcp_server(&conn, &server).unwrap();
    let summary = home.save().unwrap();
    assert!(summary.keys.contains(&"Work server".to_string()));
    assert!(summary.keys.contains(&"Tickets".to_string()));

    let mut zip = ZipArchive::new(File::open(home.file()).unwrap()).unwrap();
    for i in 0..zip.len() {
        let mut e = zip.by_index(i).unwrap();
        let name = e.name().to_string();
        for out in ["llm", "worktrees", "activity", "roost", "secrets.json"] {
            assert!(!name.starts_with(&format!("files/{out}")), "{name}");
        }
        let mut bytes = Vec::new();
        e.read_to_end(&mut bytes).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        for secret in [
            "key-in-settings",
            "url-password",
            "key-in-args",
            "key-in-env",
            "key-in-header",
            "file-secret",
        ] {
            assert!(!text.contains(secret), "{secret} is in {name}");
        }
    }

    // The same Mac still has them, so nothing needs to be typed again.
    home.restore(&home.file()).unwrap();
    home.settle();
    let keys = switch::report(&home.data()).unwrap().keys;
    assert!(keys.is_empty(), "{keys:?}");
    let back = &db::list_mcp_servers(&home.db()).unwrap()[0];
    assert_eq!((&back.args, &back.env), (&server.args, &server.env));
    assert!(back.enabled);
    let raw = db::get_setting(&home.db(), "backends").unwrap().unwrap();
    let now: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(now, backends);
    // Models and working copies stay with the data in use.
    assert_eq!(home.text("llm/models/big.gguf").unwrap(), "weights");
    assert_eq!(home.text("worktrees/thread/a.txt").unwrap(), "work");

    // Another Mac doesn't, so it names them and leaves the connection off.
    let two = Home::new();
    two.db();
    two.restore(&home.file()).unwrap();
    two.settle();
    let mut keys = switch::report(&two.data()).unwrap().keys;
    keys.sort();
    assert_eq!(keys, ["Tickets", "Work server"]);
    assert!(!db::list_mcp_servers(&two.db()).unwrap()[0].enabled);
}

#[test]
fn a_damaged_backup_is_found_and_changes_nothing() {
    let home = Home::filled();
    home.save().unwrap();
    home.check().unwrap();
    let file = home.file();
    let good = std::fs::read(&file).unwrap();
    let mut broken = Vec::new();
    ZipArchive::new(File::open(&file).unwrap())
        .unwrap()
        .by_name(DB_FILE)
        .unwrap()
        .read_to_end(&mut broken)
        .unwrap();
    broken[4096 * 3..4096 * 4].fill(0x5a);

    type Damage<'a> = Box<dyn Fn() + 'a>;
    let cases: Vec<(&str, Damage)> = vec![
        (
            "changed",
            Box::new(|| tamper(&file, "files/wikis/p1/pages/soil.md", Some(b"Sand."))),
        ),
        (
            "match its list",
            Box::new(|| tamper(&file, "files/scratch/c1/run.sh", None)),
        ),
        (
            "isn't an Outrein backup",
            Box::new(|| std::fs::write(&file, &good[..good.len() / 2]).unwrap()),
        ),
        (
            "isn't an Outrein backup",
            Box::new(|| std::fs::write(&file, "hello").unwrap()),
        ),
        (
            "newer Outrein",
            Box::new(|| {
                edit_manifest(&file, |m| m["schema"] = json!(db::MIGRATIONS.len() + 1));
            }),
        ),
        (
            // The list agrees with the file, but the database is broken.
            "database",
            Box::new(|| {
                tamper(&file, DB_FILE, Some(&broken));
                edit_manifest(&file, |m| {
                    let all = m["entries"].as_array_mut().unwrap();
                    let e = all.iter_mut().find(|e| e["name"] == DB_FILE).unwrap();
                    e["sha256"] = json!(format!("{:x}", Sha256::digest(&broken)));
                });
            }),
        ),
    ];
    for (says, damage) in &cases {
        std::fs::write(&file, &good).unwrap();
        damage();
        let why = message(home.check());
        assert!(why.contains(says), "expected “{says}” in “{why}”");
        message(home.restore(&file));
        home.settle();
        assert_eq!(home.titles(), ["Tomatoes"]);
        assert!(switch::asides(&home.data()).is_empty());
        home.no_leftovers();
    }
}

#[test]
fn a_backup_cannot_write_outside_the_data_folder() {
    let home = Home::filled();
    home.save().unwrap();
    let file = home.file();
    let good = std::fs::read(&file).unwrap();
    for name in [
        "files/../../escaped.txt",
        "files//escaped.txt",
        "files/secrets.json",
        "files/outrein.db-wal",
        "elsewhere.txt",
    ] {
        std::fs::write(&file, &good).unwrap();
        edit_manifest(&file, |m| {
            m["entries"].as_array_mut().unwrap().push(json!({
                "name": name, "bytes": 1, "mode": 420, "modified": 0,
                "sha256": format!("{:x}", Sha256::digest(b"x")),
            }));
        });
        let open = File::options().read(true).write(true).open(&file).unwrap();
        let mut zip = ZipWriter::new_append(open).unwrap();
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(b"x").unwrap();
        zip.finish().unwrap();
        let why = message(home.restore(&file));
        assert!(why.contains("unexpected file"), "{name}: {why}");
    }
    std::fs::write(&file, &good).unwrap();
    edit_manifest(&file, |m| {
        m["links"] = json!([{"path": "scratch/out", "target": "../../.."}]);
    });
    assert!(message(home.restore(&file)).contains("unexpected file"));
    assert!(!home.0.join("escaped.txt").exists());
}

#[test]
fn links_inside_the_folder_survive_and_others_are_named() {
    assert!(stays_inside("plugins/a/.bin/x", "../pkg/cli.js"));
    assert!(!stays_inside("scratch/x", "/etc/hosts"));
    assert!(!stays_inside("scratch/x", "../../up"));
    assert!(!stays_inside("scratch/x", "a/../../../up"));
    #[cfg(unix)]
    {
        let home = Home::filled();
        std::os::unix::fs::symlink("run.sh", home.data().join("scratch/c1/go")).unwrap();
        std::os::unix::fs::symlink("/etc/hosts", home.data().join("scratch/c1/out")).unwrap();
        assert_eq!(home.save().unwrap().skipped, ["scratch/c1/out"]);
        home.restore(&home.file()).unwrap();
        home.settle();
        assert_eq!(home.text("scratch/c1/go").unwrap(), "#!/bin/sh");
    }
}

#[test]
fn stopping_a_backup_keeps_the_one_before() {
    let home = Home::filled();
    home.save().unwrap();
    let before = std::fs::read(home.file()).unwrap();
    let cancel = AtomicBool::new(true);
    let mut watch = Watch {
        cancel: &cancel,
        on: &mut |_| {},
    };
    let stopped = save(&home.data(), &home.file(), None, Vec::new(), &mut watch);
    assert!(message(stopped).contains("Stopped"));
    assert_eq!(std::fs::read(home.file()).unwrap(), before);
    // The data, what is beside it, and the backup.
    assert_eq!(std::fs::read_dir(&home.0).unwrap().count(), 3);
    home.no_leftovers();
}

#[test]
fn a_backup_does_not_go_into_the_folder_it_saves() {
    let home = Home::filled();
    let inside = home.data().join("wikis/b.outreinbackup");
    let r = watched(|w| save(&home.data(), &inside, None, Vec::new(), w));
    assert!(message(r).contains("outside Outrein's own folder"));
}

#[test]
fn fresh_waits_for_a_checked_backup_of_everything() {
    let home = Home::filled();
    let look = json!({"a": "1"});
    let fresh = || switch::fresh(&home.data(), &home.db(), false, Some(&look));
    assert!(message(fresh()).contains("Make a backup first"));
    home.save().unwrap();
    // A chat since then isn't in it.
    chat(&home.db(), "Newer");
    assert!(message(fresh()).contains("Something changed"));
    home.save().unwrap();
    std::fs::rename(home.file(), home.0.join("moved")).unwrap();
    assert!(message(fresh()).contains("moved, changed or deleted"));
    std::fs::write(home.file(), "short").unwrap();
    assert!(message(fresh()).contains("moved, changed or deleted"));
    home.save().unwrap();

    fresh().unwrap();
    assert_eq!(home.titles().len(), 2, "not before the next start");
    home.settle();
    assert!(home.titles().is_empty());
    assert_eq!(home.text("wikis/p1/pages/soil.md"), None);
    assert_eq!(home.text("llm/models/big.gguf"), None);
    assert_eq!(switch::interface(&home.data()).unwrap(), json!({}));
    assert!(crate::secrets::scope_of(&home.data()).is_some());

    chat(&home.db(), "Trying it out");
    let id = switch::asides(&home.data())[0].id.clone();
    switch::bring_back(&home.data(), &id, Some(&json!({}))).unwrap();
    home.settle();
    assert_eq!(home.titles(), ["Newer", "Tomatoes"]);
    assert_eq!(home.text("llm/models/big.gguf").unwrap(), "weights");
    assert_eq!(
        home.text("secrets.json").unwrap(),
        "{\"a\":\"file-secret\"}"
    );
    assert_eq!(switch::interface(&home.data()).unwrap(), look);
    assert_eq!(crate::secrets::scope_of(&home.data()), None);
}

#[test]
fn kept_models_go_along_and_come_back() {
    let home = Home::filled();
    home.save().unwrap();
    switch::fresh(&home.data(), &home.db(), true, None).unwrap();
    home.settle();
    assert_eq!(home.text("llm/models/big.gguf").unwrap(), "weights");
    assert_eq!(home.text("worktrees/thread/a.txt"), None);
    let id = switch::asides(&home.data())[0].id.clone();
    switch::bring_back(&home.data(), &id, None).unwrap();
    home.settle();
    assert_eq!(home.text("llm/models/big.gguf").unwrap(), "weights");
    assert_eq!(home.text("worktrees/thread/a.txt").unwrap(), "work");
}

#[test]
fn a_folder_in_use_is_left_alone() {
    let home = Home::filled();
    home.save().unwrap();
    switch::fresh(&home.data(), &home.db(), false, None).unwrap();
    let held = switch::hold(&home.data()).unwrap();
    // A command in a terminal leaves it for later.
    switch::settle(&home.data(), Duration::ZERO, false);
    assert_eq!(home.titles(), ["Tomatoes"]);
    assert!(switch::report(&home.data()).is_none());
    // The app says so and drops it.
    home.settle();
    assert_eq!(home.titles(), ["Tomatoes"]);
    let report = switch::report(&home.data()).unwrap();
    assert_eq!(report.what, "failed");
    assert!(report.message.contains("nothing was changed"));
    home.no_leftovers();
    drop(held);
    home.settle();
    assert_eq!(home.titles(), ["Tomatoes"]);
}

#[test]
fn waits_for_the_process_before_it() {
    let home = Home::filled();
    home.save().unwrap();
    switch::fresh(&home.data(), &home.db(), false, None).unwrap();
    let held = switch::hold(&home.data()).unwrap();
    let ends = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        drop(held);
    });
    switch::settle(&home.data(), PATIENCE, true);
    ends.join().unwrap();
    assert!(home.titles().is_empty());
}

#[test]
fn a_switch_cut_off_halfway_is_finished_by_the_next_start() {
    let home = Home::filled();
    home.save().unwrap();
    switch::fresh(&home.data(), &home.db(), true, None).unwrap();
    // What a crash after the first rename leaves.
    let saved = saved_dir(&home.data());
    let raw = std::fs::read(saved.join("pending.json")).unwrap();
    let pending: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    let id = pending["id"].as_str().unwrap();
    std::fs::write(
        saved.join(format!("{id}.json")),
        pending["note"].to_string(),
    )
    .unwrap();
    std::fs::rename(home.data(), saved.join(id)).unwrap();
    home.settle();
    assert!(home.titles().is_empty());
    assert_eq!(home.text("llm/models/big.gguf").unwrap(), "weights");
    assert_eq!(switch::asides(&home.data())[0].counts.chats, 1);
    home.no_leftovers();
}

#[test]
fn a_lost_target_leaves_the_data_in_place() {
    let home = Home::filled();
    home.save().unwrap();
    switch::fresh(&home.data(), &home.db(), true, None).unwrap();
    let saved = saved_dir(&home.data());
    let raw = std::fs::read(saved.join("pending.json")).unwrap();
    let pending: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    let target = saved.join(pending["target"].as_str().unwrap());
    std::fs::rename(target, home.0.join("lost")).unwrap();
    home.settle();
    assert_eq!(home.titles(), ["Tomatoes"]);
    assert_eq!(switch::report(&home.data()).unwrap().what, "failed");
    assert!(switch::asides(&home.data()).is_empty());
}

#[test]
fn only_forgetting_deletes_and_only_what_was_set_aside() {
    let home = Home::filled();
    home.save().unwrap();
    switch::fresh(&home.data(), &home.db(), false, None).unwrap();
    home.settle();
    for bad in ["", ".", "..", "../data", "staged-x"] {
        message(switch::forget(&home.data(), bad));
    }
    assert!(home.data().is_dir());
    let id = switch::asides(&home.data())[0].id.clone();
    switch::bring_back(&home.data(), &id, None).unwrap();
    assert!(message(switch::forget(&home.data(), &id)).contains("about to use"));
    home.settle();
    let id = switch::asides(&home.data())[0].id.clone();
    switch::forget(&home.data(), &id).unwrap();
    assert!(switch::asides(&home.data()).is_empty());
    assert_eq!(home.titles(), ["Tomatoes"]);
    home.check().unwrap();
}

#[test]
fn a_backup_from_an_older_outrein_is_brought_up_to_date() {
    let home = Home::new();
    {
        let conn = Connection::open(home.data().join(DB_FILE)).unwrap();
        db::migrate_to(&conn, 47).unwrap();
        conn.execute(
            "INSERT INTO conversations (id, title, created_at, updated_at)
             VALUES ('c', 'Old', '1', '1')",
            [],
        )
        .unwrap();
    }
    home.save().unwrap();
    let two = Home::new();
    two.db();
    two.restore(&home.file()).unwrap();
    two.settle();
    assert_eq!(two.titles(), ["Old"]);
    assert_eq!(schema(&two.db()).unwrap(), db::MIGRATIONS.len());
}
