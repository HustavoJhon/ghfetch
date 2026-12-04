//! Shell startup integration: install / remove the `ghfetch --startup` hook.
//!
//! zsh and bash get a clearly delimited block appended to their rc file;
//! nothing outside the markers is ever modified. fish gets its own file in
//! `conf.d/`, so `config.fish` is never touched.

use crate::process;
use std::io;
use std::path::{Path, PathBuf};

pub const BEGIN: &str = "# >>> ghfetch startup >>>";
pub const END: &str = "# <<< ghfetch startup <<<";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    Zsh,
    Bash,
    Fish,
}

impl Shell {
    pub const ALL: [Shell; 3] = [Shell::Zsh, Shell::Bash, Shell::Fish];

    pub fn name(self) -> &'static str {
        match self {
            Shell::Zsh => "zsh",
            Shell::Bash => "bash",
            Shell::Fish => "fish",
        }
    }

    pub fn parse(s: &str) -> Option<Shell> {
        match process::normalize_name(s) {
            "zsh" => Some(Shell::Zsh),
            "bash" => Some(Shell::Bash),
            "fish" => Some(Shell::Fish),
            _ => None,
        }
    }
}

/// The user's shell: the one running ghfetch if it is a supported shell,
/// otherwise the login shell from `$SHELL`.
pub fn detect_shell(login_shell: Option<&str>, ancestors: &[String]) -> Option<Shell> {
    process::parent_shell(ancestors)
        .and_then(|s| Shell::parse(&s))
        .or_else(|| login_shell.and_then(Shell::parse))
}

/// Where each shell's hook lives.
pub fn rc_path(shell: Shell, home: &Path, env: &dyn Fn(&str) -> Option<String>) -> PathBuf {
    let non_empty = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    match shell {
        Shell::Zsh => non_empty("ZDOTDIR")
            .unwrap_or_else(|| home.to_path_buf())
            .join(".zshrc"),
        Shell::Bash => home.join(".bashrc"),
        Shell::Fish => non_empty("XDG_CONFIG_HOME")
            .unwrap_or_else(|| home.join(".config"))
            .join("fish/conf.d/ghfetch.fish"),
    }
}

/// Single-quotes a path for POSIX shells.
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Single-quotes a path for fish (backslash escapes ' and \).
fn fish_quote(s: &str) -> String {
    format!("'{}'", s.replace('\\', r"\\").replace('\'', r"\'"))
}

pub fn snippet(shell: Shell, exe: &Path) -> String {
    let exe = exe.to_string_lossy();
    let header = "# Added by ghfetch: shows it once in each new interactive terminal.\n\
                  # Disable: `ghfetch --disable-startup` (or [startup] enabled = false)\n\
                  # Remove:  `ghfetch --uninstall-startup`\n";
    match shell {
        Shell::Zsh | Shell::Bash => {
            let q = sh_quote(&exe);
            format!(
                "{BEGIN}\n{header}if [[ $- == *i* ]] && [[ -x {q} ]]; then\n  {q} --startup\n  export GHFETCH_TTY=\"${{TTY:-$(tty 2>/dev/null)}}\"\nfi\n{END}\n"
            )
        }
        Shell::Fish => {
            let q = fish_quote(&exe);
            format!(
                "{BEGIN}\n{header}if status is-interactive; and test -x {q}\n    {q} --startup\n    set -gx GHFETCH_TTY (tty 2>/dev/null)\nend\n{END}\n"
            )
        }
    }
}

/// Inserts `block` (or replaces an existing ghfetch block in place).
pub fn insert_block(content: &str, block: &str) -> String {
    if let Some((start, end)) = find_block(content) {
        let mut out = String::with_capacity(content.len() + block.len());
        out.push_str(&content[..start]);
        out.push_str(block);
        out.push_str(&content[end..]);
        return out;
    }
    let mut out = String::with_capacity(content.len() + block.len() + 2);
    out.push_str(content);
    if !content.is_empty() {
        if !content.ends_with('\n') {
            out.push('\n');
        }
        out.push('\n');
    }
    out.push_str(block);
    out
}

/// Removes the ghfetch block (and the blank line inserted before it).
/// Returns `None` when there is no block.
pub fn remove_block(content: &str) -> Option<String> {
    let (mut start, end) = find_block(content)?;
    if content[..start].ends_with("\n\n") {
        start -= 1;
    }
    let mut out = String::with_capacity(content.len());
    out.push_str(&content[..start]);
    out.push_str(&content[end..]);
    Some(out)
}

/// Byte range of the block, from the start of the BEGIN line to just after
/// the END line's newline.
fn find_block(content: &str) -> Option<(usize, usize)> {
    let mut offset = 0;
    let mut start = None;
    for line in content.split_inclusive('\n') {
        let trimmed = line.trim_end();
        if start.is_none() && trimmed == BEGIN {
            start = Some(offset);
        } else if let (Some(s), true) = (start, trimmed == END) {
            return Some((s, offset + line.len()));
        }
        offset += line.len();
    }
    None
}

/// Writes `data` to `path` atomically. Symlinks are followed so dotfile
/// managers (stow, chezmoi, ...) keep their links; permissions are kept.
fn write_preserving(path: &Path, data: &str) -> io::Result<()> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let perms = std::fs::metadata(&target).map(|m| m.permissions()).ok();
    let tmp = target.with_file_name(format!(
        ".{}.ghfetch-tmp",
        target.file_name().unwrap_or_default().to_string_lossy()
    ));
    std::fs::write(&tmp, data)?;
    if let Some(p) = perms {
        std::fs::set_permissions(&tmp, p)?;
    }
    std::fs::rename(&tmp, &target).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    Added,
    Updated,
    Unchanged,
    Removed,
    Absent,
}

