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
- Runs on Linux, Android (Termux), macOS, Windows and WSL, with ASCII and no-color fallbacks.
- Reads system info from the kernel (`/proc`, `/sys`, Android properties, OS APIs) without spawning processes. GitHub data is cached, and the cache is used when offline.

## Supported operating systems

| Platform | Architectures | Status |
|----------|---------------|--------|
| Linux (Arch, Debian, Ubuntu, Fedora, others) | x86_64, aarch64 | Tested on hardware; CI |
| Android (Termux) | aarch64, armv7, x86_64 | Builds in CI; needs testing on a device |
| macOS 11+ | Apple Silicon, Intel | Built and tested in CI |
| Windows 10/11 | x86_64 | Built and tested in CI |
| WSL 1/2 | as Linux | Detected; not tested on a real WSL install |
| FreeBSD | x86_64 | Compiles (type-checked in CI); not run |

"CI" means GitHub Actions builds the platform and runs the test suite there. It does not mean the dashboard was checked by eye on that platform.

## Installation

### Linux, macOS, WSL, BSD

```bash
git clone https://github.com/hustavojhon/ghfetch.git
cd ghfetch
bash install.sh
```

The installer builds a release binary and installs it to `~/.local/bin` (it creates the folder, and tells you if it is not in `PATH`). It creates the config file only if it is missing, can optionally store a token (mode 600) and add the startup hook, and never uses `sudo`. Building needs Rust stable and a C compiler; the installer says which package to install when one is missing.

| Command | Effect |
|---------|--------|
| `bash install.sh --update` | Rebuild and replace the binary; keep config, token and cache |
| `bash install.sh --yes --no-startup` | Non-interactive install without the shell hook |
| `bash uninstall.sh` | Remove the hook and the binary; keep config and cache |
| `bash uninstall.sh --purge-config --purge-cache` | Also delete config, token and cache |

Manual install: `cargo install --locked --path .` (into `~/.cargo/bin`).

### Android (Termux)

In Termux:

```bash
pkg update
pkg install git rust clang
git clone https://github.com/hustavojhon/ghfetch.git
cd ghfetch
bash install.sh
```

