//! Minimal process-tree helpers (`/proc` on Linux and Android, no subprocesses).

/// Shell binaries recognised when walking the process tree.
pub const SHELLS: &[&str] = &[
    "zsh", "bash", "fish", "sh", "dash", "ksh", "mksh", "tcsh", "csh", "nu", "elvish", "xonsh",
    "ion", "yash", "oksh", "pwsh",
];

/// Wrappers that sit between a shell and its terminal and should be skipped.
const WRAPPERS: &[&str] = &[
    "sudo", "su", "doas", "login", "script", "ghfetch", "env", "nohup", "time", "strace",
];

/// Strip a leading `-` (login shells) and any directory from a process name.
pub fn normalize_name(name: &str) -> &str {
    let name = name.trim();
    let name = name.strip_prefix('-').unwrap_or(name);
    name.rsplit('/').next().unwrap_or(name)
}

pub fn is_shell(name: &str) -> bool {
    SHELLS.contains(&normalize_name(name))
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn read_stat(pid: u32) -> Option<(String, u32)> {
    let stat = std::fs::read_to_string(format!("/proc/{}/stat", pid)).ok()?;
    // Format: "pid (comm) state ppid ..."; comm may contain spaces/parens.
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    let comm = stat[open + 1..close].to_string();
    let ppid = stat[close + 1..].split_whitespace().nth(1)?.parse().ok()?;
    Some((comm, ppid))
}

/// Ancestor process names, nearest first (parent, grandparent, ...).
#[cfg(any(target_os = "linux", target_os = "android"))]
pub fn ancestors(max_depth: usize) -> Vec<String> {
    let mut names = Vec::new();
    let mut pid = std::os::unix::process::parent_id();
    for _ in 0..max_depth {
        if pid <= 1 {
            break;
        }
        match read_stat(pid) {
            Some((comm, ppid)) => {
                names.push(comm);
                pid = ppid;
            }
            None => break,
        }
    }
    names
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
pub fn ancestors(_max_depth: usize) -> Vec<String> {
    Vec::new()
}

/// The shell that launched ghfetch, if the nearest real ancestor is a shell.
pub fn parent_shell(ancestors: &[String]) -> Option<String> {
    ancestors
        .iter()
        .map(|n| normalize_name(n))
        .find(|n| !WRAPPERS.contains(n))
        .filter(|n| is_shell(n))
        .map(str::to_string)
}

/// First ancestor that is neither a shell nor a wrapper: normally the terminal
/// emulator (or a multiplexer / sshd).
pub fn terminal_ancestor(ancestors: &[String]) -> Option<String> {
    ancestors
        .iter()
        .map(|n| normalize_name(n))
        .find(|n| !is_shell(n) && !WRAPPERS.contains(n))
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn detects_parent_shell_through_wrappers() {
        assert_eq!(
            parent_shell(&v(&["sudo", "-zsh", "kitty"])),
            Some("zsh".into())
        );
        assert_eq!(parent_shell(&v(&["kitty"])), None);
    }

    #[test]
    fn terminal_ancestor_skips_shells() {
        assert_eq!(
            terminal_ancestor(&v(&["zsh", "bash", "foot", "Hyprland"])),
            Some("foot".into())
        );
        assert_eq!(terminal_ancestor(&v(&["zsh"])), None);
    }

    #[test]
    fn normalizes_login_shell_names() {
        assert_eq!(normalize_name("-bash"), "bash");
        assert_eq!(normalize_name("/usr/bin/fish"), "fish");
        assert!(is_shell("-zsh"));
        assert!(!is_shell("kitty"));
    }
}
