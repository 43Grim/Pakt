#!/bin/sh
# Installs Pakt for the current user (no root needed).
# Usage: ./install.sh            install
#        ./install.sh --uninstall remove
set -e
here=$(cd "$(dirname "$0")" && pwd)
bin="$HOME/.local/bin/pakt"
icon="$HOME/.local/share/icons/hicolor/scalable/apps/pakt.svg"
desktop="$HOME/.local/share/applications/pakt.desktop"

if [ "$1" = "--uninstall" ]; then
    rm -f "$bin" "$icon" "$desktop"
    echo "Pakt removed. Your settings are still in ~/.config/pakt."
    exit 0
fi

install -Dm755 "$here/pakt" "$bin"
install -Dm644 "$here/pakt.svg" "$icon"
install -Dm644 "$here/pakt.desktop" "$desktop"
command -v update-desktop-database >/dev/null 2>&1 &&
    update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true

echo "Pakt installed to $bin"
case ":$PATH:" in
    *":$HOME/.local/bin:"*) ;;
    *) echo "Note: ~/.local/bin is not on your PATH. Add it, or start Pakt from your app menu." ;;
esac
