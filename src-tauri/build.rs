use std::path::Path;

fn main() {
    stub_engine_if_missing();
    google_secret();
    tauri_build::build()
}

/// Google wants a client secret even from an app people download, and also wants
/// it kept out of public code. So it comes from the environment, or from
/// `google.key`, which git ignores. Without it the app has no Gmail and Drive.
fn google_secret() {
    const NAME: &str = "OUTREIN_GOOGLE_SECRET";
    let file = Path::new("google.key");
    println!("cargo:rerun-if-env-changed={NAME}");
    // Cargo runs this again each time while a watched file is missing.
    if !file.exists()
        && let Ok(empty) = std::fs::File::create(file)
    {
        let _ = empty.set_modified(std::time::SystemTime::UNIX_EPOCH);
    }
    println!("cargo:rerun-if-changed={}", file.display());
    let secret = std::env::var(NAME)
        .ok()
        .or_else(|| std::fs::read_to_string(file).ok())
        .unwrap_or_default();
    let mut secret = secret.trim();
    // Easily something else that was on the clipboard. Never print it.
    if !secret.is_empty()
        && !(secret.starts_with("GOCSPX-") && !secret.contains(char::is_whitespace))
    {
        println!(
            "cargo:warning=google.key (or {NAME}) doesn't hold a Google client secret, which starts with GOCSPX-. Building without Gmail and Google Drive"
        );
        secret = "";
    }
    println!("cargo:rustc-env={NAME}={secret}");
}

/// tauri-build refuses to run unless every `externalBin` exists for the target.
/// The real programs come from scripts/build-llama-server.sh and
/// scripts/build-voices.sh (the release workflow runs them); without them a
/// small script stands in, so the crate still builds and tests everywhere,
/// and the app reports them as missing.
fn stub_engine_if_missing() {
    let target = std::env::var("TARGET").unwrap_or_default();
    let dir = Path::new("binaries");
    for (program, build) in [
        ("llama-server", "engine:build"),
        ("outrein-voices", "voices:build"),
    ] {
        let mut wanted = vec![dir.join(format!("{program}-{target}"))];
        if target.ends_with("-apple-darwin") {
            wanted.push(dir.join(format!("{program}-universal-apple-darwin")));
        }
        for path in wanted {
            println!("cargo:rerun-if-changed={}", path.display());
            if path.exists() {
                continue;
            }
            let _ = std::fs::create_dir_all(dir);
            let stub = format!(
                "#!/bin/sh\n# outrein-engine-stub\necho '{program} was not built: run npm run {build}' >&2\nexit 127\n"
            );
            if std::fs::write(&path, stub).is_ok() {
                // Cargo rebuilds the app when a watched file is newer than this
                // run, so a new stub made the next command build it all again.
                if let Ok(file) = std::fs::File::options().write(true).open(&path) {
                    let _ = file.set_modified(std::time::SystemTime::UNIX_EPOCH);
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
                }
                println!(
                    "cargo:warning={program} not built; using a stub at {} (run npm run {build})",
                    path.display()
                );
            }
        }
    }
}
