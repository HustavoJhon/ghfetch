#!/usr/bin/env bash
# Installer / uninstaller tests. Everything runs inside a throwaway HOME with
# no network access, so the real user's files are never touched.
#
#   bash tests/install_test.sh            (builds target/release/ghfetch if needed)
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="$ROOT/target/release/ghfetch"
if [ ! -x "$BIN" ] || [ -n "$(find "$ROOT/src" "$ROOT/config.example.toml" -newer "$BIN" | head -n1)" ]; then
    (cd "$ROOT" && cargo build --release --quiet)
fi

WORK="$(mktemp -d "${TMPDIR:-/tmp}/ghfetch-install-test.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
PASS=0
FAIL=0

ok()   { PASS=$((PASS + 1)); }
fail() { FAIL=$((FAIL + 1)); printf 'FAIL: %s\n' "$*" >&2; }
check() { local msg="$1"; shift; if "$@"; then ok; else fail "$msg"; fi; }

# Runs a command in a sandboxed environment for HOME=$1.
sandbox() {
    local home="$1"; shift
    env -i \
        HOME="$home" \
        PATH="/usr/bin:/bin" \
        TERM=dumb \
        XDG_CONFIG_HOME="$home/.config" \
        XDG_CACHE_HOME="$home/.cache" \
        SHELL="${TEST_SHELL:-/bin/zsh}" \
        "$@"
}

# The platform's config directory for a sandboxed HOME, as ghfetch sees it
# (~/.config/ghfetch on Linux, ~/Library/Application Support/ghfetch on macOS).
cfgdir() { dirname "$(sandbox "$1" "$BIN" --print-config-path)"; }

install_in() { local home="$1"; shift; sandbox "$home" bash "$ROOT/install.sh" --yes --no-prefetch --binary "$BIN" "$@" >/dev/null 2>&1; }
uninstall_in() { local home="$1"; shift; sandbox "$home" bash "$ROOT/uninstall.sh" --yes "$@" >/dev/null; }
count() { grep -cxF "$1" "$2" 2>/dev/null || true; }
BEGIN='# >>> ghfetch startup >>>'

new_home() {
    local h="$WORK/$1"
    mkdir -p "$h"
    printf '# my zshrc\nsetopt autocd\n' > "$h/.zshrc"
    printf '# my bashrc\nalias ll="ls -l"\n' > "$h/.bashrc"
    printf '%s' "$h"
}

# --- fresh install ---------------------------------------------------------
H="$(new_home fresh)"
install_in "$H" --user octocat
check "binary installed" test -x "$H/.local/bin/ghfetch"
check "config created" test -f "$(cfgdir "$H")/config.toml"
check "username written" grep -qx 'username = "octocat"' "$(cfgdir "$H")/config.toml"
check "zsh hook added once" test "$(count "$BEGIN" "$H/.zshrc")" = 1
check "bashrc untouched for zsh users" test "$(count "$BEGIN" "$H/.bashrc")" = 0
check "hook points at installed binary" grep -qF "'$H/.local/bin/ghfetch' --startup" "$H/.zshrc"
check "no token file without asking" test ! -e "$(cfgdir "$H")/token"

# --- idempotent re-install ------------------------------------------------
cfg_before="$(cksum < "$(cfgdir "$H")/config.toml")"
zsh_before="$(cksum < "$H/.zshrc")"
install_in "$H" --user someone-else
check "re-install keeps config" test "$(cksum < "$(cfgdir "$H")/config.toml")" = "$cfg_before"
check "re-install does not duplicate hook" test "$(cksum < "$H/.zshrc")" = "$zsh_before"

# --- existing config is never overwritten ----------------------------------
H2="$(new_home existing)"
mkdir -p "$(cfgdir "$H2")"
printf 'username = "mine"\n# custom\n' > "$(cfgdir "$H2")/config.toml"
install_in "$H2" --user other
check "existing config preserved" test "$(cat "$(cfgdir "$H2")/config.toml")" = "$(printf 'username = "mine"\n# custom')"

# --- --no-startup / --update ------------------------------------------------
H3="$(new_home nostartup)"
install_in "$H3" --user octocat --no-startup
check "--no-startup adds no hook" test "$(count "$BEGIN" "$H3/.zshrc")" = 0
printf 'old binary' > "$H3/.local/bin/ghfetch"
cfg3="$(cksum < "$(cfgdir "$H3")/config.toml")"
install_in "$H3" --update
check "--update replaces binary" cmp -s "$BIN" "$H3/.local/bin/ghfetch"
check "--update keeps config" test "$(cksum < "$(cfgdir "$H3")/config.toml")" = "$cfg3"
check "--update adds no hook" test "$(count "$BEGIN" "$H3/.zshrc")" = 0

# --- shells -------------------------------------------------------------
H4="$(new_home bash)"
TEST_SHELL=/bin/bash install_in "$H4" --user octocat
check "bash hook added" test "$(count "$BEGIN" "$H4/.bashrc")" = 1
check "zshrc untouched for bash users" test "$(count "$BEGIN" "$H4/.zshrc")" = 0

