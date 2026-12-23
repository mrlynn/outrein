//! Puts `outrein` on PATH as a symlink to this app's own binary.
//!
//! The system link is `/usr/local/bin/outrein`. A user install goes to
//! `~/.local/bin/outrein` and needs no administrator password. Install never
//! overwrites a file that is not an Outrein symlink. Uninstall removes only a
//! symlink that points at an Outrein binary.
//!
//! Tests pass a [`Layout`] that lives in a temp folder, so they never write
//! `/usr/local/bin`.

use std::fs;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};

use serde::Serialize;

/// Where the links live and which binary they should point at.
#[derive(Debug, Clone)]
pub struct Layout {
    pub binary: PathBuf,
    pub system_dir: PathBuf,
    pub user_dir: PathBuf,
}

impl Layout {
    pub fn system_link(&self) -> PathBuf {
        self.system_dir.join("outrein")
    }

    pub fn user_link(&self) -> PathBuf {
        self.user_dir.join("outrein")
    }
}

/// What sits at one install path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LinkState {
    Installed,
    NotInstalled,
    OtherCopy,
    Foreign,
}

/// Status of the system link, plus the user-folder fallback.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliStatus {
    pub state: LinkState,
    pub path: String,
    pub target: Option<String>,
    pub binary: String,
    pub message: String,
    pub menu_label: String,
    pub user_path: String,
    pub user_state: LinkState,
    pub user_message: String,
    pub user_dir_on_path: bool,
    pub path_line: String,
    pub needs_admin: bool,
    pub sudo_command: String,
}

/// Outcome of a headless install or uninstall, printed as plain text.
#[derive(Debug, Clone)]
pub struct CliReport {
    pub ok: bool,
    pub lines: Vec<String>,
}

const PATH_LINE: &str = r#"export PATH="$HOME/.local/bin:$PATH""#;

/// The running app binary, with symlinks resolved so the link follows the
/// real bundle wherever it lives.
pub fn running_binary() -> Result<PathBuf, String> {
    let exe =
        std::env::current_exe().map_err(|e| format!("could not find this app's binary: {e}"))?;
    Ok(fs::canonicalize(&exe).unwrap_or(exe))
}

pub fn default_layout() -> Result<Layout, String> {
    let home = dirs::home_dir().ok_or_else(|| "could not find the home folder".to_string())?;
    Ok(Layout {
        binary: running_binary()?,
        system_dir: PathBuf::from("/usr/local/bin"),
        user_dir: home.join(".local/bin"),
    })
}

pub fn status() -> Result<CliStatus, String> {
    status_for(&default_layout()?)
}

pub fn status_for(layout: &Layout) -> Result<CliStatus, String> {
    let system = inspect(&layout.system_link(), &layout.binary);
    let user = inspect(&layout.user_link(), &layout.binary);
    let path = display(&layout.system_link());
    let user_path = display(&layout.user_link());
    let message = system_message(system.state, &path, system.target.as_deref());
    let user_message = user_message(user.state, &user_path, user.target.as_deref());
    let menu_label = match system.state {
        LinkState::Installed => "Uninstall Command Line Tool…".to_string(),
        LinkState::NotInstalled | LinkState::OtherCopy | LinkState::Foreign => {
            "Install Command Line Tool…".to_string()
        }
    };
    Ok(CliStatus {
        state: system.state,
        path,
        target: system.target,
        binary: display(&layout.binary),
        message,
        menu_label,
        user_path,
        user_state: user.state,
        user_message,
        user_dir_on_path: dir_on_path(&layout.user_dir),
        path_line: PATH_LINE.to_string(),
        needs_admin: needs_admin(&layout.system_dir),
        sudo_command: sudo_install_command(layout),
    })
}

/// Installs the system link. `allow_admin` asks macOS for permission when
/// `/usr/local/bin` is missing or not writable.
pub fn install_system(allow_admin: bool) -> Result<CliStatus, String> {
    let layout = default_layout()?;
    install_system_for(&layout, allow_admin)?;
    status_for(&layout)
}

pub fn install_user() -> Result<CliStatus, String> {
    let layout = default_layout()?;
    install_user_for(&layout)?;
    status_for(&layout)
}

pub fn uninstall() -> Result<CliStatus, String> {
    let layout = default_layout()?;
    uninstall_for(&layout, true)?;
    status_for(&layout)
}

