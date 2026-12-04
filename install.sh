#!/usr/bin/env bash
# ghfetch installer.
#
#   bash install.sh             interactive install (build, config, startup hook)
#   bash install.sh --update    rebuild and replace the binary; keep everything else
#   bash install.sh --help      all options
#
# Never uses sudo, never overwrites an existing config, and only edits shell
# startup files through `ghfetch --install-startup` (a marked, removable block).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="${HOME}/.local/bin"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/ghfetch"
ASSUME_YES=0
UPDATE=0
STARTUP=ask
PREBUILT=""
GH_USER=""
SHELL_NAME=""
PREFETCH=1

if [ -t 1 ] && [ -z "${NO_COLOR:-}" ]; then
    B=$'\033[1m'; Y=$'\033[38;2;215;153;33m'; G=$'\033[38;2;152;151;26m'
    A=$'\033[38;2;104;157;106m'; R=$'\033[38;2;204;36;29m'; D=$'\033[38;2;146;131;116m'; N=$'\033[0m'
else
    B=""; Y=""; G=""; A=""; R=""; D=""; N=""
fi

say()  { printf '%s\n' "$*"; }
step() { printf '%s==>%s %s\n' "$A" "$N" "$*"; }
warn() { printf '%swarning:%s %s\n' "$Y" "$N" "$*" >&2; }
die()  { printf '%serror:%s %s\n' "$R" "$N" "$*" >&2; exit 1; }

usage() {
    cat <<EOF
Usage: bash install.sh [options]

  -y, --yes            accept defaults, ask nothing (no token prompt)
      --update         rebuild/replace the binary only; keep config and hooks
      --startup        install the shell startup hook without asking
      --no-startup     do not install the shell startup hook
      --shell SHELL    shell for the hook: zsh, bash, fish or all (default: \$SHELL)
      --user NAME      GitHub username for a new config
      --bin-dir DIR    install directory (default: ~/.local/bin)
      --binary PATH    install this prebuilt binary instead of building
      --no-prefetch    do not download GitHub data after installing
  -h, --help           show this help
EOF
}

while [ $# -gt 0 ]; do
    case "$1" in
        -y|--yes) ASSUME_YES=1 ;;
        --update) UPDATE=1 ;;
        --startup) STARTUP=yes ;;
        --no-startup) STARTUP=no ;;
        --shell) SHELL_NAME="${2:?--shell needs a value}"; shift ;;
        --user) GH_USER="${2:?--user needs a value}"; shift ;;
        --bin-dir) BIN_DIR="${2:?--bin-dir needs a value}"; shift ;;
        --binary) PREBUILT="${2:?--binary needs a value}"; shift ;;
        --no-prefetch) PREFETCH=0 ;;
        -h|--help) usage; exit 0 ;;
        *) usage >&2; die "unknown option: $1" ;;
    esac
    shift
done

interactive() { [ "$ASSUME_YES" -eq 0 ] && [ -t 0 ]; }

# ask "question" default(y|n) -> returns 0 for yes
ask() {
    local answer hint
    if [ "$2" = y ]; then hint="[Y/n]"; else hint="[y/N]"; fi
    if ! interactive; then [ "$2" = y ]; return; fi
    printf '%s %s ' "$1" "$hint"
    read -r answer || answer=""
    answer="${answer:-$2}"
    case "$answer" in [yY]*) return 0 ;; *) return 1 ;; esac
}

printf '\n%s%sghfetch installer%s\n\n' "$B" "$Y" "$N"

# ------------------------------------------------------------------ system
DISTRO="unknown"; DISTRO_ID=""; DISTRO_LIKE=""
if [ -r /etc/os-release ]; then
    # shellcheck disable=SC1091
    DISTRO="$(. /etc/os-release && printf '%s' "${PRETTY_NAME:-${NAME:-unknown}}")"
    DISTRO_ID="$(. /etc/os-release && printf '%s' "${ID:-}")"
    DISTRO_LIKE="$(. /etc/os-release && printf '%s' "${ID_LIKE:-}")"
elif [ "$(uname -s)" = Darwin ]; then
    DISTRO="macOS"
fi
IS_ARCH=0
case " $DISTRO_ID $DISTRO_LIKE " in *" arch "*) IS_ARCH=1 ;; esac
step "System: ${DISTRO}"

if [ -z "$SHELL_NAME" ]; then
    SHELL_NAME="$(basename "${SHELL:-}")"
fi

# ------------------------------------------------------------------ binary
BINARY=""
if [ -n "$PREBUILT" ]; then
    [ -x "$PREBUILT" ] || die "--binary $PREBUILT is not an executable file"
    BINARY="$PREBUILT"
else
    [ -f "$SCRIPT_DIR/Cargo.toml" ] || die "run install.sh from the ghfetch source directory (or pass --binary)"
    if ! command -v cargo >/dev/null 2>&1; then
        say ""
        warn "Rust (cargo) is needed to build ghfetch."
        if [ "$IS_ARCH" -eq 1 ]; then
            say "  Install it with:  sudo pacman -S --needed rust"
            say "  or rustup:        sudo pacman -S --needed rustup && rustup default stable"
        else
            say "  Install it with rustup: https://rustup.rs"
        fi
        exit 1
    fi
    BUILT="$SCRIPT_DIR/target/release/ghfetch"
    needs_build=0
    if [ "$UPDATE" -eq 1 ] || [ ! -x "$BUILT" ]; then
        needs_build=1
    elif [ -n "$(find "$SCRIPT_DIR/src" "$SCRIPT_DIR/Cargo.toml" "$SCRIPT_DIR/Cargo.lock" \
                 "$SCRIPT_DIR/config.example.toml" -newer "$BUILT" 2>/dev/null | head -n1)" ]; then
        needs_build=1
    fi
    if [ "$needs_build" -eq 1 ]; then
        step "Building release binary ($(cargo --version 2>/dev/null))"
        (cd "$SCRIPT_DIR" && cargo build --release --locked --quiet)
    else
        step "Release binary is up to date"
    fi
    BINARY="$BUILT"
