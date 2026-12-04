use crate::cache::Cache;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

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

pub struct GitHubClient {
    token: Option<String>,
    cache: Cache,
    agent: ureq::Agent,
}

const USER_AGENT: &str = concat!("ghfetch/", env!("CARGO_PKG_VERSION"));

impl GitHubClient {
    pub fn new(token: Option<String>, cache: Cache) -> Self {
        Self {
            token,
            cache,
            agent: ureq::AgentBuilder::new()
                .timeout_read(std::time::Duration::from_secs(10))
                .timeout_write(std::time::Duration::from_secs(10))
                .build(),
        }
    }

    fn auth_header(&self) -> Option<String> {
        self.token.as_ref().map(|t| format!("Bearer {}", t))
    }

    fn get_json<T: serde::de::DeserializeOwned + serde::Serialize>(
        &self,
        url: &str,
        cache_key: &str,
        ttl_hours: u64,
    ) -> Option<T> {
        if let Some(cached) = self.cache.get::<T>(cache_key, ttl_hours) {
            return Some(cached);
        }

        let mut req = self.agent.get(url).set("User-Agent", USER_AGENT);
        if let Some(ref auth) = self.auth_header() {
            req = req.set("Authorization", auth);
        }

        match req.call() {
            Ok(resp) => {
                let body: T = resp.into_json().ok()?;
                self.cache.set(cache_key, &body);
                Some(body)
            }
            Err(e) => {
                eprintln!("Warning: GitHub API error ({}): {}", url, e);
                None
            }
        }
    }

    pub fn fetch_profile(&self, username: &str, ttl_hours: u64) -> Option<GitHubProfile> {
        let url = format!("https://api.github.com/users/{}", username);
        let key = format!("profile_{}", username);
        self.get_json(&url, &key, ttl_hours)
    }

    /// Owned, non-fork repositories sorted by stars (descending).
    ///
    /// The `/users/:user/repos` endpoint does not accept `sort=stars`, so the
    /// list is fetched once (up to 100 repos) and ranked locally.
    pub fn fetch_repos(&self, username: &str, ttl_hours: u64) -> Option<Vec<RepoInfo>> {
        let key = format!("repos_v2_{}", username);
        if let Some(cached) = self.cache.get::<Vec<RepoInfo>>(&key, ttl_hours) {
            return Some(cached);
        }
        let url = format!(
            "https://api.github.com/users/{}/repos?type=owner&per_page=100&sort=pushed",
            username
        );
        let mut req = self.agent.get(&url).set("User-Agent", USER_AGENT);
        if let Some(ref auth) = self.auth_header() {
            req = req.set("Authorization", auth);
        }
        match req.call() {
            Ok(resp) => {
                let repos: Vec<RepoInfo> = resp.into_json().ok()?;
                let ranked = rank_repos(repos);
                self.cache.set(&key, &ranked);
                Some(ranked)
            }
            Err(e) => {
                eprintln!("Warning: GitHub API error ({}): {}", url, e);
                None
            }
        }
    }

    pub fn fetch_contributions(&self, username: &str, ttl_hours: u64) -> Option<ContributionData> {
        let cache_key = format!("contrib_v2_{}", username);

        if let Some(cached) = self.cache.get::<ContributionData>(&cache_key, ttl_hours) {
            return Some(cached);
        }

        if let Some(ref token) = self.token {
            if let Some(data) = self.fetch_contributions_graphql(username, token) {
                self.cache.set(&cache_key, &data);
                return Some(data);
            }
        }

        if let Some(data) = self.fetch_contributions_html(username) {
            self.cache.set(&cache_key, &data);
            return Some(data);
        }

        None
    }

    fn fetch_contributions_graphql(&self, username: &str, token: &str) -> Option<ContributionData> {
        // Variables are passed separately so the login is never spliced into
        // the query text.
        let body = serde_json::json!({
            "query": "query($login: String!) { user(login: $login) { contributionsCollection { contributionCalendar { totalContributions weeks { contributionDays { contributionCount contributionLevel date } } } } } }",
            "variables": { "login": username },
        });

        match self
            .agent
            .post("https://api.github.com/graphql")
            .set("Authorization", &format!("Bearer {}", token))
            .set("User-Agent", USER_AGENT)
            .send_json(body)
        {
            Ok(resp) => {
                let json: serde_json::Value = resp.into_json().ok()?;
                parse_graphql_calendar(&json)
            }
            Err(e) => {
                eprintln!("Warning: GraphQL API error: {}", e);
                None
            }
        }
    }

    fn fetch_contributions_html(&self, username: &str) -> Option<ContributionData> {
        let url = format!("https://github.com/users/{}/contributions", username);
        match self.agent.get(&url).set("User-Agent", USER_AGENT).call() {
            Ok(resp) => {
                let html = resp.into_string().ok()?;
                parse_contributions_html(&html)
            }
            Err(e) => {
                eprintln!("Warning: contributions request failed: {}", e);
                None
            }
        }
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

fn extract_total_from_html(html: &str) -> Option<u32> {
    let pos = html.find("in the last year")?;
    let before = &html[..pos];
    // The heading reads "<number>\n contributions\n in the last year".
    let mut words = before.split_whitespace().rev();
    words.next()?; // "contributions" / "contribution"
    let n = words.next()?;
    n.replace(',', "").parse::<u32>().ok()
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
    fn extract_attr_does_not_match_suffixes() {
        let tag = r#"data-ix="1" aria-describedby="x" id="real""#;
        assert_eq!(extract_attr(tag, "id"), Some("real"));
    }
}
