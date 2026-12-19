//! Automatic run when a new interactive terminal opens (`ghfetch --startup`).
//!
//! The shell snippet only calls `ghfetch --startup` for interactive shells;
//! every other decision is made here so it can be changed from the config
//! file without touching shell startup files.

use crate::config::StartupConfig;
use crate::terminal::{self, EnvFn};

/// Set in ghfetch's own environment and children: never start inside one.
pub const ACTIVE_ENV: &str = "GHFETCH_ACTIVE";
/// Exported by the shell snippet after a run: the tty that already showed it.
pub const TTY_ENV: &str = "GHFETCH_TTY";

const MIN_COLS: usize = 40;
const MIN_ROWS: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    Disabled,
    InsideGhfetch,
    NotATerminal,
    DumbTerminal,
    Embedded(&'static str),
    Automation,
    Ssh,
    Multiplexer(&'static str),
    AlreadyShown,
    TooSmall,
}

impl Skip {
    pub fn reason(self) -> String {
        match self {
            Skip::Disabled => "disabled in [startup] (enabled = false)".into(),
            Skip::InsideGhfetch => "already running inside ghfetch".into(),
            Skip::NotATerminal => "stdin/stdout is not a terminal".into(),
            Skip::DumbTerminal => "TERM is dumb or unset".into(),
            Skip::Embedded(what) => format!("embedded terminal ({})", what),
            Skip::Automation => "CI / automation environment".into(),
            Skip::Ssh => "SSH session (startup.skip_ssh = true)".into(),
            Skip::Multiplexer(m) => format!("inside {} (startup.skip_multiplexer = true)", m),
            Skip::AlreadyShown => {
                "already shown in this terminal (startup.once_per_shell = true)".into()
            }
            Skip::TooSmall => format!("terminal smaller than {}x{}", MIN_COLS, MIN_ROWS),
        }
    }
}

/// Terminals inside editors/IDEs, where a banner gets in the way.
fn embedded_terminal(env: EnvFn) -> Option<&'static str> {
    let has = |k: &str| env(k).is_some_and(|v| !v.is_empty());
    let program = env("TERM_PROGRAM").unwrap_or_default();
    if program == "vscode" {
        return Some("VS Code");
    }
    if env("TERMINAL_EMULATOR").is_some_and(|v| v.contains("JetBrains")) {
        return Some("JetBrains");
    }
    if has("INSIDE_EMACS") {
        return Some("Emacs");
    }
    if has("NVIM") || has("VIM_TERMINAL") {
        return Some("Vim");
    }
    if has("ZED_TERM") || program == "zed" {
        return Some("Zed");
    }
    None
}

pub struct Context<'a> {
    pub env: EnvFn<'a>,
    pub stdin_tty: bool,
    pub stdout_tty: bool,
    pub cols: usize,
    pub rows: usize,
    /// Device name of this terminal (e.g. /dev/pts/3).
    pub tty: Option<String>,
}

pub fn should_run(cfg: &StartupConfig, ctx: &Context) -> Result<(), Skip> {
    let env = ctx.env;
    let has = |k: &str| env(k).is_some_and(|v| !v.is_empty());
    if !cfg.enabled {
        return Err(Skip::Disabled);
    }
    if has(ACTIVE_ENV) {
        return Err(Skip::InsideGhfetch);
    }
    if !ctx.stdin_tty || !ctx.stdout_tty {
        return Err(Skip::NotATerminal);
    }
    // Windows consoles have no TERM at all; elsewhere a missing one means
    // a bare environment (cron, `env -i`, some IDE runners).
    let term = env("TERM").unwrap_or_default();
    if term == "dumb" || (term.is_empty() && !cfg!(windows)) {
        return Err(Skip::DumbTerminal);
    }
    if let Some(what) = embedded_terminal(env) {
        return Err(Skip::Embedded(what));
    }
    if has("CI") {
        return Err(Skip::Automation);
    }
    if cfg.skip_ssh && terminal::detect_ssh(env) {
        return Err(Skip::Ssh);
    }
    if cfg.skip_multiplexer {
        if let Some(m) = terminal::detect_multiplexer(env) {
            return Err(Skip::Multiplexer(m));
        }
    }
    if cfg.once_per_shell {
        if let (Some(shown), Some(tty)) = (env(TTY_ENV), ctx.tty.as_deref()) {
            if shown == tty {
                return Err(Skip::AlreadyShown);
            }
        }
    }
    if ctx.cols < MIN_COLS || ctx.rows < MIN_ROWS {
        return Err(Skip::TooSmall);
    }
    Ok(())
}

/// The terminal device attached to stdin.
#[cfg(unix)]
pub fn stdin_tty_name() -> Option<String> {
    // SAFETY: ttyname returns a pointer to a static buffer or NULL; it is
    // copied out immediately and ghfetch calls it from a single thread.
    unsafe {
        let p = libc::ttyname(libc::STDIN_FILENO);
        if p.is_null() {
            return None;
        }
        Some(std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned())
    }
}