The binary goes to `$PREFIX/bin`, which is always in `PATH`, and the startup hook to `~/.bashrc` (or your shell's file). No extra Termux packages are needed: Android details come from system properties, not from `getprop`, `lshw` or other tools.

- Update: `cd ghfetch && git pull && bash install.sh --update`
- Remove: `bash uninstall.sh`
- Icons: copy a Nerd Font to `~/.termux/font.ttf` and run `termux-reload-settings`. ghfetch reads that font's name and shows icons only when it is a Nerd Font.
- `termux-setup-storage` is not needed. The disk row shows the `/data` partition that holds your Termux home and shared storage.

### Windows

Install Rust with [rustup](https://rustup.rs) (it also offers the Visual Studio C++ Build Tools it needs), then in PowerShell:

```powershell
cargo install --locked --git https://github.com/hustavojhon/ghfetch
```

To run it in every new PowerShell window, add `ghfetch --startup` to the file that `$PROFILE` points to. `--install-startup` only manages zsh, bash and fish. Remove with `cargo uninstall ghfetch`.

### Configuration and cache locations

| Platform | Config (`config.toml`, `token`) | Cache |
|----------|---------------------------------|-------|
| Linux, Termux, WSL, BSD | `~/.config/ghfetch/` (`$XDG_CONFIG_HOME`) | `~/.cache/ghfetch/` (`$XDG_CACHE_HOME`) |
| macOS | `~/Library/Application Support/ghfetch/` | `~/Library/Caches/ghfetch/` |
| Windows | `%APPDATA%\ghfetch\` | `%LOCALAPPDATA%\ghfetch\` |

`ghfetch --doctor` prints the paths in use.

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

Other options: `--no-avatar`, `--no-system`, `--no-header`, `--no-profile`, `--no-repos`, `-w/--avatar-width`, `--no-visuals`, `--ascii`, `--color auto|always|never`, `--clear-cache`. See `ghfetch --help` for the full list.

### Contribution calendar

```bash
ghfetch contributions              # last 12 months
ghfetch contributions --year 2024  # one calendar year
ghfetch contributions -u torvalds  # another user
```

![ghfetch contributions](docs/assets/contributions.png)

It shows month and weekday labels, five intensity levels, the total, and the current and longest streaks. On narrow terminals and phones the year is split into stacked bands, so the cells keep their size; below 26 columns it reports the minimum width. It uses the same cache as the dashboard and accepts `--offline`, `--refresh`, `--color` and `-m/--max-weeks`. `--no-contributions` is still accepted for old scripts and has no effect.

### Run on terminal startup

```bash
ghfetch --install-startup        # current shell; or zsh, bash, fish, all
ghfetch --disable-startup        # keep the hook, turn it off
ghfetch --uninstall-startup
```

This adds a marked block to `~/.zshrc` or `~/.bashrc`, or creates `~/.config/fish/conf.d/ghfetch.fish`. Running it again does not duplicate the block. It skips scripts, pipes, SSH sessions, IDE terminals, CI, nested shells and terminals smaller than 40×10. It never waits for the network: it shows cached data and refreshes in the background.

## Configuration

`config.toml` in the config folder above (or `--config`, `GHFETCH_CONFIG`). Every key is optional; [`config.example.toml`](config.example.toml) lists all of them with comments, and `ghfetch --init-config` creates it.

```toml
username = "octocat"

[display]
image_protocol = "auto"   # auto, kitty, sixel, iterm2, blocks, ascii
icons = "auto"            # auto, nerd, none
charset = "auto"          # auto, unicode, ascii
max_repos = 5
max_contrib_weeks = 53     # weeks in `ghfetch contributions`

[startup]
enabled = true
skip_ssh = true
skip_multiplexer = false
```

A GitHub token is optional. It raises the API rate limit and enables the GraphQL contribution calendar. ghfetch looks for it in this order: `GITHUB_TOKEN`, `GH_TOKEN`, the `token` file next to `config.toml`.

## Supported terminals

| Terminal | Avatar with `auto` | Colors |
|----------|--------------------|--------|
| kitty, Ghostty | kitty graphics image | truecolor |
| foot | sixel image | truecolor |
| Konsole ≥ 22.04 | sixel image (older: text) | truecolor |
| WezTerm, iTerm2 | iTerm2 inline image | truecolor |
| Alacritty, GNOME Terminal and other VTE terminals, VS Code | half-block text | truecolor |
| Windows Terminal, Windows console (Windows 10+), ConEmu | half-block text | truecolor |
| Termux | half-block text | truecolor |
| Apple Terminal | half-block text | 256 colors |
| tmux, screen, zellij | half-block text | from `TERM`/`COLORTERM` |
| Linux console (`TERM=linux`) | ASCII | 16 colors |
| unknown terminals | half-block or ASCII text | from `COLORTERM`/`TERM` |

### Terminal image compatibility

- With `auto`, an inline image is used only in the terminals marked above, which support it out of the box. Everywhere else, including Windows Terminal, Termux and VTE (whose newest versions can show sixel), ghfetch uses text. You can force a protocol with `--image-protocol kitty|sixel|iterm2`.
- ghfetch never queries the terminal. It decides from environment variables, the process tree and the window size, so it cannot hang and never leaves stray input behind.
- Images are never sent when the output is not a terminal, with `TERM=dumb`, or in a Windows console without VT support. `auto` also uses text inside multiplexers (they need passthrough) and when colors are off. Sixel also needs the terminal to report its cell size in pixels.
- When an image cannot be encoded, the avatar falls back to text.

### Color and icon fallbacks

- Avatar: inline image → truecolor half blocks → 256 → 16 colors → ASCII characters.
- Colors follow `COLORTERM` and `TERM`. `NO_COLOR` turns them off, and so do `TERM=dumb` and output that is not a terminal. `--color always` forces them on.
- Characters: Unicode when the terminal is known to handle it or the locale (`LC_ALL`, `LC_CTYPE`, `LANG`) is UTF-8. Otherwise ghfetch uses ASCII rules, bars and a character avatar, as with `TERM=dumb`, the Linux console and `LANG=C`. Force it with `--ascii` or `charset`.
- Icons (`auto`) need a Nerd Font, a local session and a terminal on stdout. They are off with ASCII, in SSH sessions, the Linux console, pipes, and on Windows, where an installed font proves nothing. `--icons nerd` forces them. Termux checks `~/.termux/font.ttf`.
- Narrow terminals: the avatar is dropped first, then the columns stack. Values that do not fit beside their label move under it instead of being cut mid-word, and usage bars become a percentage. Lines stay within the width from 20 columns up.

## Known platform limitations

- **Android/Termux:** GPU, display resolution and window manager are not available to apps and are not shown. Device, Android version and SoC come from system properties.
- **Windows:** GPU and display are not shown, and winget packages are not counted (scoop and choco are). Icons need `icons = "nerd"`. Startup integration is manual (see Installation). Consoles older than Windows 10 get plain text.
- **macOS:** on Intel Macs the GPU comes from `system_profiler`, which is slow (it runs in parallel with the network). Resolution is not shown.
- **WSL:** the OS row adds `(WSL1)`/`(WSL2)`. The GPU row shows the virtual adapter WSL exposes.
- **BSD:** OpenBSD and NetBSD packages are counted; FreeBSD's are not (its database is SQLite). GPU and resolution are not shown.
- **Fedora, Void:** the package count runs `rpm -qa` / `xbps-query -l`, the only subprocesses on Linux.
- **Below 20 columns** lines may wrap.

## Testing

`cargo test` runs unit tests and end-to-end tests of the real binary: piped output, `NO_COLOR`, `TERM=dumb`, the ASCII locale, widths from 20 columns up, an empty `PATH`, no `HOME`, and a simulated Termux prefix. `bash tests/install_test.sh` checks the installer in throwaway home directories, including Termux and a machine without Rust. CI runs both on Linux, macOS and Windows, and cross-builds Android, musl, ARM64 Linux and FreeBSD. The Android binaries are published as workflow artifacts.

These still need manual testing:

- Termux on a real phone: install, Android version, device and SoC, the package count, the disk row, a Nerd Font in `~/.termux/font.ttf`, the startup hook, and portrait and landscape widths.
- Windows Terminal, PowerShell and the classic console on Windows 10 and 11, including colors and `--startup` from `$PROFILE`.
- macOS Terminal.app and iTerm2 (inline image) on Apple Silicon and Intel.
- Images in foot, Konsole, WezTerm and Ghostty, and in tmux with `--image-protocol`.
- WSL 1 and 2, and FreeBSD.

## Requirements

- Linux, Android (Termux), macOS, Windows 10+, or WSL
- Rust stable and a C compiler (to build)
- Optional: a Nerd Font, for icons

## License

MIT © [Gustavo Jhon](https://github.com/hustavojhon)
