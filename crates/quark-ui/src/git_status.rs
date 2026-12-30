use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Default)]
pub struct GitSnapshot {
    pub branch: Option<String>,
    /// Maps absolute normalized file path to short status code (`"M"`, `"A"`, `"U"`, `"D"`).
    pub files: HashMap<PathBuf, &'static str>,
}

/// Read-only git snapshot for the workspace status bar and explorer badges.
pub fn query_git_snapshot(root: &Path) -> GitSnapshot {
    let branch = run_git(root, &["branch", "--show-current"])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut files = HashMap::new();
    if let Some(status_out) = run_git(root, &["status", "--porcelain"]) {
        for line in status_out.lines() {
            if line.len() < 4 {
                continue;
            }
            let code = &line[..2];
            let rel = line[3..].trim().trim_matches('"');
            let badge = if code.contains('?') {
                "U"
            } else if code.contains('A') {
                "A"
            } else if code.contains('D') {
                "D"
            } else if code.contains('M') {
                "M"
            } else {
                continue;
            };
            let full = root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
            files.insert(full, badge);
        }
    }

    GitSnapshot { branch, files }
}

fn run_git(root: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(root);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}
