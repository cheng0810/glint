#!/bin/sh
# Installs Glint for the current user, or removes it: ./install.sh [--remove]
set -eu
here=$(cd "$(dirname "$0")" && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}
program=$HOME/.local/bin/glint
entry=$data/applications/glint.desktop
icon=$data/icons/hicolor/512x512/apps/glint.png
if [ "${1:-}" = --remove ]; then
    settings=${XDG_CONFIG_HOME:-$HOME/.config}/glint
    # The history of folders goes too, as on Windows.
    rm -f "$program" "$entry" "$icon" "$settings"/folders.txt "$settings"/folders.*.new
    echo "Glint was removed. Its settings are still in $settings."
else
    install -Dm755 "$here/glint" "$program"
    install -Dm644 "$here/glint.png" "$icon"
    mkdir -p "$(dirname "$entry")"
    # Desktops may not look for programs in ~/.local/bin.
    # A running desktop does not look for new icons by their name.
    sed -e "s|^Exec=glint|Exec=\"$program\"|" -e "s|^Icon=glint|Icon=$icon|" "$here/glint.desktop" > "$entry"
    echo 'Glint was installed. Choose it in the "Open with" menu of a photo.'
fi
if command -v update-desktop-database > /dev/null; then
    update-desktop-database "$data/applications" || true
fi
