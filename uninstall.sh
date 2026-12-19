#!/usr/bin/env bash
# ghfetch uninstaller.
#
#   bash uninstall.sh                  remove the startup hook and the binary
#   bash uninstall.sh --purge-config   also delete ~/.config/ghfetch (config + token)
#   bash uninstall.sh --purge-cache    also delete the cache directory
#
# Personal configuration, the token file and cached data are kept unless
# explicitly asked for.
set -euo pipefail

if [ -n "${TERMUX_VERSION:-}" ] && [ -n "${PREFIX:-}" ]; then
    BIN_DIR="$PREFIX/bin"
else
    BIN_DIR="${HOME}/.local/bin"
fi
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/ghfetch"
CACHE_DIR="${XDG_CACHE_HOME:-$HOME/.cache}/ghfetch"
PURGE_CONFIG=0
PURGE_CACHE=0
ASSUME_YES=0

usage() {
    cat <<EOF
Usage: bash uninstall.sh [options]

      --purge-config   delete $CONFIG_DIR (config and token)
      --purge-cache    delete the cache ($CACHE_DIR by default)
      --bin-dir DIR    where ghfetch was installed (default: ~/.local/bin; \$PREFIX/bin in Termux)
  -y, --yes            do not ask for confirmation
  -h, --help           show this help
EOF
}

while [ $# -gt 0 ]; do
    case "$1" in
        --purge-config) PURGE_CONFIG=1 ;;
        --purge-cache) PURGE_CACHE=1 ;;
        --bin-dir) BIN_DIR="${2:?--bin-dir needs a value}"; shift ;;
        -y|--yes) ASSUME_YES=1 ;;
        -h|--help) usage; exit 0 ;;
        *) usage >&2; printf 'error: unknown option: %s\n' "$1" >&2; exit 1 ;;
    esac
    shift
done

TARGET="$BIN_DIR/ghfetch"
BEGIN='# >>> ghfetch startup >>>'
END='# <<< ghfetch startup <<<'

if [ "$ASSUME_YES" -eq 0 ] && [ -t 0 ]; then
    printf 'Remove the ghfetch startup hook and %s? [y/N] ' "$TARGET"
    read -r answer || answer=""
    case "$answer" in [yY]*) ;; *) echo "Nothing changed."; exit 0 ;; esac
fi

# Use the real cache directory if the config overrides it (before the
# binary is removed).
if [ -x "$TARGET" ]; then
    custom_cache="$("$TARGET" --doctor 2>/dev/null | sed -n 's/^  cache  *//p' | head -n1)"
    [ -n "$custom_cache" ] && CACHE_DIR="$custom_cache"
    # The platform's config directory (differs on macOS).
    config_file="$("$TARGET" --print-config-path 2>/dev/null || true)"
    [ -n "$config_file" ] && [ -z "${GHFETCH_CONFIG:-}" ] && CONFIG_DIR="$(dirname "$config_file")"
fi

# ---- startup hooks
if [ -x "$TARGET" ]; then
    "$TARGET" --uninstall-startup
else
    # Fallback when the binary is already gone: drop the marked block,
    # writing through symlinks and keeping permissions (no `sed -i`).
    strip_block() {
        local file="$1" tmp
        [ -f "$file" ] && grep -qxF "$BEGIN" "$file" || return 0
        tmp="$(mktemp)"
        # A blank line is held back one line: dropped if the block follows
        # it (the installer added it), printed otherwise.
        awk -v b="$BEGIN" -v e="$END" '
            pending { pending = 0; if ($0 == b) { skip = 1; next } print "" }
            skip { if ($0 == e) skip = 0; next }
            $0 == b { skip = 1; next }
            $0 == "" { pending = 1; next }
            { print }
            END { if (pending) print "" }
        ' "$file" > "$tmp"
        cat "$tmp" > "$file"
        rm -f "$tmp"
        echo "ghfetch: startup hook removed from $file"
    }
    strip_block "${ZDOTDIR:-$HOME}/.zshrc"
    strip_block "$HOME/.bashrc"
    fish_hook="${XDG_CONFIG_HOME:-$HOME/.config}/fish/conf.d/ghfetch.fish"
    if [ -f "$fish_hook" ] && grep -qxF "$BEGIN" "$fish_hook"; then
        rm -f "$fish_hook"
        echo "ghfetch: startup hook removed from $fish_hook"
    fi
fi

# ---- binary
if [ -e "$TARGET" ]; then
    rm -f "$TARGET"
    echo "ghfetch: removed $TARGET"
fi

# ---- optional data
if [ "$PURGE_CONFIG" -eq 1 ] && [ -d "$CONFIG_DIR" ]; then
    rm -rf "$CONFIG_DIR"
    echo "ghfetch: removed $CONFIG_DIR"
elif [ -d "$CONFIG_DIR" ]; then
    echo "ghfetch: kept $CONFIG_DIR (use --purge-config to delete it)"
fi
if [ "$PURGE_CACHE" -eq 1 ] && [ -d "$CACHE_DIR" ]; then
    rm -rf "$CACHE_DIR"
    echo "ghfetch: removed $CACHE_DIR"
elif [ -d "$CACHE_DIR" ]; then
    echo "ghfetch: kept $CACHE_DIR (use --purge-cache to delete it)"
fi
