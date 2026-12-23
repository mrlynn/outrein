//! End-to-end before-and-after run on the tiny CI model.
//! Skipped unless OUTREIN_LLAMA_SERVER and OUTREIN_TEST_GGUF are set.

use std::path::PathBuf;
use std::process::Command;

#[test]
fn prove_help_lists_the_models_flag() {
    let bin = env!("CARGO_BIN_EXE_outrein");
    let output = Command::new(bin)
        .args(["prove", "--help"])
        .output()
        .expect("prove --help should start");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.status.success(), "{text}");
    assert!(text.contains("--models"), "{text}");
}

#[test]
fn prove_runs_the_tiny_model_and_writes_a_plain_report() {
    let (Some(server), Some(gguf)) = (
        std::env::var_os("OUTREIN_LLAMA_SERVER"),
        std::env::var_os("OUTREIN_TEST_GGUF"),
    ) else {
        return;
    };
    let dir = tempfile_dir();
    let models = dir.join("llm").join("models");
    std::fs::create_dir_all(&models).unwrap();
    std::fs::copy(&gguf, models.join("tiny.gguf")).unwrap();
    let out = dir.join("prove-out");
    let bin = env!("CARGO_BIN_EXE_outrein");
    let status = Command::new(bin)
        .env("OUTREIN_LLAMA_SERVER", &server)
        .args([
            "--data-dir",
            dir.to_str().unwrap(),
            "prove",
            "--models",
            "engine::tiny",
            "--suite",
            "quick",
            "--repeats",
            "1",
            "--no-bench",
            "--out",
            out.to_str().unwrap(),
        ])
        .status()
        .expect("prove should start");
    assert!(status.success(), "prove exited {status}");
    let report = std::fs::read_to_string(out.join("report.md")).unwrap();
    let evidence = std::fs::read_to_string(out.join("evidence.json")).unwrap();
    assert!(report.contains("Before and after"));
    assert!(
        report.contains("No clear difference")
            || report.contains("Adaptive passed more")
            || report.contains("Adaptive did worse"),
        "{report}"
    );
    assert!(evidence.contains("\"schema\""));
    assert!(!report.to_lowercase().contains("sample"));
}

fn tempfile_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("outrein-prove-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
