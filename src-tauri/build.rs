use std::path::Path;

fn main() {
    stub_engine_if_missing();
    tauri_build::build()
}

/// tauri-build refuses to run unless every `externalBin` exists for the target.
/// The real llama-server comes from scripts/build-llama-server.sh (the release
/// workflow runs it); without it, a small script stands in so the crate still
/// builds and tests everywhere, and the app reports the engine as missing.
fn stub_engine_if_missing() {
    let target = std::env::var("TARGET").unwrap_or_default();
    let dir = Path::new("binaries");
    println!("cargo:rerun-if-changed=binaries");
    let mut wanted = vec![dir.join(format!("llama-server-{target}"))];
    if target.ends_with("-apple-darwin") {
        wanted.push(dir.join("llama-server-universal-apple-darwin"));
    }
    for path in wanted {
        if path.exists() {
            continue;
        }
        let _ = std::fs::create_dir_all(dir);
        let stub = "#!/bin/sh\n# outrein-engine-stub\necho 'llama-server was not built: run npm run engine:build' >&2\nexit 127\n";
        if std::fs::write(&path, stub).is_ok() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
            }
            println!(
                "cargo:warning=built-in engine not built; using a stub at {} (run npm run engine:build)",
                path.display()
            );
        }
    }
}