H5="$(new_home fish)"
TEST_SHELL=/usr/bin/fish install_in "$H5" --user octocat
check "fish hook file created" test -f "$H5/.config/fish/conf.d/ghfetch.fish"
check "config.fish not created" test ! -e "$H5/.config/fish/config.fish"

# --- symlinked rc file (dotfile managers) -----------------------------------
H6="$(new_home symlink)"
mv "$H6/.zshrc" "$H6/dotfiles-zshrc"
ln -s "$H6/dotfiles-zshrc" "$H6/.zshrc"
install_in "$H6" --user octocat
check "symlink preserved on install" test -L "$H6/.zshrc"
check "hook written to link target" test "$(count "$BEGIN" "$H6/dotfiles-zshrc")" = 1
uninstall_in "$H6"
check "symlink preserved on uninstall" test -L "$H6/.zshrc"
check "link target restored" test "$(cat "$H6/dotfiles-zshrc")" = "$(printf '# my zshrc\nsetopt autocd')"

# --- uninstall keeps personal data by default -------------------------------
mkdir -p "$H/.cache/ghfetch" && printf '{}' > "$H/.cache/ghfetch/profile_x.json"
uninstall_in "$H"
check "binary removed" test ! -e "$H/.local/bin/ghfetch"
check "zshrc restored exactly" test "$(cat "$H/.zshrc")" = "$(printf '# my zshrc\nsetopt autocd')"
check "config kept" test -f "$(cfgdir "$H")/config.toml"
check "cache kept" test -f "$H/.cache/ghfetch/profile_x.json"
uninstall_in "$H" --purge-config --purge-cache
check "config purged on request" test ! -e "$(cfgdir "$H")"
check "cache purged on request" test ! -e "$H/.cache/ghfetch"

uninstall_in "$H5"
check "fish hook removed" test ! -e "$H5/.config/fish/conf.d/ghfetch.fish"

# --- fallback when the binary is already gone -------------------------------
H7="$(new_home fallback)"
install_in "$H7" --user octocat
TEST_SHELL=/bin/bash install_in "$H7" --user octocat
rm -f "$H7/.local/bin/ghfetch"
uninstall_in "$H7"
check "fallback cleans zshrc" test "$(cat "$H7/.zshrc")" = "$(printf '# my zshrc\nsetopt autocd')"
check "fallback cleans bashrc" test "$(cat "$H7/.bashrc")" = "$(printf '# my bashrc\nalias ll="ls -l"')"

# --- installed binary honours startup exclusions ----------------------------
out="$(sandbox "$H4" "$H4/.local/bin/ghfetch" --startup </dev/null 2>&1 || true)"
check "startup prints nothing without a terminal" test -z "$out"

# --- Termux: binary in $PREFIX/bin, bash hook in ~/.bashrc ---------------------
HT="$(new_home termux)"
PFX="$WORK/termux-usr"
mkdir -p "$PFX/bin"
sandbox "$HT" env TERMUX_VERSION=0.118.1 PREFIX="$PFX" SHELL="$PFX/bin/bash" \
    bash "$ROOT/install.sh" --yes --no-prefetch --binary "$BIN" --user octocat >/dev/null 2>&1
check "termux: binary in \$PREFIX/bin" test -x "$PFX/bin/ghfetch"
check "termux: nothing in ~/.local/bin" test ! -e "$HT/.local/bin/ghfetch"
check "termux: bash hook added" test "$(count "$BEGIN" "$HT/.bashrc")" = 1
check "termux: config created" test -f "$(cfgdir "$HT")/config.toml"
sandbox "$HT" env TERMUX_VERSION=0.118.1 PREFIX="$PFX" bash "$ROOT/uninstall.sh" --yes >/dev/null
check "termux: binary removed" test ! -e "$PFX/bin/ghfetch"
check "termux: bashrc restored" test "$(cat "$HT/.bashrc")" = "$(printf '# my bashrc\nalias ll="ls -l"')"

# --- missing toolchain: clear message, nothing installed --------------------
HN="$(new_home notools)"
# Core utilities only: no cargo, no C compiler.
mkdir -p "$WORK/corebin"
for tool in dirname basename uname cat head sed find mkdir; do
    ln -sf "$(command -v "$tool")" "$WORK/corebin/$tool"
done
out="$(env -i HOME="$HN" PATH="$WORK/corebin" TERM=dumb "$(command -v bash)" "$ROOT/install.sh" --yes 2>&1 || true)"
check "no compiler: says a C compiler is needed" grep -q "C compiler is needed" <<<"$out"
check "no cargo: explains how to get Rust" grep -q "Rust (cargo) is needed" <<<"$out"
check "no cargo: nothing installed" test ! -e "$HN/.local/bin/ghfetch"

printf 'install tests: %d passed, %d failed\n' "$PASS" "$FAIL"
[ "$FAIL" -eq 0 ]
