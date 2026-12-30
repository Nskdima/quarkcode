use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ignore::WalkBuilder;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileNode {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub children: Vec<FileNode>,
}

/// Opened workspace root directory and cached file tree (respects `.gitignore`).
#[derive(Debug, Clone)]
pub struct Workspace {
    root: PathBuf,
    tree: Vec<FileNode>,
}

impl Workspace {
    pub fn open(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let tree = scan_directory(&root, 8);
        Self { root, tree }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn tree(&self) -> &[FileNode] {
        &self.tree
    }

    pub fn refresh(&mut self) {
        self.tree = scan_directory(&self.root, 8);
    }
}

fn scan_directory(root: &Path, max_depth: usize) -> Vec<FileNode> {
    let mut dir_children: BTreeMap<PathBuf, Vec<(String, PathBuf, bool)>> = BTreeMap::new();

    let walker = WalkBuilder::new(root)
        .max_depth(Some(max_depth))
        .hidden(false)
        .git_ignore(true)
        .git_exclude(true)
        .filter_entry(|entry| {
            let name = entry.file_name().to_string_lossy();
            name != ".git" && name != "target"
        })
        .build();

    for result in walker.flatten() {
        let path = result.path();
        if path == root {
            continue;
        }
        let Some(parent) = path.parent() else {
            continue;
        };
        let is_dir = result.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        dir_children
            .entry(parent.to_path_buf())
            .or_default()
            .push((name, path.to_path_buf(), is_dir));
    }

    build_nodes(root, &mut dir_children)
}

fn build_nodes(
    dir: &Path,
    map: &mut BTreeMap<PathBuf, Vec<(String, PathBuf, bool)>>,
) -> Vec<FileNode> {
    let Some(mut entries) = map.remove(dir) else {
        return Vec::new();
    };
    // Folders first, then alphabetical case-insensitive.
    entries.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
    });

    entries
        .into_iter()
        .map(|(name, path, is_dir)| {
            let children = if is_dir {
                build_nodes(&path, map)
            } else {
                Vec::new()
            };
            FileNode {
                name,
                path,
                is_dir,
                children,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_folders_before_files() {
        let dir = std::env::temp_dir().join(format!("quarkcode_ws_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\n").unwrap();
        std::fs::write(dir.join("src").join("main.rs"), "fn main() {}\n").unwrap();

        let ws = Workspace::open(&dir);
        assert_eq!(ws.tree().len(), 2);
        assert!(ws.tree()[0].is_dir);
        assert_eq!(ws.tree()[0].name, "src");
        assert_eq!(ws.tree()[0].children[0].name, "main.rs");
        assert!(!ws.tree()[1].is_dir);
        assert_eq!(ws.tree()[1].name, "Cargo.toml");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