pub fn install(shell: Shell, exe: &Path, path: &Path) -> io::Result<Change> {
    let block = snippet(shell, exe);
    let current = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let had = find_block(&current).is_some();
    let next = insert_block(&current, &block);
    if next == current {
        return Ok(Change::Unchanged);
    }
    write_preserving(path, &next)?;
    Ok(if had { Change::Updated } else { Change::Added })
}

pub fn uninstall(shell: Shell, path: &Path) -> io::Result<Change> {
    let current = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Change::Absent),
        Err(e) => return Err(e),
    };
    let Some(next) = remove_block(&current) else {
        return Ok(Change::Absent);
    };
    // fish's file is ours alone: delete it when nothing else is left.
    if shell == Shell::Fish && next.trim().is_empty() {
        std::fs::remove_file(path)?;
    } else {
        write_preserving(path, &next)?;
    }
    Ok(Change::Removed)
}

fn home() -> io::Result<PathBuf> {
    dirs::home_dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no home directory"))
}

fn env_var(k: &str) -> Option<String> {
    std::env::var(k).ok()
}

/// Shells to act on for `--install-startup <which>`.
pub fn resolve_shells(which: &str) -> Result<Vec<Shell>, String> {
    match which {
        "all" => Ok(Shell::ALL.to_vec()),
        "auto" => {
            let login = std::env::var("SHELL").ok();
            detect_shell(login.as_deref(), &process::ancestors(8))
                .map(|s| vec![s])
                .ok_or_else(|| {
                    "could not detect a supported shell (zsh, bash, fish); pass one explicitly"
                        .to_string()
                })
        }
        other => Shell::parse(other)
            .map(|s| vec![s])
            .ok_or_else(|| format!("unsupported shell {:?} (use zsh, bash, fish or all)", other)),
    }
}

