# ghfetch

**English** · [Español](README.es.md)

A fast, Fastfetch-style summary of your GitHub profile and your system, in a Gruvbox dark theme. Written in Rust.

![ghfetch](docs/assets/preview.png)

## Features

- Avatar as a real inline image (kitty, sixel, iTerm2), with a colored text fallback.
- System info: OS, kernel, uptime, packages, shell, terminal, WM, CPU, GPU, memory and disk.
- GitHub stats (followers, repos, stars, languages, join date) and your top repositories.
- A separate `ghfetch contributions` command with the full contribution calendar, totals and streaks.
- Layout that adapts to the terminal width, from two columns beside the avatar down to a single column. Columns keep their natural width, and long values wrap instead of being cut.
- Nerd Font icons when a Nerd Font is installed; plain labels otherwise.
- Optional run in every new interactive terminal (zsh, bash, fish).
- Reads system info from `/proc` and `/sys` without spawning processes. GitHub data is cached, and the cache is used when offline.

## Installation

```bash
git clone https://github.com/hustavojhon/ghfetch.git
cd ghfetch
bash install.sh
```

The installer builds a release binary and installs it to `~/.local/bin`. It creates `~/.config/ghfetch/config.toml` only if that file is missing. It can optionally store a token (in `~/.config/ghfetch/token`, mode 600) and add the startup hook. It never uses `sudo`.

| Command | Effect |
|---------|--------|
| `bash install.sh --update` | Rebuild and replace the binary; keep config, token and cache |
| `bash install.sh --yes --no-startup` | Non-interactive install without the shell hook |
| `bash uninstall.sh` | Remove the hook and the binary; keep config and cache |
| `bash uninstall.sh --purge-config --purge-cache` | Also delete config, token and cache |

Manual install: `cargo build --release && install -Dm755 target/release/ghfetch ~/.local/bin/ghfetch`.

## Usage

```bash
ghfetch                         # your profile (user detected from git or gh)
ghfetch -u torvalds             # another user
ghfetch --image-protocol blocks # text avatar even where images work
ghfetch --icons none            # labels without icons
ghfetch --offline               # cached data only
ghfetch --refresh               # ignore the cache
ghfetch --doctor                # what was detected, and why
```

Other options: `--no-avatar`, `--no-system`, `--no-header`, `--no-profile`, `--no-repos`, `-w/--avatar-width`, `--no-visuals`, `--color auto|always|never`, `--clear-cache`. See `ghfetch --help` for the full list.

### Contribution calendar

```bash
ghfetch contributions              # last 12 months
ghfetch contributions --year 2024  # one calendar year
ghfetch contributions -u torvalds  # another user
```

![ghfetch contributions](docs/assets/contributions.png)

It shows month and weekday labels, five intensity levels, the total, and the current and longest streaks. On narrow terminals the year is split into stacked bands; below 26 columns it reports the minimum width. It uses the same cache as the dashboard and accepts `--offline`, `--refresh`, `--color` and `-m/--max-weeks`. `--no-contributions` is still accepted for old scripts and has no effect.

### Run on terminal startup

```bash
ghfetch --install-startup        # current shell; or zsh, bash, fish, all
ghfetch --disable-startup        # keep the hook, turn it off
ghfetch --uninstall-startup
```

This adds a marked block to `~/.zshrc` or `~/.bashrc`, or creates `~/.config/fish/conf.d/ghfetch.fish`. Running it again does not duplicate the block. It skips scripts, pipes, SSH sessions, IDE terminals, CI, nested shells and terminals smaller than 40×10. It never waits for the network: it shows cached data and refreshes in the background.

## Configuration

`~/.config/ghfetch/config.toml` (or `--config`, `GHFETCH_CONFIG`). Every key is optional; [`config.example.toml`](config.example.toml) lists all of them with comments, and `ghfetch --init-config` creates it.

```toml
username = "octocat"

[display]
image_protocol = "auto"   # auto, kitty, sixel, iterm2, blocks, ascii
icons = "auto"            # auto, nerd, none
max_repos = 5
max_contrib_weeks = 53     # weeks in `ghfetch contributions`

[startup]
enabled = true
skip_ssh = true
skip_multiplexer = false
```

A GitHub token is optional. It raises the API rate limit and enables the GraphQL contribution calendar. ghfetch looks for it in this order: `GITHUB_TOKEN`, `GH_TOKEN`, `~/.config/ghfetch/token`.

## Terminal support

| Terminal | Avatar with `auto` | Also supports |
|----------|--------------------|---------------|
| kitty, Ghostty | kitty graphics | — |
| foot | sixel | — |
| Konsole ≥ 22.04 | sixel | — |
| WezTerm | iTerm2 inline | sixel |
| iTerm2 | iTerm2 inline | sixel |
| Alacritty | truecolor text | no image protocol |
| tmux, zellij, screen | text | images need passthrough; force with `--image-protocol` |

- With `auto`, the fallback order is inline image → truecolor → 256 → 16 colors → ASCII.
- Detection only reads environment variables and the process tree; it never sends queries to the terminal.
- Images are never sent when the output is not a terminal.
- Sixel needs the terminal to report its cell size in pixels; when it does not, ghfetch uses text.
- Icons use Nerd Fonts v3 code points. In SSH sessions, the Linux console and dumb terminals they are off unless set with `--icons nerd`.

## Requirements

- Linux
- Rust stable (to build)
- Optional: a Nerd Font, for icons

## License

MIT © [Gustavo Jhon](https://github.com/hustavojhon)
