//! File-manager drops are paths, never commands or pane-layout moves.

use std::path::PathBuf;

const MAX_FILES: usize = 256;
const MAX_PATH_BYTES: usize = 64 * 1024;

/// Quote local, absolute UTF-8 paths for bash, zsh and fish. Reject the
/// entire drop rather than inserting a partial list or control characters.
pub(super) fn quote_paths(paths: impl IntoIterator<Item = PathBuf>) -> Result<String, String> {
    let mut text = String::new();
    let mut count = 0;
    for path in paths {
        count += 1;
        if count > MAX_FILES {
            return Err(format!("Drop at most {MAX_FILES} files at once."));
        }
        let path_text = path.to_str().ok_or("Dropped paths must be valid UTF-8.")?;
        if !path.is_absolute() || path_text.chars().any(char::is_control) {
            return Err("Dropped paths must be absolute and contain no control characters.".into());
        }
        if path_text.len() > MAX_PATH_BYTES {
            return Err("Dropped paths are too long.".into());
        }
        text.push('\'');
        text.push_str(&path_text.replace('\'', "'\\''"));
        text.push_str("' ");
        if text.len() > MAX_PATH_BYTES {
            return Err("Dropped paths are too long.".into());
        }
    }
    if count == 0 {
        return Err("No local files were dropped.".into());
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_files_folders_spaces_unicode_and_shell_syntax() {
        let paths = [
            "/tmp/a folder/",
            "/tmp/it's $(touch nope);*.txt",
            "/tmp/ไทย",
        ]
        .map(PathBuf::from);
        assert_eq!(
            quote_paths(paths).unwrap(),
            "'/tmp/a folder/' '/tmp/it'\\''s $(touch nope);*.txt' '/tmp/ไทย' "
        );
    }

    #[test]
    fn rejects_empty_relative_control_and_oversized_drops() {
        assert!(quote_paths([]).is_err());
        for path in [
            "relative.txt",
            "/tmp/new\nline",
            "/tmp/carriage\rreturn",
            "/tmp/\x1b",
        ] {
            assert!(quote_paths([PathBuf::from(path)]).is_err());
        }
        assert!(quote_paths(std::iter::repeat_n(PathBuf::from("/tmp/file"), 257)).is_err());
        assert!(quote_paths([PathBuf::from(format!("/{}", "a".repeat(MAX_PATH_BYTES)))]).is_err());
    }

    #[test]
    fn shell_reads_each_quoted_path_literally_without_execution() {
        let paths = ["/tmp/a folder", "/tmp/it's;$(printf INJECTED)*", "/tmp/ไทย"];
        let quoted = quote_paths(paths.map(PathBuf::from)).unwrap();
        for shell in ["/bin/sh", "/bin/bash", "/bin/zsh"] {
            if !std::path::Path::new(shell).exists() {
                continue;
            }
            let output = std::process::Command::new(shell)
                .args([
                    "-f",
                    "-c",
                    &format!("set -- {quoted}; printf '%s\\000' \"$@\""),
                ])
                .output()
                .unwrap();
            assert!(output.status.success(), "{shell}");
            let expected = format!("{}\0", paths.join("\0"));
            assert_eq!(output.stdout, expected.as_bytes(), "{shell}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn rejects_non_utf8_instead_of_substituting_a_different_path() {
        use std::os::unix::ffi::OsStringExt;
        let path = PathBuf::from(std::ffi::OsString::from_vec(b"/tmp/\xff".to_vec()));
        assert!(quote_paths([path]).is_err());
    }
}
