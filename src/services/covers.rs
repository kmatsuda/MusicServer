use std::path::PathBuf;

/// Shown when an album has no embedded artwork (or its file is gone).
pub const PLACEHOLDER_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 300"><rect width="300" height="300" fill="#2a2d34"/><circle cx="150" cy="150" r="96" fill="#1b1d22"/><circle cx="150" cy="150" r="70" fill="none" stroke="#2f333b" stroke-width="2"/><circle cx="150" cy="150" r="46" fill="none" stroke="#2f333b" stroke-width="2"/><circle cx="150" cy="150" r="22" fill="#6c63ff"/><circle cx="150" cy="150" r="5" fill="#1b1d22"/></svg>"##;

/// Blocking. Resolve a stored cover path to a real file inside `cover_folder`.
///
/// Returns `None` if either path does not exist, the target is not a regular
/// file, or it resolves (e.g. via `..` or symlinks) outside the cover folder,
/// so a bad database value can never be used to read arbitrary files.
pub fn resolve_cover_path(cover_folder: &str, stored: &str) -> Option<PathBuf> {
    let folder = std::fs::canonicalize(cover_folder).ok()?;
    let path = std::fs::canonicalize(stored).ok()?;
    (path.starts_with(&folder) && path.is_file()).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_inside_the_cover_folder_resolve() {
        let root = tempfile::tempdir().unwrap();
        let covers = root.path().join("covers");
        std::fs::create_dir(&covers).unwrap();
        std::fs::write(covers.join("a.jpg"), b"x").unwrap();
        std::fs::write(root.path().join("secret.txt"), b"x").unwrap();
        let covers_s = covers.to_str().unwrap();

        assert!(resolve_cover_path(covers_s, covers.join("a.jpg").to_str().unwrap()).is_some());
        assert!(
            resolve_cover_path(covers_s, covers.join("../secret.txt").to_str().unwrap()).is_none()
        );
        assert!(
            resolve_cover_path(covers_s, root.path().join("secret.txt").to_str().unwrap())
                .is_none()
        );
        assert!(
            resolve_cover_path(covers_s, covers.join("missing.jpg").to_str().unwrap()).is_none()
        );
        assert!(
            resolve_cover_path(covers_s, covers_s).is_none(),
            "directories are rejected"
        );
    }
}
