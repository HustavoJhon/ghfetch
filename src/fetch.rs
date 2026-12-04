//! Gathers the dashboard's remote (GitHub) data, in parallel when the
//! network is involved. The contribution calendar is fetched separately by
//! `ghfetch contributions`.

use crate::config::Config;
use crate::github::{FetchPolicy, GitHubClient, GitHubProfile, RepoInfo};

/// Avatar edge length requested from GitHub; large enough for inline images,
/// small enough to keep the download around tens of KiB.
pub const AVATAR_PX: u32 = 400;

#[derive(Default)]
pub struct RemoteData {
    pub profile: Option<GitHubProfile>,
    pub repos: Option<Vec<RepoInfo>>,
    pub avatar: Option<Vec<u8>>,
    /// Something was missing or stale and a refresh would help.
    pub needs_refresh: bool,
}

pub struct Wanted {
    pub avatar: bool,
    pub repos: bool,
}

pub fn fetch_all(client: &GitHubClient, config: &Config, wanted: &Wanted) -> RemoteData {
    let user = config.username.as_str();
    let ttl = &config.cache;

    let profile_and_avatar = || {
        let profile = client.fetch_profile(user, ttl.profile_ttl_hours);
        let mut needs = profile.needs_refresh;
        let avatar = match (&profile.value, wanted.avatar) {
            (Some(p), true) => {
                let a = client.fetch_avatar(&p.avatar_url, AVATAR_PX, ttl.avatar_ttl_hours);
                needs |= a.needs_refresh;
                a.value
            }
            _ => None,
        };
        (profile.value, avatar, needs)
    };
    let repos = || {
        if wanted.repos {
            let r = client.fetch_repos(user, ttl.profile_ttl_hours);
            (r.value, r.needs_refresh)
        } else {
            (None, false)
        }
    };
    let ((profile, avatar, n1), (repos, n2)) = if client.policy() == FetchPolicy::CacheOnly {
        // Pure disk reads: threads would cost more than they save.
        (profile_and_avatar(), repos())
    } else {
        std::thread::scope(|s| {
            let r = s.spawn(repos);
            let p = profile_and_avatar();
            (p, r.join().unwrap_or((None, true)))
        })
    };

    RemoteData {
        profile,
        repos,
        avatar,
        needs_refresh: n1 || n2,
    }
}
