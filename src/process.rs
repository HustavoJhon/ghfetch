//! Minimal process-tree helpers: `/proc` on Linux and Android, sysinfo's
//! native process APIs elsewhere. No subprocesses.

use std::sync::OnceLock;

/// Shell binaries recognised when walking the process tree.
pub const SHELLS: &[&str] = &[
    "zsh",
    "bash",
    "fish",
    "sh",
    "dash",
    "ksh",
    "mksh",
    "tcsh",
    "csh",
    "nu",
    "elvish",
    "xonsh",
    "ion",
    "yash",
    "oksh",
    "pwsh",
    "powershell",
    "cmd",
];

/// Wrappers that sit between a shell and its terminal and should be skipped.
const WRAPPERS: &[&str] = &[
    "sudo", "su", "doas", "login", "script", "ghfetch", "env", "nohup", "time", "strace",
];

/// Processes above the shell that are not terminals: init systems, desktop
/// shells and WSL's session relays. Reaching one means the terminal cannot
/// be told from the process tree.
fn is_not_a_terminal(name: &str) -> bool {
    matches!(
        name,
        "init" | "systemd" | "launchd" | "explorer" | "SessionLeader" | "wsl" | "wslhost"
    ) || name.starts_with("Relay(")
}

/// Strip a leading `-` (login shells), any directory and a Windows `.exe`
/// suffix from a process name.
pub fn normalize_name(name: &str) -> &str {
    let name = name.trim();
    let name = name.strip_prefix('-').unwrap_or(name);
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    match name.len().checked_sub(4) {
        Some(i) if name.is_char_boundary(i) && name[i..].eq_ignore_ascii_case(".exe") => &name[..i],
        _ => name,
    }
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

/// Ancestor process names, nearest first (parent, grandparent, ...). The
/// tree is walked once per run and shared by every caller.
pub fn ancestors() -> &'static [String] {
    static ANCESTORS: OnceLock<Vec<String>> = OnceLock::new();
    ANCESTORS.get_or_init(|| read_ancestors(12))
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn read_ancestors(max_depth: usize) -> Vec<String> {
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

/// macOS, the BSDs and Windows: parent links from the OS process table.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn read_ancestors(max_depth: usize) -> Vec<String> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let mut names = Vec::new();
    let Ok(me) = sysinfo::get_current_pid() else {
        return names;
    };
    let mut sys = System::new();
    let load = |sys: &mut System, pid: Pid| {
        sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            false,
            ProcessRefreshKind::new(),
        );
    };
    // Windows lists every process in one system call anyway: take a single
    // snapshot instead of one per ancestor.
    if cfg!(windows) {
        sys.refresh_processes_specifics(ProcessesToUpdate::All, false, ProcessRefreshKind::new());
    } else {
        load(&mut sys, me);
    }
    let mut next = sys.process(me).and_then(|p| p.parent());
    for _ in 0..max_depth {
        let Some(pid) = next.filter(|p| p.as_u32() > 1) else {
            break;
        };
        if !cfg!(windows) {
            load(&mut sys, pid);
        }
        let Some(process) = sys.process(pid) else {
            break;
        };
        names.push(process.name().to_string_lossy().into_owned());
        // Windows reuses PIDs, so a stale parent link can loop.
        next = process.parent().filter(|&p| p != pid);
    }
    names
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
/// emulator (or a multiplexer / sshd). `None` when that process is an init
/// system, a desktop shell or a WSL relay rather than a terminal.
pub fn terminal_ancestor(ancestors: &[String]) -> Option<String> {
    ancestors
        .iter()
        .map(|n| normalize_name(n))
        .find(|n| !is_shell(n) && !WRAPPERS.contains(n))
        .filter(|n| !is_not_a_terminal(n))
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

    #[test]
    fn normalizes_windows_process_names() {
        assert_eq!(normalize_name("pwsh.exe"), "pwsh");
        assert_eq!(normalize_name("PowerShell.EXE"), "PowerShell");
        assert_eq!(normalize_name(r"C:\Windows\System32\cmd.exe"), "cmd");
        assert_eq!(normalize_name(".exe"), "");
        assert_eq!(normalize_name("é.exe"), "é");
        assert!(is_shell("powershell.exe") && is_shell("cmd.exe"));
        assert_eq!(
            parent_shell(&v(&["pwsh.exe", "WindowsTerminal.exe"])),
            Some("pwsh".into())
        );
        assert_eq!(
            terminal_ancestor(&v(&["pwsh.exe", "WindowsTerminal.exe"])),
            Some("WindowsTerminal".into())
        );
    }

    #[test]
    fn init_systems_and_relays_are_not_terminals() {
        // WSL: bash <- Relay(123) <- init; Linux VT: bash <- login <- systemd.
        assert_eq!(terminal_ancestor(&v(&["bash", "Relay(123)", "init"])), None);
        assert_eq!(terminal_ancestor(&v(&["bash", "SessionLeader"])), None);
        assert_eq!(terminal_ancestor(&v(&["bash", "login", "systemd"])), None);
        assert_eq!(terminal_ancestor(&v(&["cmd.exe", "explorer.exe"])), None);
        assert_eq!(terminal_ancestor(&v(&["zsh", "launchd"])), None);
    }

    #[test]
    fn walks_the_real_process_tree() {
        // Under `cargo test` there is at least the cargo process above us.
        assert!(!ancestors().is_empty());
        assert!(std::ptr::eq(ancestors(), ancestors()));
    }
}