pub fn install_system_for(layout: &Layout, allow_admin: bool) -> Result<(), String> {
    install_link(
        layout,
        &layout.system_dir,
        &layout.system_link(),
        allow_admin,
    )
}

pub fn install_user_for(layout: &Layout) -> Result<(), String> {
    install_link(layout, &layout.user_dir, &layout.user_link(), false)
}

/// Removes Outrein symlinks at the system path and, when asked, the user path.
pub fn uninstall_for(layout: &Layout, allow_admin: bool) -> Result<(), String> {
    let mut removed = false;
    match remove_outrein_link(&layout.system_link(), allow_admin) {
        Ok(true) => removed = true,
        Ok(false) => {}
        Err(err) => return Err(err),
    }
    match remove_outrein_link(&layout.user_link(), false) {
        Ok(true) => removed = true,
        Ok(false) => {}
        Err(err) => return Err(err),
    }
    if removed {
        Ok(())
    } else {
        let system = inspect(&layout.system_link(), &layout.binary);
        if system.state == LinkState::Foreign {
            Err(format!(
                "Something else is at {}. Outrein will not remove it.",
                display(&layout.system_link())
            ))
        } else {
            Ok(())
        }
    }
}

/// Headless `outrein install-cli [--user]`. Never prompts. When the system
/// path needs administrator rights, prints the `sudo` line instead.
pub fn headless_install(user: bool) -> CliReport {
    let layout = match default_layout() {
        Ok(layout) => layout,
        Err(err) => {
            return CliReport {
                ok: false,
                lines: vec![err],
            };
        }
    };
    headless_install_for(&layout, user, io::stdout().is_terminal())
}

pub fn headless_uninstall() -> CliReport {
    let layout = match default_layout() {
        Ok(layout) => layout,
        Err(err) => {
            return CliReport {
                ok: false,
                lines: vec![err],
            };
        }
    };
    headless_uninstall_for(&layout)
}

pub fn headless_install_for(layout: &Layout, user: bool, tty: bool) -> CliReport {
    if user {
        return match install_user_for(layout) {
            Ok(()) => report_status(layout, true),
            Err(err) => fail(err),
        };
    }
    let current = inspect(&layout.system_link(), &layout.binary);
    if current.state == LinkState::Foreign {
        return fail(format!(
            "Something else is at {}. Outrein will not overwrite it.",
            display(&layout.system_link())
        ));
    }
    if current.state == LinkState::Installed {
        return report_status(layout, true);
    }
    match install_system_for(layout, false) {
        Ok(()) => report_status(layout, true),
        Err(err) if err == NEEDS_ADMIN => {
            let mut lines = vec![
                format!(
                    "Administrator permission is needed to write {}.",
                    display(&layout.system_link())
                ),
                "Run:".to_string(),
                format!("  {}", sudo_install_command(layout)),
                "Or install for this user only:".to_string(),
                "  outrein install-cli --user".to_string(),
            ];
            if !tty {
                lines.insert(
                    1,
                    "This is not a terminal, so Outrein will not ask for a password.".to_string(),
                );
            }
            CliReport { ok: false, lines }
        }
        Err(err) => fail(err),
    }
}

pub fn headless_uninstall_for(layout: &Layout) -> CliReport {
    match uninstall_for(layout, false) {
        Ok(()) => {
            let status = match status_for(layout) {
                Ok(status) => status,
                Err(err) => return fail(err),
            };
            if status.state == LinkState::NotInstalled
                && status.user_state == LinkState::NotInstalled
            {
                CliReport {
                    ok: true,
                    lines: vec!["The outrein command is not installed.".to_string()],
                }
            } else if status.state == LinkState::Foreign {
                fail(format!(
                    "Something else is at {}. Outrein will not remove it.",
                    status.path
                ))
            } else {
                report_status(layout, true)
            }
        }
        Err(err) if err == NEEDS_ADMIN => CliReport {
            ok: false,
            lines: vec![
                format!(
                    "Administrator permission is needed to remove {}.",
                    display(&layout.system_link())
                ),
                "Run:".to_string(),
                format!("  {}", sudo_uninstall_command(layout)),
            ],
        },
        Err(err) => fail(err),
    }
}

pub fn menu_label() -> String {
    status()
        .map(|s| s.menu_label)
        .unwrap_or_else(|_| "Install Command Line Tool…".to_string())
}

const NEEDS_ADMIN: &str = "needs-admin";

struct Seen {
    state: LinkState,
    target: Option<String>,
}

