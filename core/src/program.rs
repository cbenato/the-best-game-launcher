//! What counts as a program on each system, and how its arguments are split.

use std::path::Path;

/// Can the file be run directly? On Windows the extension says so; elsewhere, the permission.
#[cfg(windows)]
pub fn is_runnable(path: &Path) -> bool {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    path.is_file() && ["exe", "bat", "cmd"].contains(&ext.as_str())
}

#[cfg(not(windows))]
pub fn is_runnable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// macOS application, which is a folder.
pub fn is_app_bundle(path: &Path) -> bool {
    cfg!(target_os = "macos") && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")) && path.is_dir()
}

/// Splits a line of arguments outside Windows. There is no shell: only quotes and `\"` or `\\` inside them count.
pub fn split_args(line: &str) -> Vec<String> {
    let (mut all, mut current, mut started, mut quoted) = (Vec::new(), String::new(), false, false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => (quoted, started) = (!quoted, true),
            '\\' if quoted && matches!(chars.peek(), Some('"' | '\\')) => current.extend(chars.next()),
            c if c.is_whitespace() && !quoted => {
                if std::mem::take(&mut started) {
                    all.push(std::mem::take(&mut current));
                }
            }
            c => {
                current.push(c);
                started = true;
            }
        }
    }
    if started {
        all.push(current);
    }
    all
}

/// Text to put between quotes in a line of arguments. Windows file names cannot contain quotes.
pub fn quotable(text: &str) -> String {
    if cfg!(windows) { text.into() } else { text.replace('\\', r"\\").replace('"', "\\\"") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_arguments() {
        assert_eq!(split_args(r#"-f  -g "/a b/c.iso" "" --x="1 2""#), ["-f", "-g", "/a b/c.iso", "", "--x=1 2"]);
        assert!(split_args("  ").is_empty());
    }

    #[cfg(not(windows))]
    #[test]
    fn a_file_name_cannot_add_arguments() {
        let name = r#"/roms/a" --evil "\b\"#;
        assert_eq!(split_args(&format!("-g \"{}\"", quotable(name))), ["-g", name]);
    }
}
