use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub username: String,
    pub github_token: Option<String>,
    /// Where the token came from (for `--doctor`; never the token itself).
    #[serde(skip)]
    pub token_source: &'static str,
    pub cache: CacheConfig,
    pub display: DisplayConfig,
    pub icons: IconsConfig,
    pub profile: ProfileConfig,
    pub startup: StartupConfig,
}

/// Automatic run in new interactive terminals (`ghfetch --startup`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StartupConfig {
    pub enabled: bool,
    pub skip_ssh: bool,
    pub skip_multiplexer: bool,
    pub once_per_shell: bool,
}

impl Default for StartupConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            skip_ssh: true,
            skip_multiplexer: false,
            once_per_shell: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CacheConfig {
    pub avatar_ttl_hours: u64,
    pub profile_ttl_hours: u64,
    pub contributions_ttl_hours: u64,
    pub cache_dir: String,
}

impl Default for CacheConfig {
    fn default() -> Self {
        Self {
            avatar_ttl_hours: 24,
            profile_ttl_hours: 1,
            contributions_ttl_hours: 2,
            cache_dir: ".cache/ghfetch".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplayConfig {
    pub show_avatar: bool,
    pub show_system_info: bool,
    /// Identity header: username, name, bio.
    pub show_header: bool,
    pub show_greeting: bool,
    /// GitHub statistics block (followers, repos, stars, languages...).
    pub show_profile_info: bool,
    pub show_top_repos: bool,
    pub max_repos: usize,
    pub repo_descriptions: bool,
    /// Avatar width in cells; computed from the layout when unset.
    pub avatar_width: Option<usize>,
    /// Label icons: auto, nerd or none.
    pub icons: String,
    /// Older switch for icons: `true` still forces Nerd Font icons. After
    /// startup it holds the effective decision used by the renderer.
    pub nerd_font_icons: bool,
    pub max_contrib_weeks: usize,
    /// Text avatar color depth: auto, truecolor, 256, 16, ascii.
    pub avatar_mode: String,
    /// Avatar renderer: auto, kitty, sixel, iterm2, blocks, ascii.
    pub image_protocol: String,
    /// Usage bars.
    pub visuals: bool,
    /// Characters: auto (from the terminal and locale), unicode or ascii.
    pub charset: String,
    /// System rows to show, in order. Unset = built-in default list.
    pub system_fields: Option<Vec<String>>,
}

impl Default for DisplayConfig {
    fn default() -> Self {
        Self {
            show_avatar: true,
            show_system_info: true,
            show_header: true,
            show_greeting: false,
            show_profile_info: true,
            show_top_repos: true,
            max_repos: 5,
            repo_descriptions: false,
            avatar_width: None,
            icons: "auto".to_string(),
            nerd_font_icons: false,
            max_contrib_weeks: 53,
            avatar_mode: "auto".to_string(),
            image_protocol: "auto".to_string(),
            visuals: true,
            charset: "auto".to_string(),
            system_fields: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct IconsConfig {
    /// Per-key Nerd Font glyph overrides (used with `nerd_font_icons`).
    pub overrides: std::collections::HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileConfig {
    pub show_bio: bool,
    pub show_location: bool,
    pub show_company: bool,
    pub show_blog: bool,
    pub show_twitter: bool,
    pub show_created_at: bool,
    pub show_followers: bool,
    pub show_following: bool,
    pub show_public_repos: bool,
    pub show_public_gists: bool,
    pub show_hireable: bool,
}

impl Default for ProfileConfig {
    fn default() -> Self {
        Self {
            show_bio: true,
            show_location: true,
            show_company: true,
            show_blog: true,
            show_twitter: true,
            show_created_at: true,
            show_followers: true,
            show_following: true,
            show_public_repos: true,
            show_public_gists: true,
            show_hireable: true,
        }
    }
}

pub fn config_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("GHFETCH_CONFIG") {
        return Some(PathBuf::from(p));
    }
    dirs::config_dir().map(|d| d.join("ghfetch").join("config.toml"))
}

fn resolve_cache_dir(raw: &str) -> PathBuf {
    if raw.starts_with('~') {
        if let Some(home) = dirs::home_dir() {
            let rest = raw
                .strip_prefix("~/")
                .unwrap_or(raw.strip_prefix('~').unwrap_or(""));
            return home.join(rest);
        }
    }
    if raw == ".cache/ghfetch" {
        if let Some(cache) = dirs::cache_dir() {
            return cache.join("ghfetch");
        }
    }
    if raw.starts_with('.') {
        if let Some(home) = dirs::home_dir() {
            return home.join(raw);
        }
    }
    PathBuf::from(raw)
}

/// The commented default configuration (also shipped as config.example.toml).
pub const TEMPLATE: &str = include_str!("../config.example.toml");

/// The template with `username` filled in.
pub fn template_for(username: &str) -> String {
    let quoted = toml::Value::String(username.to_string()).to_string();
    TEMPLATE.replacen("username = \"\"", &format!("username = {}", quoted), 1)
}

/// Writes the template to `path` unless a file already exists there.
/// Returns whether a file was created.
pub fn init_at(path: &Path, username: &str) -> std::io::Result<bool> {
    if path.exists() {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // create_new: never clobber a file that appeared in the meantime.
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    std::io::Write::write_all(&mut f, template_for(username).as_bytes())?;
    Ok(true)
}

/// Sets `[startup] enabled` in an existing config, keeping comments and
/// formatting intact.
pub fn set_startup_enabled(contents: &str, enabled: bool) -> Result<String, String> {
    let mut doc = contents
        .parse::<toml_edit::DocumentMut>()
        .map_err(|e| e.to_string())?;
    if !doc.contains_table("startup") {
        if enabled == StartupConfig::default().enabled {
            // Already the effective value: leave the user's file alone.
            return Ok(contents.to_string());
        }
        doc["startup"] = toml_edit::table();
    }
    let table = doc["startup"]
        .as_table_mut()
        .ok_or("[startup] is not a table")?;
    match table.get_mut("enabled").and_then(|i| i.as_value_mut()) {
        Some(v) => {
            let decor = v.decor().clone();
            *v = toml_edit::Value::from(enabled);
            *v.decor_mut() = decor;
        }
        None => {
            table.insert("enabled", toml_edit::value(enabled));
        }
    }
    Ok(doc.to_string())
}

pub fn parse(contents: &str) -> Result<Config, toml::de::Error> {
    toml::from_str::<Config>(contents)
}

/// `token` file next to the config file.
pub fn token_path() -> Option<PathBuf> {
    config_path().and_then(|p| p.parent().map(|d| d.join("token")))
}

/// Reads the token file, refusing it if other users can read it.
fn read_token_file(path: &Path) -> Result<Option<String>, String> {
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(_) => return Ok(None),
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o077 != 0 {
            return Err(format!(
                "ignoring {}: readable by other users (run: chmod 600 {})",
                path.display(),
                path.display()
            ));
        }
    }
    #[cfg(not(unix))]
    let _ = meta;
    let token = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let token = token.trim();
    Ok((!token.is_empty()).then(|| token.to_string()))
}

/// Picks the token: GITHUB_TOKEN, GH_TOKEN, the config file, the token file.
pub fn resolve_token(
    env: &dyn Fn(&str) -> Option<String>,
    from_config: Option<String>,
    token_file: Option<&Path>,
) -> (Option<String>, &'static str, Option<String>) {
    for key in ["GITHUB_TOKEN", "GH_TOKEN"] {
        if let Some(t) = env(key).filter(|t| !t.trim().is_empty()) {
            let source = if key == "GITHUB_TOKEN" {
                "GITHUB_TOKEN"
            } else {
                "GH_TOKEN"
            };
            return (Some(t.trim().to_string()), source, None);
        }
    }
    if let Some(t) = from_config.filter(|t| !t.trim().is_empty()) {
        return (Some(t), "config file", None);
    }
    match token_file.map(read_token_file) {
        Some(Ok(Some(t))) => (Some(t), "token file", None),
        Some(Err(warning)) => (None, "none", Some(warning)),
        _ => (None, "none", None),
    }
}

pub fn load() -> Config {
    let mut cfg = Config::default();

    if let Some(p) = config_path().filter(|p| p.exists()) {
        match std::fs::read_to_string(&p) {
            Ok(contents) => match parse(&contents) {
                Ok(c) => cfg = c,
                Err(e) => eprintln!("ghfetch: ignoring invalid config {}: {}", p.display(), e),
            },
            Err(e) => eprintln!("ghfetch: cannot read {}: {}", p.display(), e),
        }
    }

    let env = |k: &str| std::env::var(k).ok();
    let (token, source, warning) =
        resolve_token(&env, cfg.github_token.take(), token_path().as_deref());
    cfg.github_token = token;
    cfg.token_source = source;
    if let Some(w) = warning {
        eprintln!("ghfetch: {}", w);
    }

    if let Ok(user) = std::env::var("GHFETCH_USERNAME") {
        cfg.username = user;
    }

    cfg.cache.cache_dir = resolve_cache_dir(&cfg.cache.cache_dir)
        .to_string_lossy()
        .to_string();
    cfg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_config_uses_defaults() {
        let c = parse("").unwrap();
        assert_eq!(c.display.image_protocol, "auto");
        assert!(c.display.show_header && c.display.visuals);
        assert_eq!(c.cache.avatar_ttl_hours, 24);
    }

    #[test]
    fn template_parses_to_the_defaults() {
        let t = parse(TEMPLATE).unwrap();
        let d = Config::default();
        assert_eq!(t.display.image_protocol, d.display.image_protocol);
        assert_eq!(t.display.max_repos, d.display.max_repos);
        assert_eq!(t.startup.enabled, d.startup.enabled);
        assert_eq!(t.startup.skip_ssh, d.startup.skip_ssh);
        assert_eq!(t.startup.skip_multiplexer, d.startup.skip_multiplexer);
        assert_eq!(t.startup.once_per_shell, d.startup.once_per_shell);
        assert_eq!(t.cache.avatar_ttl_hours, d.cache.avatar_ttl_hours);
        assert!(t.github_token.is_none());
    }

    #[test]
    fn template_username_is_escaped() {
        let c = parse(&template_for("we\"ird")).unwrap();
        assert_eq!(c.username, "we\"ird");
    }

    #[test]
    fn toggling_startup_keeps_comments() {
        let off = set_startup_enabled(TEMPLATE, false).unwrap();
        assert!(!parse(&off).unwrap().startup.enabled);
        assert!(off.contains("# ghfetch configuration"));
        assert!(off.contains("skip_ssh = true             # stay quiet in SSH sessions"));
        assert_eq!(off.lines().count(), TEMPLATE.lines().count());
        let on = set_startup_enabled(&off, true).unwrap();
        assert_eq!(on, TEMPLATE);
        // Old configs without a [startup] table only change when needed.
        let old = "username = \"x\"\n";
        assert_eq!(set_startup_enabled(old, true).unwrap(), old);
        let added = set_startup_enabled(old, false).unwrap();
        assert!(!parse(&added).unwrap().startup.enabled);
        assert!(set_startup_enabled("not = [valid", true).is_err());
    }

    #[test]
    fn init_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("ghfetch-cfg-{}", std::process::id()));
        let path = dir.join("sub/config.toml");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(init_at(&path, "me").unwrap());
        assert_eq!(
            parse(&std::fs::read_to_string(&path).unwrap())
                .unwrap()
                .username,
            "me"
        );
        std::fs::write(&path, "username = \"mine\"\n").unwrap();
        assert!(!init_at(&path, "other").unwrap());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "username = \"mine\"\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn token_precedence_and_file_permissions() {
        let dir = std::env::temp_dir().join(format!("ghfetch-tok-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("token");
        std::fs::write(&file, "from-file\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let none = |_: &str| None;
        let gh = |k: &str| (k == "GH_TOKEN").then(|| "from-gh".to_string());
        assert_eq!(
            resolve_token(&gh, Some("cfg".into()), Some(&file))
                .0
                .as_deref(),
            Some("from-gh")
        );
        assert_eq!(
            resolve_token(&none, Some("cfg".into()), Some(&file)).1,
            "config file"
        );
        let (t, src, warn) = resolve_token(&none, None, Some(&file));
        assert_eq!(
            (t.as_deref(), src, warn),
            (Some("from-file"), "token file", None)
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
            let (t, _, warn) = resolve_token(&none, None, Some(&file));
            assert!(t.is_none() && warn.unwrap().contains("chmod 600"));
        }
        assert_eq!(resolve_token(&none, None, None).1, "none");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_configs_still_parse() {
        // Keys written by previous versions, including the removed `ghost`.
        let old = r#"
            username = "me"
            [display]
            show_avatar = true
            nerd_font_icons = false
            max_contrib_weeks = 53
            avatar_mode = "truecolor"
            [cache]
            avatar_ttl_hours = 24
            [icons]
            ghost = "x"
        "#;
        let c = parse(old).unwrap();
        assert_eq!(c.username, "me");
        assert_eq!(c.display.avatar_mode, "truecolor");
        assert_eq!(c.cache.profile_ttl_hours, 1);
    }
}
