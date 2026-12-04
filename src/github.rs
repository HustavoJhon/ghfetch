use crate::cache::Cache;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitHubProfile {
    pub login: String,
    pub name: Option<String>,
    pub bio: Option<String>,
    pub avatar_url: String,
    pub followers: u64,
    pub following: u64,
    pub public_repos: u64,
    pub location: Option<String>,
    pub company: Option<String>,
    pub blog: Option<String>,
    pub twitter_username: Option<String>,
    pub created_at: Option<String>,
    pub public_gists: u64,
    pub hireable: Option<bool>,
}

/// One day of the contribution calendar.
///
/// `level` is GitHub's own intensity bucket (0 = none .. 4 = highest quartile),
/// taken verbatim from the API or the public HTML. It is never derived from
/// guessed counts.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContributionDay {
    pub date: String,
    pub count: u32,
    pub level: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContributionWeek {
    pub days: Vec<ContributionDay>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContributionData {
    pub weeks: Vec<ContributionWeek>,
    pub total: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoInfo {
    pub name: String,
    pub stargazers_count: u64,
    pub language: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub fork: bool,
    #[serde(default)]
    pub archived: bool,
}

/// How network access is allowed for a fetch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchPolicy {
    /// Use fresh cache; otherwise fetch, falling back to stale cache on error.
    Normal,
    /// Never touch the network; stale cache is acceptable.
    CacheOnly,
    /// Always fetch; fall back to stale cache on error.
    Refresh,
}

/// A fetched value plus whether it needs refreshing (missing or stale).
/// Which contributions to fetch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    /// The last 12 months, as on the GitHub profile.
    LastYear,
    /// One calendar year; the current one ends at `today`.
    Year { year: i32, today: NaiveDate },
}

impl Period {
    /// Inclusive date range, or `None` for GitHub's default (last year).
    pub fn range(self) -> Option<(NaiveDate, NaiveDate)> {
        match self {
            Period::LastYear => None,
            Period::Year { year, today } => {
                let from = NaiveDate::from_ymd_opt(year, 1, 1)?;
                let end = NaiveDate::from_ymd_opt(year, 12, 31)?;
                Some((from, end.min(today)))
            }
        }
    }
}

pub struct Fetched<T> {
    pub value: Option<T>,
    pub needs_refresh: bool,
    /// Why the network request failed, if it did.
    pub error: Option<String>,
}

impl<T> Fetched<T> {
    fn fresh(value: T) -> Self {
        Self {
            value: Some(value),
            needs_refresh: false,
            error: None,
        }
    }
}

pub struct GitHubClient {
    token: Option<String>,
    cache: Cache,
    agent: ureq::Agent,
    policy: FetchPolicy,
    quiet: bool,
}

const USER_AGENT: &str = concat!("ghfetch/", env!("CARGO_PKG_VERSION"));

pub fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(3))
        .timeout(std::time::Duration::from_secs(8))
        .build()
}

impl GitHubClient {
    pub fn new(token: Option<String>, cache: Cache, policy: FetchPolicy, quiet: bool) -> Self {
        Self {
            token,
            cache,
            agent: http_agent(),
            policy,
            quiet,
        }
    }

    pub fn policy(&self) -> FetchPolicy {
        self.policy
    }

    fn warn(&self, msg: std::fmt::Arguments) {
        if !self.quiet {
            eprintln!("ghfetch: {}", msg);
        }
    }

    /// Shared cache/network/stale-fallback logic for every resource.
    fn cached<T, F>(&self, key: &str, ttl_hours: u64, fetch: F) -> Fetched<T>
    where
        T: serde::de::DeserializeOwned + serde::Serialize,
        F: FnOnce() -> Result<T, String>,
    {
        let stale = match self.cache.read::<T>(key, ttl_hours) {
            Some(e) if e.fresh && self.policy != FetchPolicy::Refresh => {
                return Fetched::fresh(e.value)
            }
            Some(e) => Some(e.value),
            None => None,
        };
        if self.policy == FetchPolicy::CacheOnly {
            return Fetched {
                value: stale,
                needs_refresh: true,
                error: None,
            };
        }
        match fetch() {
            Ok(value) => {
                self.cache.set(key, &value);
                Fetched::fresh(value)
            }
            Err(e) => {
                self.warn(format_args!("{}", e));
                Fetched {
                    value: stale,
                    needs_refresh: true,
                    error: Some(e),
                }
            }
        }
    }