fn tilde(path: &Path) -> String {
    match dirs::home_dir().and_then(|h| path.strip_prefix(h).ok().map(Path::to_path_buf)) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// `ghfetch --install-startup`: returns a human-readable report.
pub fn install_cmd(which: &str) -> Result<Vec<String>, String> {
    let shells = resolve_shells(which)?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let home = home().map_err(|e| e.to_string())?;
    let mut report = Vec::new();
    for shell in shells {
        let path = rc_path(shell, &home, &env_var);
        let msg = match install(shell, &exe, &path) {
            Ok(Change::Added) => "startup hook added",
            Ok(Change::Updated) => "startup hook updated",
            Ok(_) => "startup hook already present",
            Err(e) => return Err(format!("{}: {}", tilde(&path), e)),
        };
        report.push(format!("{}: {} in {}", shell.name(), msg, tilde(&path)));
    }
    Ok(report)
}

/// `ghfetch --uninstall-startup`: removes the hook from every shell.
pub fn uninstall_cmd() -> Result<Vec<String>, String> {
    let home = home().map_err(|e| e.to_string())?;
    let mut report = Vec::new();
    for shell in Shell::ALL {
        let path = rc_path(shell, &home, &env_var);
        match uninstall(shell, &path) {
            Ok(Change::Removed) => report.push(format!(
                "{}: startup hook removed from {}",
                shell.name(),
                tilde(&path)
            )),
            Ok(_) => {}
            Err(e) => return Err(format!("{}: {}", tilde(&path), e)),
        }
    }
    if report.is_empty() {
        report.push("no startup hook was installed".to_string());
    }
    Ok(report)
}

/// Shells whose startup file currently contains the hook.
pub fn installed_shells() -> Vec<(Shell, String)> {
    let Ok(home) = home() else {
        return Vec::new();
    };
    Shell::ALL
        .iter()
        .map(|&s| (s, rc_path(s, &home, &env_var)))
        .filter(|(_, p)| is_installed(p))
        .map(|(s, p)| (s, tilde(&p)))
        .collect()
}

pub fn is_installed(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .map(|c| find_block(&c).is_some())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_home(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ghfetch-int-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn detects_shell_from_parent_then_login_shell() {
        let tree = vec!["zsh".to_string(), "kitty".to_string()];
        assert_eq!(detect_shell(Some("/bin/bash"), &tree), Some(Shell::Zsh));
        assert_eq!(detect_shell(Some("/usr/bin/fish"), &[]), Some(Shell::Fish));
        assert_eq!(
            detect_shell(Some("/bin/bash"), &["python3".to_string()]),
            Some(Shell::Bash)
        );
        assert_eq!(detect_shell(Some("/bin/tcsh"), &[]), None);
        assert_eq!(detect_shell(None, &[]), None);
    }

    #[test]
    fn rc_paths_follow_zdotdir_and_xdg() {
        let home = Path::new("/home/u");
        assert_eq!(rc_path(Shell::Zsh, home, &no_env), home.join(".zshrc"));
        let env = |k: &str| match k {
            "ZDOTDIR" => Some("/home/u/.config/zsh".to_string()),
            "XDG_CONFIG_HOME" => Some("/x".to_string()),
            _ => None,
        };
        assert_eq!(
            rc_path(Shell::Zsh, home, &env),
            PathBuf::from("/home/u/.config/zsh/.zshrc")
        );
        assert_eq!(
            rc_path(Shell::Fish, home, &env),
            PathBuf::from("/x/fish/conf.d/ghfetch.fish")
        );
        assert_eq!(rc_path(Shell::Bash, home, &no_env), home.join(".bashrc"));
    }

    #[test]
    fn snippets_guard_interactivity_and_quote_paths() {
        let exe = Path::new("/home/o'neil/bin/ghfetch");
        let z = snippet(Shell::Zsh, exe);
        assert!(z.starts_with(BEGIN) && z.trim_end().ends_with(END));
        assert!(z.contains("[[ $- == *i* ]]"));
        assert!(z.contains(r"'/home/o'\''neil/bin/ghfetch' --startup"));
        assert!(z.contains("export GHFETCH_TTY="));
        let f = snippet(Shell::Fish, exe);
        assert!(f.contains("status is-interactive"));
        assert!(f.contains(r"'/home/o\'neil/bin/ghfetch' --startup"));
    }

    #[test]
    fn insert_is_idempotent_and_remove_restores_original() {
        let block = snippet(Shell::Bash, Path::new("/bin/ghfetch"));
        for original in ["", "export A=1\n", "export A=1", "alias x=y\n\n# end\n"] {
            let once = insert_block(original, &block);
            let twice = insert_block(&once, &block);
            assert_eq!(once, twice, "not idempotent for {:?}", original);
            assert_eq!(once.matches(BEGIN).count(), 1);
            let removed = remove_block(&once).unwrap();
            let expected = if original.is_empty() || original.ends_with('\n') {
                original.to_string()
            } else {
                format!("{}\n", original)
            };
            assert_eq!(removed, expected, "roundtrip for {:?}", original);
        }
        assert!(remove_block("no block here\n").is_none());
    }

    #[test]
    fn existing_block_is_replaced_in_place() {
        let old = format!("a\n{}\nold contents\n{}\nb\n", BEGIN, END);
        let new_block = snippet(Shell::Zsh, Path::new("/new/ghfetch"));
        let out = insert_block(&old, &new_block);
        assert!(out.starts_with("a\n"));
        assert!(out.ends_with("b\n"));
        assert!(out.contains("/new/ghfetch") && !out.contains("old contents"));
        assert_eq!(out.matches(BEGIN).count(), 1);
    }

    #[test]
    fn install_and_uninstall_on_disk() {
        let home = tmp_home("disk");
        let rc = home.join(".zshrc");
        std::fs::write(&rc, "# mine\nsetopt autocd\n").unwrap();
        let exe = Path::new("/opt/ghfetch");
        assert_eq!(install(Shell::Zsh, exe, &rc).unwrap(), Change::Added);
        assert_eq!(install(Shell::Zsh, exe, &rc).unwrap(), Change::Unchanged);
        assert!(is_installed(&rc));
        assert_eq!(
            install(Shell::Zsh, Path::new("/other"), &rc).unwrap(),
            Change::Updated
        );
        assert_eq!(uninstall(Shell::Zsh, &rc).unwrap(), Change::Removed);
        assert_eq!(
            std::fs::read_to_string(&rc).unwrap(),
            "# mine\nsetopt autocd\n"
        );
        assert_eq!(uninstall(Shell::Zsh, &rc).unwrap(), Change::Absent);

        // fish: a file of our own, deleted on uninstall.
        let fish = rc_path(Shell::Fish, &home, &no_env);
        assert_eq!(install(Shell::Fish, exe, &fish).unwrap(), Change::Added);
        assert_eq!(uninstall(Shell::Fish, &fish).unwrap(), Change::Removed);
        assert!(!fish.exists());
        let _ = std::fs::remove_dir_all(home);
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_rc_files_stay_symlinks() {
        let home = tmp_home("link");
        let real = home.join("dotfiles-zshrc");
        std::fs::write(&real, "x=1\n").unwrap();
        let link = home.join(".zshrc");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        install(Shell::Zsh, Path::new("/opt/ghfetch"), &link).unwrap();
        assert!(std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert!(std::fs::read_to_string(&real).unwrap().contains(BEGIN));
        uninstall(Shell::Zsh, &link).unwrap();
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "x=1\n");
        let _ = std::fs::remove_dir_all(home);
    }
}
