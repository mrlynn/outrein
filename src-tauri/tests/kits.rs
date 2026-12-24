//! Job kits through the real binary. The run needs the tiny CI model and is
//! skipped unless OUTREIN_LLAMA_SERVER and OUTREIN_TEST_GGUF are set.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

fn outrein(data: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_outrein"))
        .arg("--data-dir")
        .arg(data)
        .args(args)
        .output()
        .expect("outrein should start")
}

fn result(output: &Output) -> Value {
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().last().unwrap_or_default();
    serde_json::from_str(line)
        .unwrap_or_else(|e| panic!("{e}: {text}\n{}", String::from_utf8_lossy(&output.stderr)))
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("outrein-kits-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn lists_the_five_kits_and_finds_no_faults() {
    let data = temp("list");
    let kits = result(&outrein(&data, &["kits", "list"]));
    assert_eq!(kits["result"].as_array().unwrap().len(), 5, "{kits}");
    let check = outrein(&data, &["kits", "check"]);
    assert_eq!(check.status.code(), Some(0), "{}", result(&check));
    let _ = std::fs::remove_dir_all(&data);
}

#[test]
fn runs_a_job_on_the_tiny_model_and_carries_on() {
    let (Some(_), Some(gguf)) = (
        std::env::var_os("OUTREIN_LLAMA_SERVER"),
        std::env::var_os("OUTREIN_TEST_GGUF"),
    ) else {
        return;
    };
    let data = temp("run");
    let models = data.join("llm").join("models");
    std::fs::create_dir_all(&models).unwrap();
    std::fs::copy(&gguf, models.join("tiny.gguf")).unwrap();
    let out = data.join("out");
    let run = |repeats: &str| {
        let output = outrein(
            &data,
            &[
                "kits",
                "run",
                "-m",
                "engine::tiny",
                "-k",
                "writing",
                "-j",
                "subject-lines",
                "--repeats",
                repeats,
                "--out",
                out.to_str().unwrap(),
            ],
        );
        assert!(output.status.success(), "{}", result(&output));
        let saved = std::fs::read_to_string(out.join("results.json")).unwrap();
        serde_json::from_str::<Value>(&saved).unwrap()
    };
    let first = run("1");
    assert_eq!(first["trials"].as_array().unwrap().len(), 1, "{first}");
    let second = run("2");
    assert_eq!(second["trials"].as_array().unwrap().len(), 2, "{second}");
    assert_eq!(second["trials"][0], first["trials"][0]);

    let auto = data.join("auto");
    let output = outrein(
        &data,
        &[
            "kits",
            "run",
            "-m",
            "auto",
            "-j",
            "subject-lines",
            "--repeats",
            "1",
            "--out",
            auto.to_str().unwrap(),
        ],
    );
    assert!(output.status.success(), "{}", result(&output));
    let saved = std::fs::read_to_string(auto.join("results.json")).unwrap();
    let saved: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(saved["trials"][0]["model"], "auto", "{saved}");
    assert_eq!(saved["trials"][0]["picked"], "engine::tiny", "{saved}");

    // A relative bench path has to survive the move to the job's folder.
    let coding = data.join("coding");
    let output = outrein(
        &data,
        &[
            "kits",
            "run",
            "-m",
            "engine::tiny",
            "-j",
            "fix-discount",
            "--repeats",
            "1",
            "--bench",
            "../bench",
            "--out",
            coding.to_str().unwrap(),
        ],
    );
    assert!(output.status.success(), "{}", result(&output));
    let saved = std::fs::read_to_string(coding.join("results.json")).unwrap();
    assert!(!saved.contains("Cannot find module"), "{saved}");
    let saved: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(saved["trials"].as_array().unwrap().len(), 1, "{saved}");

    // A first chat has no folder. Its scratch folder goes when the job is done.
    let first_day = data.join("first-day");
    let output = outrein(
        &data,
        &[
            "kits",
            "run",
            "-m",
            "engine::tiny",
            "-k",
            "starter",
            "-j",
            "hello",
            "--repeats",
            "1",
            "--out",
            first_day.to_str().unwrap(),
        ],
    );
    assert!(output.status.success(), "{}", result(&output));
    let saved = std::fs::read_to_string(first_day.join("results.json")).unwrap();
    let saved: Value = serde_json::from_str(&saved).unwrap();
    assert!(saved["trials"][0]["error"].is_null(), "{saved}");
    let left = std::fs::read_dir(data.join("scratch")).map_or(0, |d| d.count());
    assert_eq!(left, 0);

    let report = std::fs::read_to_string(out.join("results.md")).unwrap();
    assert!(report.contains("Writing and communication"), "{report}");
    let chats = result(&outrein(&data, &["list", "chats"]));
    assert_eq!(chats["result"].as_array().map(Vec::len), Some(0), "{chats}");
    let _ = std::fs::remove_dir_all(&data);
}