    fn get(&self, url: &str) -> Result<ureq::Response, String> {
        let mut req = self.agent.get(url).set("User-Agent", USER_AGENT);
        if let Some(ref t) = self.token {
            req = req.set("Authorization", &format!("Bearer {}", t));
        }
        req.call().map_err(|e| describe_error(url, e))
    }

    pub fn fetch_profile(&self, username: &str, ttl_hours: u64) -> Fetched<GitHubProfile> {
        let key = format!("profile_{}", username);
        self.cached(&key, ttl_hours, || {
            let url = format!("https://api.github.com/users/{}", username);
            self.get(&url)?
                .into_json()
                .map_err(|e| format!("invalid profile response: {}", e))
        })
    }

    /// Owned, non-fork repositories sorted by stars (descending).
    ///
    /// The `/users/:user/repos` endpoint does not accept `sort=stars`, so the
    /// list is fetched once (up to 100 repos) and ranked locally.
    pub fn fetch_repos(&self, username: &str, ttl_hours: u64) -> Fetched<Vec<RepoInfo>> {
        let key = format!("repos_v2_{}", username);
        self.cached(&key, ttl_hours, || {
            let url = format!(
                "https://api.github.com/users/{}/repos?type=owner&per_page=100&sort=pushed",
                username
            );
            let repos: Vec<RepoInfo> = self
                .get(&url)?
                .into_json()
                .map_err(|e| format!("invalid repos response: {}", e))?;
            Ok(rank_repos(repos))
        })
    }

    /// Contribution calendar for the last 12 months, or for one calendar
    /// year (cut at `today` for the current year).
    pub fn fetch_contributions(
        &self,
        username: &str,
        period: Period,
        ttl_hours: u64,
    ) -> Fetched<ContributionData> {
        let key = match period {
            Period::LastYear => format!("contrib_v2_{}", username),
            Period::Year { year, .. } => format!("contrib_v2_{}_{}", username, year),
        };
        let range = period.range();
        self.cached(&key, ttl_hours, || {
            if let Some(ref token) = self.token {
                match self.fetch_contributions_graphql(username, token, range) {
                    Ok(data) => return Ok(data),
                    Err(e) => self.warn(format_args!("{} (falling back to HTML)", e)),
                }
            }
            let mut url = format!("https://github.com/users/{}/contributions", username);
            if let Some((from, to)) = range {
                url.push_str(&format!("?from={}&to={}", from, to));
            }
            let html = self
                .agent
                .get(&url)
                .set("User-Agent", USER_AGENT)
                .call()
                .map_err(|e| describe_error(&url, e))?
                .into_string()
                .map_err(|e| e.to_string())?;
            parse_contributions_html(&html).ok_or_else(|| "could not parse contributions".into())
        })
    }

    fn fetch_contributions_graphql(
        &self,
        username: &str,
        token: &str,
        range: Option<(NaiveDate, NaiveDate)>,
    ) -> Result<ContributionData, String> {
        // Variables are passed separately so the login is never spliced into
        // the query text. Null bounds mean "the last year".
        let bound = |d: Option<String>| d.map_or(serde_json::Value::Null, serde_json::Value::from);
        let body = serde_json::json!({
            "query": "query($login: String!, $from: DateTime, $to: DateTime) { user(login: $login) { contributionsCollection(from: $from, to: $to) { contributionCalendar { totalContributions weeks { contributionDays { contributionCount contributionLevel date } } } } } }",
            "variables": {
                "login": username,
                "from": bound(range.map(|(f, _)| format!("{}T00:00:00Z", f))),
                "to": bound(range.map(|(_, t)| format!("{}T23:59:59Z", t))),
            },
        });
        let json: serde_json::Value = self
            .agent
            .post("https://api.github.com/graphql")
            .set("Authorization", &format!("Bearer {}", token))
            .set("User-Agent", USER_AGENT)
            .send_json(body)
            .map_err(|e| describe_error("GraphQL", e))?
            .into_json()
            .map_err(|e| e.to_string())?;
        parse_graphql_calendar(&json).ok_or_else(|| "unexpected GraphQL response".into())
    }

