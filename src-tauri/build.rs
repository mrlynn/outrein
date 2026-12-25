use std::path::Path;

fn main() {
    stub_engine_if_missing();
    tauri_build::build()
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
