use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone)]
pub struct RunOutput {
    pub command_label: String,
    pub output: String,
    pub success: bool,
}

/// Executes an arbitrary shell command in `cwd` and captures combined stdout + stderr.
pub fn run_shell_command(cmd_line: &str, cwd: &Path) -> RunOutput {
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("cmd");
        configure_cmd_raw(&mut c, cmd_line);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", cmd_line]);
        c
    };

    cmd.current_dir(cwd);
    configure_no_window(&mut cmd);

    match cmd.output() {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let mut combined = String::new();
            if !stdout.is_empty() {
                combined.push_str(&stdout);
            }
            if !stderr.is_empty() {
                if !combined.is_empty() && !combined.ends_with('\n') {
                    combined.push('\n');
                }
                combined.push_str(&stderr);
            }
            let code = out.status.code().unwrap_or(-1);
            if combined.trim().is_empty() {
                combined = format!("[exit code {code}]");
            } else {
                if !combined.ends_with('\n') {
                    combined.push('\n');
                }
                combined.push_str(&format!("[exit code {code}]"));
            }
            RunOutput {
                command_label: cmd_line.to_string(),
                output: combined,
                success: out.status.success(),
            }
        }
        Err(err) => RunOutput {
            command_label: cmd_line.to_string(),
            output: format!("Failed to start command: {err}"),
            success: false,
        },
    }
}

/// Resolves a default run command string for the given file path and language ID.
pub fn build_run_command(file_path: &Path, language_id: &str, workspace_root: Option<&Path>) -> Option<String> {
    let file_str = file_path.to_string_lossy();
    let quoted = format!("\"{file_str}\"");

    match language_id {
        "python" => {
            let exe = if cfg!(windows) { "python" } else { "python3" };
            Some(format!("{exe} {quoted}"))
        }
        "rust" => {
            // If inside a Cargo project, prefer `cargo run`.
            let in_cargo = workspace_root
                .map(|r| r.join("Cargo.toml").is_file())
                .unwrap_or(false)
                || file_path
                    .ancestors()
                    .skip(1)
                    .take(5)
                    .any(|p| p.join("Cargo.toml").is_file());
            if in_cargo {
                Some("cargo run".to_string())
            } else {
                let exe = std::env::temp_dir().join("quarkcode_run.exe");
                let exe_q = format!("\"{}\"", exe.to_string_lossy());
                if cfg!(windows) {
                    Some(format!("rustc {quoted} -o {exe_q} && {exe_q}"))
                } else {
                    Some(format!("rustc {quoted} -o {exe_q} && {exe_q}"))
                }
            }
        }
        "javascript" | "javascriptreact" => Some(format!("node {quoted}")),
        "go" => Some(format!("go run {quoted}")),
        "shellscript" => Some(format!("bash {quoted}")),
        "powershell" => Some(format!("powershell -ExecutionPolicy Bypass -File {quoted}")),
        "html" => {
            if cfg!(windows) {
                Some(format!("start \"\" {quoted}"))
            } else if cfg!(target_os = "macos") {
                Some(format!("open {quoted}"))
            } else {
                Some(format!("xdg-open {quoted}"))
            }
        }
        _ => None,
    }
}

#[cfg(windows)]
fn configure_cmd_raw(cmd: &mut Command, cmd_line: &str) {
    use std::os::windows::process::CommandExt;
    // Pass the command string verbatim so cmd.exe does not receive escaped `\"` quotes.
    cmd.raw_arg(format!("/C {cmd_line}"));
}

#[cfg(not(windows))]
fn configure_cmd_raw(_cmd: &mut Command, _cmd_line: &str) {}

#[cfg(windows)]
fn configure_no_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn configure_no_window(_cmd: &mut Command) {}