fi

mkdir -p "$BIN_DIR"
TARGET="$BIN_DIR/ghfetch"
WAS_INSTALLED=0
[ -x "$TARGET" ] && WAS_INSTALLED=1
# Copy then rename: atomic, and safe while another terminal runs ghfetch.
tmp="$BIN_DIR/.ghfetch.tmp.$$"
cp "$BINARY" "$tmp"
chmod 755 "$tmp"
mv -f "$tmp" "$TARGET"
step "Installed $TARGET ($("$TARGET" --version))"

PATH_OK=1
case ":$PATH:" in *":$BIN_DIR:"*) ;; *) PATH_OK=0 ;; esac

# ------------------------------------------------------------------ update
if [ "$UPDATE" -eq 1 ]; then
    # Re-point existing hooks at the installed binary (no-op if they already are).
    hooks="$("$TARGET" --doctor 2>/dev/null | sed -n 's/^  startup hooks *//p')"
    for sh in zsh bash fish; do
        case "$hooks" in
            *"$sh ("*) "$TARGET" --install-startup "$sh" | sed 's/^ghfetch: /    /' ;;
        esac
    done
    say ""
    say "${G}${B}Updated.${N} Config, token and cache were left as they were."
    exit 0
fi

# ------------------------------------------------------------------ config
CONFIG_FILE="${GHFETCH_CONFIG:-$CONFIG_DIR/config.toml}"
if [ -f "$CONFIG_FILE" ]; then
    step "Keeping existing config $CONFIG_FILE"
else
    detected="$("$TARGET" --print-user 2>/dev/null || true)"
    user="${GH_USER:-$detected}"
    if interactive && [ -z "$GH_USER" ]; then
        if [ -n "$detected" ]; then
            printf 'GitHub username [%s]: ' "$detected"
        else
            printf 'GitHub username: '
        fi
        read -r input || input=""
        user="${input:-$detected}"
    fi
    [ -n "$user" ] || warn "no GitHub username set; edit $CONFIG_FILE later"
    "$TARGET" --init-config ${user:+-u "$user"} >/dev/null
    step "Created $CONFIG_FILE${user:+ (user: $user)}"
fi

# ------------------------------------------------------------------ token
TOKEN_FILE="$(dirname "$CONFIG_FILE")/token"
TOKEN_STATE="not configured (optional)"
if [ -f "$TOKEN_FILE" ]; then
    TOKEN_STATE="token file present"
elif interactive; then
    say ""
    say "${D}A token is optional: public data works without it. It raises the"
    say "API rate limit and enables the exact GraphQL contribution calendar.${N}"
    if ask "Store a GitHub token in $TOKEN_FILE (mode 600)?" n; then
        printf 'Token (input hidden): '
        read -rs token || token=""
        printf '\n'
        if [ -n "$token" ]; then
            ( umask 077; printf '%s\n' "$token" > "$TOKEN_FILE" )
            chmod 600 "$TOKEN_FILE"
            TOKEN_STATE="saved to $TOKEN_FILE (mode 600)"
        fi
        unset token
    fi
fi

# ------------------------------------------------------------------ startup
HOOK_STATE="not installed"
if [ "$STARTUP" = ask ]; then
    if ask "Run ghfetch automatically when you open a terminal?" y; then STARTUP=yes; else STARTUP=no; fi
fi
if [ "$STARTUP" = yes ]; then
    case "$SHELL_NAME" in
        zsh|bash|fish|all)
            "$TARGET" --install-startup "$SHELL_NAME" | sed 's/^ghfetch: /    /'
            # Only touch the config if startup was explicitly disabled there.
            if "$TARGET" --doctor 2>/dev/null | grep -q '^  startup enabled  *no$'; then
                "$TARGET" --enable-startup >/dev/null
            fi
            HOOK_STATE="installed for $SHELL_NAME"
            ;;
        *)
            warn "unsupported shell '${SHELL_NAME:-?}': pass --shell zsh|bash|fish"
            ;;
    esac
fi

# ------------------------------------------------------------------ prefetch
if [ "$PREFETCH" -eq 1 ] && [ -n "$("$TARGET" --print-user 2>/dev/null || true)" ]; then
    step "Downloading GitHub data so the first terminal is complete"
    "$TARGET" --update-cache || true
fi

# ------------------------------------------------------------------ summary
doctor="$("$TARGET" --doctor 2>/dev/null || true)"
field() { printf '%s\n' "$doctor" | sed -n "s/^  $1  *//p" | head -n1; }

say ""
say "${G}${B}Done.${N}"
say "  binary     $TARGET$([ "$WAS_INSTALLED" -eq 1 ] && printf ' (replaced)')"
say "  config     $CONFIG_FILE"
say "  token      $TOKEN_STATE"
say "  shell      ${SHELL_NAME:-unknown}"
say "  startup    $HOOK_STATE"
say "  terminal   $(field terminal) (image protocol: $(field 'native protocol'))"
if [ "$PATH_OK" -eq 0 ]; then
    say ""
    warn "$BIN_DIR is not in your PATH. Add this to your shell config:"
    if [ "$SHELL_NAME" = fish ]; then
        say "    fish_add_path $BIN_DIR"
    else
        say "    export PATH=\"$BIN_DIR:\$PATH\""
    fi
fi
say ""
say "  Try it now: ${B}ghfetch${N}   diagnostics: ${B}ghfetch --doctor${N}   remove: ${B}bash uninstall.sh${N}"
say ""
