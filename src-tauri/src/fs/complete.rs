//! Folder suggestions for a path being typed (new-session "Folder awal").
//! Only folder names are read, never file contents.

use std::path::{Path, PathBuf};

fn is_sep(c: char) -> bool {
    c == '/' || (cfg!(windows) && c == '\\')
}

/// Expands a leading `~` to `home`.
fn expand_home(input: &str, home: Option<&Path>) -> Option<String> {
    let Some(rest) = input.strip_prefix('~') else {
        return Some(input.to_string());
    };
    if !(rest.is_empty() || rest.starts_with(is_sep)) {
        return None; // `~user` is not supported
    }
    let home = home?.to_string_lossy().into_owned();
    Some(format!("{home}{rest}"))
}

/// Subfolders of the typed path's parent whose name starts with the last
/// segment (case-insensitive), sorted, at most `cap`. A trailing separator
/// lists the folder itself. Hidden folders only show once the segment starts
/// with `.`. Relative paths give nothing.
pub fn complete_dirs(input: &str, home: Option<&Path>, cap: usize) -> Vec<String> {
    let Some(expanded) = expand_home(input.trim_start(), home) else {
        return Vec::new();
    };
    if expanded.is_empty() {
        return Vec::new();
    }
    let (parent, prefix): (PathBuf, String) = if expanded.ends_with(is_sep) {
        (PathBuf::from(&expanded), String::new())
    } else {
        let p = Path::new(&expanded);
        let (Some(parent), Some(name)) = (p.parent(), p.file_name()) else {
            return Vec::new();
        };
        (parent.to_path_buf(), name.to_string_lossy().into_owned())
    };
    if !parent.is_absolute() {
        return Vec::new();
    }
    let Ok(read) = std::fs::read_dir(&parent) else {
        return Vec::new();
    };
    let want = prefix.to_lowercase();
    let show_hidden = prefix.starts_with('.');
    let mut names: Vec<String> = read
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') && !show_hidden {
                return None;
            }
            if !name.to_lowercase().starts_with(&want) {
                return None;
            }
            // Follows symlinks so a linked folder still counts.
            e.path().is_dir().then_some(name)
        })
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.truncate(cap);
    names.into_iter().map(|n| parent.join(n).to_string_lossy().into_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tree() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        for d in ["Alpha", "alpine", "beta", ".hidden"] {
            fs::create_dir(t.path().join(d)).unwrap();
        }
        fs::write(t.path().join("alfile"), "x").unwrap();
        t
    }

    fn names(v: Vec<String>) -> Vec<String> {
        v.into_iter()
            .map(|p| Path::new(&p).file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn matches_prefix_case_insensitive_folders_only() {
        let t = tree();
        let input = format!("{}/al", t.path().display());
        assert_eq!(names(complete_dirs(&input, None, 50)), ["Alpha", "alpine"]);
    }

    #[test]
    fn trailing_separator_lists_folder_without_hidden() {
        let t = tree();
        let input = format!("{}/", t.path().display());
        assert_eq!(names(complete_dirs(&input, None, 50)), ["Alpha", "alpine", "beta"]);
    }

    #[test]
    fn dot_prefix_shows_hidden() {
        let t = tree();
        let input = format!("{}/.h", t.path().display());
        assert_eq!(names(complete_dirs(&input, None, 50)), [".hidden"]);
    }

    #[test]
    fn expands_tilde() {
        let t = tree();
        assert_eq!(names(complete_dirs("~/be", Some(t.path()), 50)), ["beta"]);
        assert!(complete_dirs("~other/x", Some(t.path()), 50).is_empty());
    }

    #[test]
    fn caps_results_and_ignores_relative_or_missing() {
        let t = tree();
        let input = format!("{}/", t.path().display());
        assert_eq!(complete_dirs(&input, None, 2).len(), 2);
        assert!(complete_dirs("relative/path", None, 50).is_empty());
        assert!(complete_dirs("", None, 50).is_empty());
        assert!(complete_dirs(&format!("{}/nope/", t.path().display()), None, 50).is_empty());
    }
}
