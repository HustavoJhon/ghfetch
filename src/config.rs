use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub username: String,
    pub github_token: Option<String>,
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
    pub show_contributions: bool,
    /// GitHub statistics block (followers, repos, stars, languages...).
    pub show_profile_info: bool,
    pub show_top_repos: bool,
    pub max_repos: usize,
    pub repo_descriptions: bool,
    /// Avatar width in cells; computed from the layout when unset.
    pub avatar_width: Option<usize>,
    pub nerd_font_icons: bool,
    pub max_contrib_weeks: usize,
    /// Text avatar color depth: auto, truecolor, 256, 16, ascii.
    pub avatar_mode: String,
    /// Avatar renderer: auto, kitty, sixel, iterm2, blocks, ascii.
    pub image_protocol: String,
    /// Usage bars and the palette strip.
    pub visuals: bool,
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
            show_contributions: true,
            show_profile_info: true,
            show_top_repos: true,
            max_repos: 5,
            repo_descriptions: false,
            avatar_width: None,
            nerd_font_icons: false,
            max_contrib_weeks: 53,
            avatar_mode: "auto".to_string(),
            image_protocol: "auto".to_string(),
            visuals: true,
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

pub fn parse(contents: &str) -> Result<Config, toml::de::Error> {
    toml::from_str::<Config>(contents)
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

    if let Ok(token) = std::env::var("GITHUB_TOKEN") {
        cfg.github_token = Some(token);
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
