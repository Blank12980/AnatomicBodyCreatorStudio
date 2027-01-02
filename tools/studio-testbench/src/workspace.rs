use std::path::{Path, PathBuf};

/// Walks up from the current directory (and executable directory) to find the Cargo workspace root.
#[must_use]
pub fn find_workspace_root() -> PathBuf {
    if let Ok(cwd) = std::env::current_dir() {
        if let Some(root) = search_ancestors(&cwd) {
            return root;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if let Some(root) = search_ancestors(dir) {
                return root;
            }
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn search_ancestors(start: &Path) -> Option<PathBuf> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        let cargo_toml = dir.join("Cargo.toml");
        if cargo_toml.is_file() {
            if let Ok(text) = std::fs::read_to_string(&cargo_toml) {
                if text.contains("[workspace]")
                    && dir
                        .join("assets")
                        .join("testbench")
                        .join("mvp_stages.ron")
                        .is_file()
                {
                    return Some(dir.to_path_buf());
                }
            }
        }
        cur = dir.parent();
    }
    None
}