    /// Avatar bytes, requested at `size` pixels so GitHub resizes server-side.
    pub fn fetch_avatar(&self, avatar_url: &str, size: u32, ttl_hours: u64) -> Fetched<Vec<u8>> {
        let key = format!("avatar_{}_{}", avatar_key(avatar_url), size);
        let stale = match self.cache.read_raw(&key, ttl_hours) {
            Some(e) if e.fresh && self.policy != FetchPolicy::Refresh => {
                return Fetched::fresh(e.value)
            }
            Some(e) => Some(e.value),
            None => None,
        };
        if self.policy == FetchPolicy::CacheOnly {
            return Fetched {
                value: stale,
                needs_refresh: true,
                error: None,
            };
        }
        let sep = if avatar_url.contains('?') { '&' } else { '?' };
        let url = format!("{}{}s={}", avatar_url, sep, size);
        let result = self
            .agent
            .get(&url)
            .set("User-Agent", USER_AGENT)
            .call()
            .map_err(|e| describe_error(&url, e))
            .and_then(|resp| {
                let mut data = Vec::with_capacity(32 * 1024);
                resp.into_reader()
                    .take(8 * 1024 * 1024)
                    .read_to_end(&mut data)
                    .map_err(|e| e.to_string())?;
                Ok(data)
            });
        match result {
            Ok(data) => {
                self.cache.set_raw(&key, &data);
                Fetched::fresh(data)
            }
            Err(e) => {
                self.warn(format_args!("{}", e));
                Fetched {
                    value: stale,
                    needs_refresh: true,
                    error: Some(e),
                }
            }
        }
    }
}

/// Stable cache key for an avatar URL ("…/u/12345?v=4" -> "u_12345").
fn avatar_key(url: &str) -> String {
    let path = url.split('?').next().unwrap_or(url);
    let mut parts = path.rsplit('/');
    let last = parts.next().unwrap_or("avatar");
    let prev = parts.next().unwrap_or("");
    format!("{}_{}", prev, last)
}

fn describe_error(what: &str, e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(403, _) | ureq::Error::Status(429, _) => format!(
            "GitHub rate limit reached for {} (set GITHUB_TOKEN or a token file to raise it)",
            what
        ),
        ureq::Error::Status(404, _) => format!("not found: {}", what),
        ureq::Error::Status(code, _) => format!("HTTP {} for {}", code, what),
        ureq::Error::Transport(t) => format!("network error for {}: {}", what, t),
    }
}