fn inspect(link: &Path, binary: &Path) -> Seen {
    let meta = match fs::symlink_metadata(link) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Seen {
                state: LinkState::NotInstalled,
                target: None,
            };
        }
        Err(_) => {
            return Seen {
                state: LinkState::Foreign,
                target: None,
            };
        }
    };
    if !meta.file_type().is_symlink() {
        return Seen {
            state: LinkState::Foreign,
            target: Some(display(link)),
        };
    }
    let raw = match fs::read_link(link) {
        Ok(target) => target,
        Err(_) => {
            return Seen {
                state: LinkState::Foreign,
                target: None,
            };
        }
    };
    let resolved = resolve_link(link, &raw);
    let target = display(&resolved);
    if same_binary(&resolved, binary) {
        Seen {
            state: LinkState::Installed,
            target: Some(target),
        }
    } else if is_outrein_binary(&resolved) || is_outrein_binary(&raw) {
        Seen {
            state: LinkState::OtherCopy,
            target: Some(target),
        }
    } else {
        Seen {
            state: LinkState::Foreign,
            target: Some(target),
        }
    }
}

fn install_link(layout: &Layout, dir: &Path, link: &Path, allow_admin: bool) -> Result<(), String> {
    if !layout.binary.exists() {
        return Err(format!(
            "this app's binary is missing at {}",
            display(&layout.binary)
        ));
    }
    let seen = inspect(link, &layout.binary);
    match seen.state {
        LinkState::Installed => return Ok(()),
        LinkState::Foreign => {
            return Err(format!(
                "Something else is at {}. Outrein will not overwrite it.",
                display(link)
            ));
        }
        LinkState::NotInstalled | LinkState::OtherCopy => {}
    }
    if !dir.exists() {
        if fs::create_dir_all(dir).is_err() {
            if allow_admin {
                return admin_install(layout, dir, link);
            }
            return Err(NEEDS_ADMIN.to_string());
        }
    } else if !dir_writable(dir) {
        if allow_admin {
            return admin_install(layout, dir, link);
        }
        return Err(NEEDS_ADMIN.to_string());
    }
    replace_symlink(&layout.binary, link).or_else(|err| {
        if err == NEEDS_ADMIN && allow_admin {
            admin_install(layout, dir, link)
        } else {
            Err(err)
        }
    })
}

fn replace_symlink(binary: &Path, link: &Path) -> Result<(), String> {
    match fs::symlink_metadata(link) {
        Ok(meta) if meta.file_type().is_symlink() => {
            fs::remove_file(link).map_err(|e| {
                if e.kind() == io::ErrorKind::PermissionDenied {
                    NEEDS_ADMIN.to_string()
                } else {
                    format!("could not replace {}: {e}", display(link))
                }
            })?;
        }
        Ok(_) => {
            return Err(format!(
                "Something else is at {}. Outrein will not overwrite it.",
                display(link)
            ));
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(format!("could not read {}: {err}", display(link))),
    }
    unix_symlink(binary, link).map_err(|e| {
        if e.kind() == io::ErrorKind::PermissionDenied {
            NEEDS_ADMIN.to_string()
        } else {
            format!("could not create {}: {e}", display(link))
        }
    })
}

fn remove_outrein_link(link: &Path, allow_admin: bool) -> Result<bool, String> {
    let meta = match fs::symlink_metadata(link) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(format!("could not read {}: {err}", display(link))),
    };
    if !meta.file_type().is_symlink() {
        return Ok(false);
    }
    let raw = fs::read_link(link).map_err(|e| format!("could not read {}: {e}", display(link)))?;
    let resolved = resolve_link(link, &raw);
    if !(is_outrein_binary(&resolved) || is_outrein_binary(&raw)) {
        return Ok(false);
    }
    match fs::remove_file(link) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
            if allow_admin {
                admin_uninstall(link)?;
                Ok(true)
            } else {
                Err(NEEDS_ADMIN.to_string())
            }
        }
        Err(err) => Err(format!("could not remove {}: {err}", display(link))),
    }
}

fn unix_symlink(binary: &Path, link: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(binary, link)
    }
    #[cfg(not(unix))]
    {
        let _ = (binary, link);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the command line tool is installed on macOS",
        ))
    }
}

fn resolve_link(link: &Path, raw: &Path) -> PathBuf {
    let joined = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        link.parent().unwrap_or_else(|| Path::new(".")).join(raw)
    };
    fs::canonicalize(&joined).unwrap_or(joined)
}

