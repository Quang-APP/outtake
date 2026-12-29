#!/bin/sh
# Installs Outtake for the current user. No sudo, nothing outside your home folder.
# usage: ./install.sh            install or update
#        ./install.sh --remove   uninstall (your videos, projects and settings stay)
set -eu
here=$(cd "$(dirname "$0")" && pwd)
bin="$HOME/.local/bin"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
home="$HOME/.local/lib/outtake"
refresh() {
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$data/applications" 2>/dev/null || true
    command -v update-mime-database >/dev/null 2>&1 && update-mime-database "$data/mime" 2>/dev/null || true
    command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -qtf "$data/icons/hicolor" 2>/dev/null || true
}
if [ "${1:-}" = "--remove" ]; then
    # The shortcuts that the recorder entered in the desktop's settings go too.
    [ -x "$home/outtake" ] && "$home/outtake" shortcuts off >/dev/null 2>&1 || true
    rm -rf "$home"
    rm -f "$bin/outtake" "$bin/outtake-mcp" "$data/applications/outtake.desktop" "$data/mime/packages/outtake.xml" "$data/icons/hicolor/scalable/apps/outtake.svg"
    refresh
    echo "Outtake is removed."
    exit 0
fi
mkdir -p "$bin" "$home" "$data/applications" "$data/mime/packages" "$data/icons/hicolor/scalable/apps"
# Beside the old one first, so that an update works while the app is open.
rm -rf "$home/.new"; mkdir "$home/.new"
cp -a "$here/outtake" "$here/outtake-mcp" "$here/outtake-mcp-media" "$here/MCP.md" "$here/lib" "$here/LICENSES.txt" "$home/.new/"
rm -rf "$home/.old"; mkdir "$home/.old"
for f in outtake outtake-mcp outtake-mcp-media MCP.md lib LICENSES.txt; do [ -e "$home/$f" ] && mv "$home/$f" "$home/.old/"; mv "$home/.new/$f" "$home/$f"; done
rm -rf "$home/.new" "$home/.old"
ln -sfn "$home/outtake" "$bin/outtake"
ln -sfn "$home/outtake-mcp" "$bin/outtake-mcp"
echo "Optional MCP: $bin/outtake-mcp --root /path/to/projects (see $home/MCP.md)"
install -m 644 "$here/outtake.svg" "$data/icons/hicolor/scalable/apps/outtake.svg"
install -m 644 "$here/outtake.xml" "$data/mime/packages/outtake.xml"
# The full path works even when ~/.local/bin isn't on PATH.
sed "s|^Exec=outtake|Exec=\"$home/outtake\"|" "$here/outtake.desktop" >"$data/applications/outtake.desktop"
refresh
missing=$(ldd "$home/outtake" 2>/dev/null | awk '/not found/{print $1}')
[ -z "$missing" ] || echo "These libraries are missing: $missing"
if ! ldconfig -p 2>/dev/null | grep -q libvulkan.so.1; then
    echo "Vulkan is missing. On Ubuntu or Zorin: sudo apt install libvulkan1 mesa-vulkan-drivers"
fi
echo "Outtake is installed. Open it from the app menu, or run: $home/outtake"