pub fn rank_repos(repos: Vec<RepoInfo>) -> Vec<RepoInfo> {
    let mut owned: Vec<RepoInfo> = repos.into_iter().filter(|r| !r.fork).collect();
    owned.sort_by(|a, b| {
        b.stargazers_count
            .cmp(&a.stargazers_count)
            .then_with(|| a.archived.cmp(&b.archived))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    owned
}

fn graphql_level(s: &str) -> u8 {
    match s {
        "FIRST_QUARTILE" => 1,
        "SECOND_QUARTILE" => 2,
        "THIRD_QUARTILE" => 3,
        "FOURTH_QUARTILE" => 4,
        _ => 0,
    }
}

pub fn parse_graphql_calendar(json: &serde_json::Value) -> Option<ContributionData> {
    let calendar = json.pointer("/data/user/contributionsCollection/contributionCalendar")?;
    let total = calendar.get("totalContributions")?.as_u64()? as u32;
    let weeks_raw = calendar.get("weeks")?.as_array()?;
    let mut weeks = Vec::with_capacity(weeks_raw.len());
    for w in weeks_raw {
        let days_raw = w.get("contributionDays")?.as_array()?;
        let mut days = Vec::with_capacity(days_raw.len());
        for d in days_raw {
            days.push(ContributionDay {
                count: d.get("contributionCount")?.as_u64()? as u32,
                level: graphql_level(d.get("contributionLevel")?.as_str()?),
                date: d.get("date")?.as_str()?.to_string(),
            });
        }
        weeks.push(ContributionWeek { days });
    }
    Some(ContributionData { weeks, total })
}

/// Parses the public `github.com/users/<u>/contributions` fragment.
///
/// Cells carry `data-date`, `data-level` and an id `contribution-day-component-<row>-<col>`;
/// the exact count lives in a `<tool-tip for="...">N contributions on ...</tool-tip>`.
pub fn parse_contributions_html(html: &str) -> Option<ContributionData> {
    let table_start = html.find("<table")?;
    let table_end = html[table_start..].find("</table>")?;
    let table = &html[table_start..table_start + table_end];

    let counts = parse_tooltip_counts(html);
    let total = extract_total_from_html(html);

    // (col, row, day)
    let mut cells: Vec<(usize, usize, ContributionDay)> = Vec::new();
    let mut max_col = 0usize;

    for tag in table.split("<td").skip(1) {
        let tag = match tag.find('>') {
            Some(end) => &tag[..end],
            None => continue,
        };
        let Some(level) = extract_attr(tag, "data-level") else {
            continue;
        };
        let Some(date) = extract_attr(tag, "data-date") else {
            continue;
        };
        let id = extract_attr(tag, "id").unwrap_or("");
        let mut parts = id.rsplitn(3, '-');
        let col = parts.next().and_then(|s| s.parse::<usize>().ok());
        let row = parts.next().and_then(|s| s.parse::<usize>().ok());
        let (Some(col), Some(row)) = (col, row) else {
            continue;
        };
        let level = level.parse::<u8>().unwrap_or(0).min(4);
        let count = counts.get(id).copied().unwrap_or(0);
        max_col = max_col.max(col);
        cells.push((
            col,
            row,
            ContributionDay {
                date: date.to_string(),
                count,
                level,
            },
        ));
    }

    if cells.is_empty() {
        return None;
    }

    // Rows are weekdays (0 = Sunday); sort each column by row so partial
    // first/last weeks keep their real dates.
    let mut weeks: Vec<Vec<(usize, ContributionDay)>> = vec![Vec::new(); max_col + 1];
    for (col, row, day) in cells {
        weeks[col].push((row, day));
    }
    let weeks: Vec<ContributionWeek> = weeks
        .into_iter()
        .filter(|w| !w.is_empty())
        .map(|mut w| {
            w.sort_by_key(|(row, _)| *row);
            ContributionWeek {
                days: w.into_iter().map(|(_, d)| d).collect(),
            }
        })
        .collect();

    let total = total.unwrap_or_else(|| weeks.iter().flat_map(|w| &w.days).map(|d| d.count).sum());
    Some(ContributionData { weeks, total })
}

fn parse_tooltip_counts(html: &str) -> HashMap<&str, u32> {
    let mut map = HashMap::new();
    for chunk in html.split("<tool-tip").skip(1) {
        let Some(tag_end) = chunk.find('>') else {
            continue;
        };
        let Some(target) = extract_attr(&chunk[..tag_end], "for") else {
            continue;
        };
        let text = &chunk[tag_end + 1..];
        let text = &text[..text.find('<').unwrap_or(text.len())];
        let first = text.split_whitespace().next().unwrap_or("");
        let count = if first.eq_ignore_ascii_case("no") {
            0
        } else {
            first.replace(',', "").parse::<u32>().unwrap_or(0)
        };
        map.insert(target, count);
    }
    map
}

/// The total from the calendar heading: "3,052 contributions in the last
/// year" or "300 contributions in 2024" (the first number in the heading).
fn extract_total_from_html(html: &str) -> Option<u32> {
    let heading = match html.find("js-contribution-activity-description") {
        Some(pos) => {
            let rest = &html[pos..];
            let start = rest.find('>')? + 1;
            let end = rest.find("</h2>")?;
            &rest[start..end]
        }
        // Older markup without the id: the words before "in the last year".
        None => {
            let pos = html.find("in the last year")?;
            let before = &html[..pos];
            let start = before.rfind('>').map_or(0, |p| p + 1);
            &before[start..]
        }
    };
    heading
        .split_whitespace()
        .find_map(|w| w.replace(',', "").parse::<u32>().ok())
}

fn extract_attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
    let mut search = tag;
    loop {
        let pos = search.find(attr)?;
        let before_ok = pos == 0 || search.as_bytes()[pos - 1].is_ascii_whitespace();
        let rest = &search[pos + attr.len()..];
        if before_ok && rest.starts_with("=\"") {
            let rest = &rest[2..];
            let end = rest.find('"')?;
            return Some(&rest[..end]);
        }
        search = &search[pos + attr.len()..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HTML: &str = r#"
    <h2 class="f4 text-normal mb-2">
      3,052
      contributions
        in the last year
    </h2>
    <table class="ContributionCalendar-grid">
      <tbody>
        <tr>
          <td tabindex="0" data-ix="0" data-date="2025-11-30" id="contribution-day-component-0-0" data-level="0" class="ContributionCalendar-day"></td>
          <td tabindex="0" data-ix="1" data-date="2025-12-07" id="contribution-day-component-0-1" data-level="2" class="ContributionCalendar-day"></td>
        </tr>
        <tr>
          <td tabindex="0" data-ix="0" data-date="2025-12-01" id="contribution-day-component-1-0" data-level="4" class="ContributionCalendar-day"></td>
        </tr>
      </tbody>
    </table>
    <tool-tip for="contribution-day-component-0-0" class="sr-only">No contributions on November 30th.</tool-tip>
    <tool-tip for="contribution-day-component-0-1" class="sr-only">7 contributions on December 7th.</tool-tip>
    <tool-tip for="contribution-day-component-1-0" class="sr-only">1,204 contributions on December 1st.</tool-tip>
    "#;

    #[test]
    fn html_parser_uses_real_counts_levels_and_total() {
        let data = parse_contributions_html(HTML).unwrap();
        assert_eq!(data.total, 3052);
        assert_eq!(data.weeks.len(), 2);
        assert_eq!(
            data.weeks[0].days,
            vec![
                ContributionDay {
                    date: "2025-11-30".into(),
                    count: 0,
                    level: 0
                },
                ContributionDay {
                    date: "2025-12-01".into(),
                    count: 1204,
                    level: 4
                },
            ]
        );
        assert_eq!(data.weeks[1].days[0].count, 7);
        assert_eq!(data.weeks[1].days[0].level, 2);
    }

    #[test]
    fn html_total_for_a_calendar_year() {
        let html = r#"<h2 tabindex="-1" id="js-contribution-activity-description" class="f4 text-normal mb-2">
      300
      contributions
        in 2024
    </h2>
    <table><tr><td data-date="2024-01-01" id="contribution-day-component-1-0" data-level="1"></td></tr></table>"#;
        assert_eq!(parse_contributions_html(html).unwrap().total, 300);
    }

    #[test]
    fn year_period_is_clamped_to_today() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();
        let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        assert_eq!(Period::LastYear.range(), None);
        assert_eq!(
            Period::Year { year: 2024, today }.range(),
            Some((d(2024, 1, 1), d(2024, 12, 31)))
        );
        assert_eq!(
            Period::Year { year: 2026, today }.range(),
            Some((d(2026, 1, 1), today))
        );
    }

    #[test]
    fn graphql_parser_maps_levels() {
        let json = serde_json::json!({"data":{"user":{"contributionsCollection":{"contributionCalendar":{
            "totalContributions": 5,
            "weeks":[{"contributionDays":[
                {"contributionCount":0,"contributionLevel":"NONE","date":"2025-01-05"},
                {"contributionCount":5,"contributionLevel":"FOURTH_QUARTILE","date":"2025-01-06"}
            ]}]
        }}}}});
        let data = parse_graphql_calendar(&json).unwrap();
        assert_eq!(data.total, 5);
        assert_eq!(data.weeks[0].days[1].level, 4);
        assert_eq!(data.weeks[0].days[0].level, 0);
    }

    #[test]
    fn repos_are_ranked_by_stars_without_forks() {
        let mk = |name: &str, stars, fork| RepoInfo {
            name: name.into(),
            stargazers_count: stars,
            language: None,
            description: None,
            fork,
            archived: false,
        };
        let ranked = rank_repos(vec![
            mk("b", 3, false),
            mk("fork", 99, true),
            mk("a", 21, false),
            mk("c", 3, false),
        ]);
        let names: Vec<_> = ranked.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["a", "b", "c"]);
    }

    #[test]
    fn avatar_key_is_stable() {
        assert_eq!(
            avatar_key("https://avatars.githubusercontent.com/u/100982198?v=4"),
            "u_100982198"
        );
    }

    #[test]
    fn cache_only_never_hits_network_and_flags_refresh() {
        let dir = std::env::temp_dir().join(format!("ghfetch-gh-{}", std::process::id()));
        let cache = Cache::new(dir.to_str().unwrap());
        let client = GitHubClient::new(None, cache.clone(), FetchPolicy::CacheOnly, true);
        let missing = client.fetch_profile("nobody", 1);
        assert!(missing.value.is_none() && missing.needs_refresh);
        cache.set("repos_v2_someone", &Vec::<RepoInfo>::new());
        let hit = client.fetch_repos("someone", 1);
        assert!(hit.value.is_some() && !hit.needs_refresh);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn extract_attr_does_not_match_suffixes() {
        let tag = r#"data-ix="1" aria-describedby="x" id="real""#;
        assert_eq!(extract_attr(tag, "id"), Some("real"));
    }
}