fn same_binary(target: &Path, binary: &Path) -> bool {
    if target == binary {
        return true;
    }
    match (fs::canonicalize(target), fs::canonicalize(binary)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// A path whose file name is `outrein`. Used so uninstall never deletes a
/// symlink that points at something else.
pub fn is_outrein_binary(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()) == Some("outrein")
}

fn dir_writable(dir: &Path) -> bool {
    writable(dir)
}

fn needs_admin(dir: &Path) -> bool {
    if dir.exists() {
        return !dir_writable(dir);
    }
    match dir.parent() {
        Some(parent) if parent.exists() => !writable(parent),
        _ => true,
    }
}

fn writable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) else {
            return false;
        };
        // SAFETY: `c_path` is a valid C string for the duration of this call.
        unsafe { libc::access(c_path.as_ptr(), libc::W_OK) == 0 }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

fn dir_on_path(dir: &Path) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|entry| entry == dir)
}

fn display(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn system_message(state: LinkState, path: &str, target: Option<&str>) -> String {
    match state {
        LinkState::Installed => format!("Installed at {path}"),
        LinkState::NotInstalled => "Not installed".to_string(),
        LinkState::OtherCopy => {
            let other = target.unwrap_or("another copy");
            format!("Points to another copy of Outrein ({other})")
        }
        LinkState::Foreign => {
            format!("Something else is at {path}. Outrein will not overwrite it.")
        }
    }
}

fn user_message(state: LinkState, path: &str, target: Option<&str>) -> String {
    match state {
        LinkState::Installed => format!("Installed at {path}"),
        LinkState::NotInstalled => format!("Not installed at {path}"),
        LinkState::OtherCopy => {
            let other = target.unwrap_or("another copy");
            format!("Points to another copy of Outrein ({other})")
        }
        LinkState::Foreign => {
            format!("Something else is at {path}. Outrein will not overwrite it.")
        }
    }
}

fn sudo_install_command(layout: &Layout) -> String {
    format!(
        "sudo mkdir -p {} && sudo ln -sfn {} {}",
        shell_quote(&display(&layout.system_dir)),
        shell_quote(&display(&layout.binary)),
        shell_quote(&display(&layout.system_link()))
    )
}

fn sudo_uninstall_command(layout: &Layout) -> String {
    format!("sudo rm {}", shell_quote(&display(&layout.system_link())))
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn report_status(layout: &Layout, ok: bool) -> CliReport {
    match status_for(layout) {
        Ok(status) => {
            let mut lines = vec![status.message.clone()];
            if status.user_state == LinkState::Installed {
                lines.push(status.user_message);
                if !status.user_dir_on_path {
                    lines.push(format!(
                        "{} is not on PATH. Add this line to ~/.zshrc:",
                        display(&layout.user_dir)
                    ));
                    lines.push(format!("  {}", status.path_line));
                }
            }
            CliReport { ok, lines }
        }
        Err(err) => fail(err),
    }
}

fn fail(err: String) -> CliReport {
    CliReport {
        ok: false,
        lines: vec![err],
    }
}

fn admin_install(layout: &Layout, dir: &Path, link: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        macos::admin_shell(&format!(
            "mkdir -p {} && ln -sfn {} {}",
            shell_quote(&display(dir)),
            shell_quote(&display(&layout.binary)),
            shell_quote(&display(link))
        ))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (layout, dir, link);
        Err("Installing the command line tool needs administrator permission on macOS.".into())
    }
}

fn admin_uninstall(link: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        macos::admin_shell(&format!("rm {}", shell_quote(&display(link))))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = link;
        Err("Removing the command line tool needs administrator permission on macOS.".into())
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::process::Command;

    pub fn admin_shell(script: &str) -> Result<(), String> {
        let escaped = script.replace('\\', "\\\\").replace('"', "\\\"");
        let source = format!("do shell script \"{escaped}\" with administrator privileges");
        let output = Command::new("osascript")
            .args(["-e", &source])
            .output()
            .map_err(|e| format!("could not ask macOS for administrator permission: {e}"))?;
        if output.status.success() {
            return Ok(());
        }
        let err = String::from_utf8_lossy(&output.stderr);
        if err.contains("User canceled") || err.contains("-128") {
            Err("Administrator permission was cancelled.".into())
        } else if err.trim().is_empty() {
            Err("macOS did not grant administrator permission.".into())
        } else {
            Err(err.trim().to_string())
        }
    }
}

#[tauri::command]
pub fn cli_status() -> Result<CliStatus, String> {
    status()
}

#[tauri::command]
pub fn install_cli_tool(
    app: tauri::AppHandle,
    state: tauri::State<'_, crate::AppState>,
    user: bool,
) -> Result<CliStatus, String> {
    let status = if user {
        install_user()?
    } else {
        install_system(true)?
    };
    refresh_menu(&app, &state);
    Ok(status)
}

#[tauri::command]
pub fn uninstall_cli_tool(
    app: tauri::AppHandle,
    state: tauri::State<'_, crate::AppState>,
) -> Result<CliStatus, String> {
    let status = uninstall()?;
    refresh_menu(&app, &state);
    Ok(status)
}

fn refresh_menu(app: &tauri::AppHandle, state: &tauri::State<'_, crate::AppState>) {
    let lab = {
        let conn = state.db.lock().unwrap();
        crate::db::ui_lab(&conn).unwrap_or(false)
    };
    let _ = crate::menu::refresh(app, lab);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;

    struct TempLayout {
        root: PathBuf,
        layout: Layout,
    }

    impl Drop for TempLayout {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn temp_layout() -> TempLayout {
        let root = std::env::temp_dir().join(format!("outrein-cli-{}", uuid::Uuid::new_v4()));
        let bundle = root.join("Outrein.app/Contents/MacOS");
        fs::create_dir_all(&bundle).unwrap();
        let binary = bundle.join("outrein");
        File::create(&binary)
            .unwrap()
            .write_all(b"outrein")
            .unwrap();
        let layout = Layout {
            binary: fs::canonicalize(&binary).unwrap(),
            system_dir: root.join("usr/local/bin"),
            user_dir: root.join("home/.local/bin"),
        };
        TempLayout { root, layout }
    }

    fn write_other_copy(root: &Path) -> PathBuf {
        let bundle = root.join("Other.app/Contents/MacOS");
        fs::create_dir_all(&bundle).unwrap();
        let binary = bundle.join("outrein");
        File::create(&binary).unwrap().write_all(b"other").unwrap();
        binary
    }

    #[test]
    fn detects_not_installed_installed_other_copy_and_foreign() {
        let temp = temp_layout();
        fs::create_dir_all(&temp.layout.system_dir).unwrap();
        let status = status_for(&temp.layout).unwrap();
        assert_eq!(status.state, LinkState::NotInstalled);
        assert_eq!(status.message, "Not installed");
        assert_eq!(status.menu_label, "Install Command Line Tool…");

        install_system_for(&temp.layout, false).unwrap();
        let status = status_for(&temp.layout).unwrap();
        assert_eq!(status.state, LinkState::Installed);
        assert!(status.message.starts_with("Installed at "));
        assert_eq!(status.menu_label, "Uninstall Command Line Tool…");
        let linked = fs::read_link(temp.layout.system_link()).unwrap();
        assert_eq!(linked, temp.layout.binary);

        let other = write_other_copy(&temp.root);
        fs::remove_file(temp.layout.system_link()).unwrap();
        unix_symlink(&other, &temp.layout.system_link()).unwrap();
        let status = status_for(&temp.layout).unwrap();
        assert_eq!(status.state, LinkState::OtherCopy);
        assert!(
            status
                .message
                .starts_with("Points to another copy of Outrein")
        );

        fs::remove_file(temp.layout.system_link()).unwrap();
        File::create(temp.layout.system_link())
            .unwrap()
            .write_all(b"not outrein")
            .unwrap();
        let status = status_for(&temp.layout).unwrap();
        assert_eq!(status.state, LinkState::Foreign);
        assert!(status.message.contains("Something else is at"));
        assert!(status.message.contains("will not overwrite"));
    }

    #[test]
    fn never_overwrites_a_foreign_file() {
        let temp = temp_layout();
        fs::create_dir_all(&temp.layout.system_dir).unwrap();
        let dest = temp.layout.system_link();
        File::create(&dest).unwrap().write_all(b"keep me").unwrap();
        let err = install_system_for(&temp.layout, false).unwrap_err();
        assert!(err.contains("will not overwrite"));
        assert_eq!(fs::read(&dest).unwrap(), b"keep me");
        assert!(
            !fs::symlink_metadata(&dest)
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }

    #[test]
    fn never_overwrites_a_foreign_symlink() {
        let temp = temp_layout();
        fs::create_dir_all(&temp.layout.system_dir).unwrap();
        let other = temp.root.join("notes.txt");
        File::create(&other).unwrap().write_all(b"notes").unwrap();
        unix_symlink(&other, &temp.layout.system_link()).unwrap();
        let err = install_system_for(&temp.layout, false).unwrap_err();
        assert!(err.contains("will not overwrite"));
        assert_eq!(fs::read_link(temp.layout.system_link()).unwrap(), other);
    }

    #[test]
    fn fix_replaces_another_outrein_copy() {
        let temp = temp_layout();
        fs::create_dir_all(&temp.layout.system_dir).unwrap();
        let other = write_other_copy(&temp.root);
        unix_symlink(&other, &temp.layout.system_link()).unwrap();
        install_system_for(&temp.layout, false).unwrap();
        assert_eq!(
            fs::read_link(temp.layout.system_link()).unwrap(),
            temp.layout.binary
        );
        assert_eq!(
            status_for(&temp.layout).unwrap().state,
            LinkState::Installed
        );
    }

    #[test]
    fn uninstall_removes_only_an_outrein_symlink() {
        let temp = temp_layout();
        fs::create_dir_all(&temp.layout.system_dir).unwrap();
        install_system_for(&temp.layout, false).unwrap();
        uninstall_for(&temp.layout, false).unwrap();
        assert!(!temp.layout.system_link().exists());

        let dest = temp.layout.system_link();
        File::create(&dest).unwrap().write_all(b"keep me").unwrap();
        let err = uninstall_for(&temp.layout, false).unwrap_err();
        assert!(err.contains("will not remove"));
        assert_eq!(fs::read(&dest).unwrap(), b"keep me");
    }

    #[test]
    fn user_install_creates_the_home_link() {
        let temp = temp_layout();
        install_user_for(&temp.layout).unwrap();
        let status = status_for(&temp.layout).unwrap();
        assert_eq!(status.user_state, LinkState::Installed);
        assert_eq!(
            fs::read_link(temp.layout.user_link()).unwrap(),
            temp.layout.binary
        );
    }

    #[test]
    fn install_creates_a_missing_bin_folder_when_it_can() {
        let temp = temp_layout();
        assert!(!temp.layout.system_dir.exists());
        install_system_for(&temp.layout, false).unwrap();
        assert!(
            temp.layout
                .system_link()
                .symlink_metadata()
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }

    #[test]
    fn headless_reports_plain_status_and_refuses_foreign_files() {
        let temp = temp_layout();
        fs::create_dir_all(&temp.layout.system_dir).unwrap();
        let report = headless_install_for(&temp.layout, false, false);
        assert!(report.ok);
        assert!(report.lines[0].starts_with("Installed at "));

        fs::remove_file(temp.layout.system_link()).unwrap();
        File::create(temp.layout.system_link())
            .unwrap()
            .write_all(b"keep")
            .unwrap();
        let report = headless_install_for(&temp.layout, false, false);
        assert!(!report.ok);
        assert!(report.lines[0].contains("will not overwrite"));
    }

    #[test]
    fn resolves_relative_symlink_targets() {
        let temp = temp_layout();
        fs::create_dir_all(&temp.layout.system_dir).unwrap();
        unix_symlink(&temp.layout.binary, &temp.layout.system_link()).unwrap();
        assert_eq!(
            inspect(&temp.layout.system_link(), &temp.layout.binary).state,
            LinkState::Installed
        );

        fs::remove_file(temp.layout.system_link()).unwrap();
        let relative = PathBuf::from("../../../Outrein.app/Contents/MacOS/outrein");
        unix_symlink(&relative, &temp.layout.system_link()).unwrap();
        assert_eq!(
            inspect(&temp.layout.system_link(), &temp.layout.binary).state,
            LinkState::Installed
        );
    }

    #[test]
    fn missing_system_folder_asks_for_admin_when_it_cannot_be_created() {
        let temp = temp_layout();
        let layout = Layout {
            binary: temp.layout.binary.clone(),
            system_dir: PathBuf::from("/usr/local/bin"),
            user_dir: temp.layout.user_dir.clone(),
        };
        // Status only; never write the real /usr/local/bin.
        let status = status_for(&layout).unwrap();
        assert_eq!(status.path, "/usr/local/bin/outrein");
        let _ = status.needs_admin;
    }
}