#[cfg(not(unix))]
pub fn stdin_tty_name() -> Option<String> {
    None
}

pub fn stdin_is_tty() -> bool {
    use std::io::IsTerminal;
    std::io::stdin().is_terminal()
}

/// Starts `ghfetch --update-cache` fully detached (own process group, no
/// stdio), so the shell prompt appears immediately and job control or
/// Ctrl-C in the new shell never touches it.
pub fn spawn_background_refresh(config_path: Option<&str>) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--update-cache")
        .env(ACTIVE_ENV, "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if let Some(p) = config_path {
        cmd.arg("--config").arg(p);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let _ = cmd.spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg() -> StartupConfig {
        StartupConfig::default()
    }

    fn run(cfg: &StartupConfig, pairs: &[(&str, &str)]) -> Result<(), Skip> {
        run_with(cfg, pairs, |_| {})
    }

    fn run_with(
        cfg: &StartupConfig,
        pairs: &[(&str, &str)],
        tweak: impl FnOnce(&mut Context),
    ) -> Result<(), Skip> {
        let mut map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        map.entry("TERM".into()).or_insert("xterm-kitty".into());
        let env = move |k: &str| map.get(k).cloned();
        let mut ctx = Context {
            env: &env,
            stdin_tty: true,
            stdout_tty: true,
            cols: 120,
            rows: 40,
            tty: Some("/dev/pts/3".into()),
        };
        tweak(&mut ctx);
        should_run(cfg, &ctx)
    }

    #[test]
    fn runs_in_a_plain_interactive_terminal() {
        assert_eq!(run(&cfg(), &[]), Ok(()));
    }

    #[test]
    fn defaults_match_documented_values() {
        let c = cfg();
        assert!(c.enabled && c.skip_ssh && !c.skip_multiplexer && c.once_per_shell);
    }

    #[test]
    fn respects_disabled_config() {
        let mut c = cfg();
        c.enabled = false;
        assert_eq!(run(&c, &[]), Err(Skip::Disabled));
    }

    #[test]
    fn never_runs_without_a_terminal() {
        assert_eq!(
            run_with(&cfg(), &[], |c| c.stdout_tty = false),
            Err(Skip::NotATerminal)
        );
        assert_eq!(
            run_with(&cfg(), &[], |c| c.stdin_tty = false),
            Err(Skip::NotATerminal)
        );
        assert_eq!(run(&cfg(), &[("TERM", "dumb")]), Err(Skip::DumbTerminal));
    }

    #[test]
    fn skips_nested_and_repeated_runs() {
        assert_eq!(run(&cfg(), &[(ACTIVE_ENV, "1")]), Err(Skip::InsideGhfetch));
        // Same tty: a nested shell or a re-sourced rc file.
        assert_eq!(
            run(&cfg(), &[(TTY_ENV, "/dev/pts/3")]),
            Err(Skip::AlreadyShown)
        );
        // A different tty is a new terminal window or tab.
        assert_eq!(run(&cfg(), &[(TTY_ENV, "/dev/pts/9")]), Ok(()));
        let mut c = cfg();
        c.once_per_shell = false;
        assert_eq!(run(&c, &[(TTY_ENV, "/dev/pts/3")]), Ok(()));
    }

    #[test]
    fn ssh_is_skipped_unless_configured() {
        let ssh = [("SSH_CONNECTION", "1.2.3.4 5 6.7.8.9 22")];
        assert_eq!(run(&cfg(), &ssh), Err(Skip::Ssh));
        let mut c = cfg();
        c.skip_ssh = false;
        assert_eq!(run(&c, &ssh), Ok(()));
    }

    #[test]
    fn multiplexers_only_skipped_on_request() {
        let tmux = [("TMUX", "/tmp/tmux-1000/default,1,0")];
        assert_eq!(run(&cfg(), &tmux), Ok(()));
        let mut c = cfg();
        c.skip_multiplexer = true;
        assert_eq!(run(&c, &tmux), Err(Skip::Multiplexer("tmux")));
    }

    #[test]
    fn embedded_terminals_and_automation_are_skipped() {
        for (k, v, what) in [
            ("TERM_PROGRAM", "vscode", "VS Code"),
            ("TERMINAL_EMULATOR", "JetBrains-JediTerm", "JetBrains"),
            ("INSIDE_EMACS", "29.1,vterm", "Emacs"),
            ("NVIM", "/run/user/1000/nvim.1.0", "Vim"),
            ("VIM_TERMINAL", "900", "Vim"),
        ] {
            assert_eq!(run(&cfg(), &[(k, v)]), Err(Skip::Embedded(what)), "{}", k);
        }
        assert_eq!(run(&cfg(), &[("CI", "true")]), Err(Skip::Automation));
    }

    #[test]
    fn tiny_terminals_are_skipped() {
        assert_eq!(run_with(&cfg(), &[], |c| c.cols = 30), Err(Skip::TooSmall));
        assert_eq!(run_with(&cfg(), &[], |c| c.rows = 5), Err(Skip::TooSmall));
    }
}
