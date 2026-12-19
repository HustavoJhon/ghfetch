//! End-to-end checks of the real binary in controlled environments: no
//! network (`--offline`), an empty cache, and only the variables each test
//! sets. These cover what unit tests cannot: that the whole program starts,
//! renders and exits cleanly when the environment is unusual.

use std::path::PathBuf;
use std::process::{Command, Output};

struct Sandbox {
    dir: PathBuf,
}

impl Sandbox {
    fn new(name: &str) -> Sandbox {
        let dir = std::env::temp_dir().join(format!("ghfetch-cli-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("home")).unwrap();
        let cache = dir.join("cache");
        std::fs::write(
            dir.join("config.toml"),
            format!(
                "username = \"octocat\"\n[cache]\ncache_dir = {:?}\n",
                cache.to_string_lossy()
            ),
        )
        .unwrap();
        Sandbox { dir }
    }

    fn home(&self) -> PathBuf {
        self.dir.join("home")
    }

    /// ghfetch with a cleared environment plus `vars`.
    fn cmd(&self, vars: &[(&str, &str)], args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_ghfetch"));
        c.env_clear()
            .env("GHFETCH_CONFIG", self.dir.join("config.toml"))
            .args(args);
        // Windows needs these to start processes and find its own paths.
        for k in [
            "SystemRoot",
            "SystemDrive",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
        ] {
            if let Some(v) = std::env::var_os(k) {
                c.env(k, v);
            }
        }
        for (k, v) in vars {
            c.env(k, v);
        }
        c
    }

    fn run(&self, vars: &[(&str, &str)], args: &[&str]) -> Output {
        self.cmd(vars, args).output().expect("ghfetch runs")
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn stdout(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).expect("UTF-8 output")
}

fn home_vars(sb: &Sandbox) -> Vec<(&'static str, String)> {
    vec![("HOME", sb.home().to_string_lossy().into_owned())]
}

fn as_refs<'a>(v: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
    v.iter().map(|(k, s)| (*k, s.as_str())).collect()
}

fn dashboard(sb: &Sandbox, extra: &[(&'static str, &str)], args: &[&str]) -> (Output, String) {
    let mut vars = home_vars(sb);
    vars.extend(extra.iter().map(|(k, v)| (*k, v.to_string())));
    let mut all = vec!["--offline"];
    all.extend_from_slice(args);
    let out = sb.run(&as_refs(&vars), &all);
    let text = stdout(&out);
    (out, text)
}

#[test]
fn piped_output_has_no_escapes_icons_or_images() {
    let sb = Sandbox::new("pipe");
    let (out, text) = dashboard(
        &sb,
        &[
            ("TERM", "xterm-kitty"),
            ("KITTY_WINDOW_ID", "1"),
            ("LANG", "en_US.UTF-8"),
        ],
        &[],
    );
    assert!(out.status.success(), "{:?}", out);
    assert!(text.contains("SYSTEM"), "{}", text);
    assert!(!text.contains('\x1b'), "escape sequence in piped output");
    // Nerd Font icons live in the Private Use Areas.
    assert!(!text
        .chars()
        .any(|c| ('\u{e000}'..='\u{f8ff}').contains(&c) || c >= '\u{f0000}'));
    // Offline without a cache: a note instead of the GitHub sections.
    assert!(text.contains("GitHub data unavailable"));
}

#[test]
fn no_color_dumb_and_forced_color() {
    let sb = Sandbox::new("color");
    for vars in [
        vec![("NO_COLOR", "1"), ("TERM", "xterm-256color")],
        vec![("TERM", "dumb")],
    ] {
        let (out, text) = dashboard(&sb, &vars, &[]);
        assert!(out.status.success());
        assert!(!text.contains('\x1b'), "{:?}", vars);
    }
    // TERM=dumb also means plain characters.
    let (_, text) = dashboard(&sb, &[("TERM", "dumb"), ("LANG", "en_US.UTF-8")], &[]);
    assert!(text.is_ascii(), "{}", text);
    // An explicit --color always still colors a pipe.
    let (_, text) = dashboard(&sb, &[("TERM", "xterm-256color")], &["--color", "always"]);
    assert!(text.contains("\x1b["));
}

#[test]
fn ascii_mode_and_ascii_locales() {
    let sb = Sandbox::new("ascii");
    let (_, text) = dashboard(
        &sb,
        &[("TERM", "xterm-kitty"), ("LANG", "en_US.UTF-8")],
        &["--ascii"],
    );
    assert!(text.is_ascii() && text.contains("SYSTEM"), "{}", text);
    // An unknown terminal in the C locale gets ASCII without being asked.
    if !cfg!(windows) {
        let (_, text) = dashboard(&sb, &[("TERM", "xterm"), ("LANG", "C")], &[]);
        assert!(text.is_ascii(), "{}", text);
        let (_, text) = dashboard(&sb, &[("TERM", "xterm"), ("LANG", "en_US.UTF-8")], &[]);
        assert!(!text.is_ascii());
    }
}

#[test]
fn narrow_columns_never_overflow() {
    let sb = Sandbox::new("narrow");
    for cols in ["20", "24", "32", "40", "60", "80"] {
        let (out, text) = dashboard(
            &sb,
            &[
                ("COLUMNS", cols),
                ("TERM", "xterm-256color"),
                ("LANG", "en_US.UTF-8"),
            ],
            &[],
        );
        assert!(out.status.success());
        let max: usize = cols.parse().unwrap();
        for line in text.lines() {
            assert!(line.chars().count() <= max, "COLUMNS={} {:?}", cols, line);
        }
    }
}

#[test]
fn survives_missing_tools_variables_and_home() {
    let sb = Sandbox::new("bare");
    // No PATH at all: git, lspci, wmctrl, rpm... are all missing.
    let (out, text) = dashboard(&sb, &[("PATH", "")], &[]);
    assert!(out.status.success(), "{:?}", out);
    assert!(text.contains("SYSTEM"));
    // No HOME, no TERM, nothing but the config path.
    let out = sb.run(&[], &["--offline"]);
    assert!(out.status.success(), "{:?}", out);
    let out = sb.run(&[], &["--doctor"]);
    assert!(out.status.success());
    assert!(stdout(&out).contains("terminal"));
}

#[test]
fn contributions_offline_without_cache_fails_cleanly() {
    let sb = Sandbox::new("contrib");
    let vars = home_vars(&sb);
    let out = sb.run(&as_refs(&vars), &["contributions", "--offline"]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("no cached contributions"), "{}", err);
    assert!(out.stdout.is_empty());
}

/// Termux is recognised from its environment, so its code paths run on
/// any Unix: packages from $PREFIX, the terminal name, the /data label.
#[cfg(unix)]
#[test]
fn termux_environment_is_recognised() {
    let sb = Sandbox::new("termux");
    let prefix = sb.dir.join("usr");
    let dpkg = prefix.join("var/lib/dpkg");
    std::fs::create_dir_all(&dpkg).unwrap();
    let installed = "Package: a\nStatus: install ok installed\n\n";
    std::fs::write(
        dpkg.join("status"),
        format!(
            "{0}{0}{0}Package: gone\nStatus: deinstall ok config-files\n",
            installed
        ),
    )
    .unwrap();
    let p = prefix.to_string_lossy().into_owned();
    let (out, text) = dashboard(
        &sb,
        &[
            ("TERMUX_VERSION", "0.118.1"),
            ("PREFIX", &p),
            ("TERM", "xterm-256color"),
            ("LANG", "en_US.UTF-8"),
            ("COLUMNS", "40"),
        ],
        &[],
    );
    assert!(out.status.success());
    assert!(text.contains("3 (dpkg)"), "{}", text);
    assert!(text.contains("Termux 0.118.1"), "{}", text);
    assert!(text.contains("Disk (/data)"), "{}", text);

    let doctor = sb.run(
        &[
            ("TERMUX_VERSION", "0.118.1"),
            ("PREFIX", &p),
            ("TERM", "xterm-256color"),
        ],
        &["--doctor"],
    );
    let report = stdout(&doctor);
    assert!(report.contains("Termux"), "{}", report);
    assert!(report.contains("native protocol    none"), "{}", report);
}
