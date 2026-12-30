#!/bin/sh
# Installs Outtake for the current user. No sudo, nothing outside your home folder.
# usage: ./install.sh            install or update
#        ./install.sh --remove   uninstall (your videos, projects and settings stay)
set -eu
here=$(cd "$(dirname "$0")" && pwd)
bin="$HOME/.local/bin"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
# The XDG specification ignores relative directories. Using one here would
# install the launcher into whichever directory the installer was run from.
case "$data" in /*) ;; *) data="$HOME/.local/share" ;; esac
lib="$HOME/.local/lib"
home="$lib/outtake"
versions="$lib/outtake-versions"
refresh() {
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$data/applications" 2>/dev/null || true
    command -v update-mime-database >/dev/null 2>&1 && update-mime-database "$data/mime" 2>/dev/null || true
    command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -qtf "$data/icons/hicolor" 2>/dev/null || true
}
mkdir -p "$lib"
# Serialize updates/uninstalls and release automatically on process exit.
command -v flock >/dev/null 2>&1 || { echo "Outtake installation requires flock (util-linux)." >&2; exit 1; }
exec 9>"$lib/.outtake-install.lock"
flock -n 9 || { echo "Another Outtake installer is running." >&2; exit 1; }
owned_home() {
    if [ -L "$home" ]; then
        target=$(readlink "$home")
        case "$target" in "$versions"/release-*) [ -f "$target/.outtake-install" ] ;; *) return 1 ;; esac
    elif [ -d "$home" ]; then [ -x "$home/outtake" ] && [ -x "$home/outtake-mcp" ] && [ -d "$home/lib" ]
    else [ ! -e "$home" ]; fi
}
owned_home || { echo "Refusing to replace an unrelated location: $home" >&2; exit 1; }
desktop="$data/applications/outtake.desktop"
mime="$data/mime/packages/outtake.xml"
icon="$data/icons/hicolor/scalable/apps/outtake.svg"
present() { [ -e "$1" ] || [ -L "$1" ]; }
owned_bin() { ! present "$bin/$1" || [ "$(readlink "$bin/$1" 2>/dev/null || true)" = "$home/$1" ]; }
owned_desktop() { ! present "$desktop" || { [ ! -L "$desktop" ] && grep -Fq "Exec=\"$home/outtake\"" "$desktop" && grep -Fxq 'StartupWMClass=outtake' "$desktop"; }; }
owned_asset() {
    path=$1; name=$2; incoming=$3
    ! present "$path" || { [ ! -L "$path" ] && { { [ -f "$home/$name" ] && cmp -s "$path" "$home/$name"; } || cmp -s "$path" "$incoming"; }; }
}
if [ "${1:-}" = "--remove" ]; then
    [ -x "$home/outtake" ] && "$home/outtake" shortcuts off >/dev/null 2>&1 || true
    owned_desktop && rm -f "$desktop" || true
    owned_asset "$mime" outtake.xml "$here/outtake.xml" && rm -f "$mime" || true
    owned_asset "$icon" outtake.svg "$here/outtake.svg" && rm -f "$icon" || true
    if [ -L "$home" ]; then rm -f "$home"; elif [ -d "$home" ]; then rm -rf "$home"; fi
    if [ -d "$versions" ]; then
        for v in "$versions"/release-* "$versions"/legacy-*; do
            [ -d "$v" ] && [ -f "$v/.outtake-install" ] && rm -rf "$v" || true
        done
        rmdir "$versions" 2>/dev/null || true
    fi
    for n in outtake outtake-mcp; do
        [ "$(readlink "$bin/$n" 2>/dev/null || true)" = "$home/$n" ] && rm -f "$bin/$n" || true
    done
    refresh
    echo "Outtake is removed."
    exit 0
fi
[ "$#" -eq 0 ] || { echo "Usage: ./install.sh [--remove]" >&2; exit 1; }
# Verify all inputs before touching an existing install.
for name in outtake outtake-mcp outtake-mcp-media; do [ -x "$here/$name" ] || { echo "Missing executable: $name" >&2; exit 1; }; done
for name in MCP.md LICENSES.txt outtake.svg outtake.xml outtake.desktop; do [ -s "$here/$name" ] || { echo "Missing package file: $name" >&2; exit 1; }; done
for libname in avformat avcodec avfilter swscale swresample avutil; do
    set -- "$here/lib/lib$libname.so."*
    [ -f "$1" ] || { echo "Missing package library: lib$libname" >&2; exit 1; }
done
for n in outtake outtake-mcp; do owned_bin "$n" || { echo "Refusing to replace unrelated launcher: $bin/$n" >&2; exit 1; }; done
owned_desktop || { echo "Refusing to replace unrelated desktop entry: $desktop" >&2; exit 1; }
owned_asset "$mime" outtake.xml "$here/outtake.xml" || { echo "Refusing to replace unrelated MIME entry: $mime" >&2; exit 1; }
owned_asset "$icon" outtake.svg "$here/outtake.svg" || { echo "Refusing to replace unrelated icon: $icon" >&2; exit 1; }
mkdir -p "$bin" "$versions" "$data/applications" "$data/mime/packages" "$data/icons/hicolor/scalable/apps"
# Stage an entire immutable version and validate before changing the stable path.
stage=$(mktemp -d "$versions/release-XXXXXXXX")
link="$lib/.outtake-link-$$"
legacy=""
old=""
switched=0
meta_changed=0
backup=$(mktemp -d "$lib/.outtake-metadata-XXXXXXXX")
backup_one() { present "$1" && cp -a "$1" "$backup/$2" || { ! present "$1"; }; }
restore_one() {
    if present "$backup/$2"; then
        restored=$(mktemp "$(dirname "$1")/.outtake-restore-XXXXXXXX") || return 1
        rm -f "$restored" || return 1
        { cp -a "$backup/$2" "$restored" && mv -Tf "$restored" "$1"; } || { rm -f "$restored"; return 1; }
    else rm -f "$1"; fi
}
cleanup() {
    rc=$?
    trap - EXIT HUP INT TERM
    set +e
    rollback_ok=1
    rm -f "$link" || rollback_ok=0
    if [ "$rc" -ne 0 ]; then
        if [ "$meta_changed" -eq 1 ]; then
            restore_one "$bin/outtake" bin-outtake || rollback_ok=0
            restore_one "$bin/outtake-mcp" bin-mcp || rollback_ok=0
            restore_one "$desktop" desktop || rollback_ok=0
            restore_one "$mime" mime || rollback_ok=0
            restore_one "$icon" icon || rollback_ok=0
            refresh
        fi
        if [ "$switched" -eq 1 ]; then
            if [ -n "$old" ]; then { ln -s "$old" "$link" && mv -Tf "$link" "$home"; } || rollback_ok=0
            else rm -f "$home" || rollback_ok=0; fi
        fi
        if [ -n "$legacy" ] && [ -d "$legacy" ]; then
            if ! present "$home"; then { mv "$legacy" "$home" && rm -f "$home/.outtake-install"; } || rollback_ok=0
            else rollback_ok=0; fi
        fi
        if [ "$rollback_ok" -eq 1 ]; then
            [ -n "$stage" ] && [ -d "$stage" ] && rm -rf "$stage" || true
            echo "Outtake installation was not completed; previous version and launcher metadata restored." >&2
        else
            echo "Installation and rollback could not be completed. Prior payloads and metadata backup are retained at $versions and $backup." >&2
            exit "$rc"
        fi
    fi
    rm -rf "$backup"
    exit "$rc"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
backup_one "$bin/outtake" bin-outtake
backup_one "$bin/outtake-mcp" bin-mcp
backup_one "$desktop" desktop
backup_one "$mime" mime
backup_one "$icon" icon
cp -a "$here/outtake" "$here/outtake-mcp" "$here/outtake-mcp-media" "$here/MCP.md" "$here/lib" "$here/LICENSES.txt" "$here/outtake.svg" "$here/outtake.xml" "$here/outtake.desktop" "$stage/"
touch "$stage/.outtake-install"
# Check entry points before publishing; --version doesn't start the GUI or MCP.
"$stage/outtake" --version >/dev/null
"$stage/outtake-mcp" --version >/dev/null
if [ -L "$home" ]; then old=$(readlink "$home")
elif [ -d "$home" ]; then
    # One-time migration of old flat installs; restore on any error.
    legacy=$(mktemp -d "$versions/legacy-XXXXXXXX")
    rmdir "$legacy"; mv "$home" "$legacy"; touch "$legacy/.outtake-install"
fi
ln -s "$stage" "$link"
mv -Tf "$link" "$home"
switched=1
# Stable entry points remain valid across version swaps. Each metadata file is
# staged beside its destination, then renamed; snapshots permit rollback.
meta_changed=1
put_link() {
    tmp=$(mktemp "$(dirname "$2")/.outtake-launch-XXXXXXXX")
    rm -f "$tmp"; ln -s "$1" "$tmp" && mv -Tf "$tmp" "$2" || { rm -f "$tmp"; return 1; }
}
put_file() {
    tmp=$(mktemp "$(dirname "$2")/.outtake-meta-XXXXXXXX")
    install -m 644 "$1" "$tmp" && mv -Tf "$tmp" "$2" || { rm -f "$tmp"; return 1; }
}
put_link "$home/outtake" "$bin/outtake"
put_link "$home/outtake-mcp" "$bin/outtake-mcp"
put_file "$here/outtake.svg" "$icon"
put_file "$here/outtake.xml" "$mime"
escaped=$(printf '%s' "$home/outtake" | sed 's/[\&|]/\\&/g')
sed "s|^Exec=outtake|Exec=\"$escaped\"|" "$here/outtake.desktop" >"$backup/new-desktop"
put_file "$backup/new-desktop" "$desktop"
refresh
stage=""
trap - EXIT HUP INT TERM
rm -rf "$backup"
echo "Optional MCP: $bin/outtake-mcp --root /path/to/projects (see $home/MCP.md)"
missing=$(ldd "$home/outtake" 2>/dev/null | awk '/not found/{print $1}')
[ -z "$missing" ] || echo "These libraries are missing: $missing"
if ! ldconfig -p 2>/dev/null | grep -q libvulkan.so.1; then
    echo "Vulkan is missing. On Ubuntu or Zorin: sudo apt install libvulkan1 mesa-vulkan-drivers"
fi
if ! ldconfig -p 2>/dev/null | grep -q 'libxkbcommon-x11\.so'; then
    echo "X11 keyboard support is missing. On Ubuntu or Zorin: sudo apt install libxkbcommon-x11-0 libxcb-xkb1"
fi
echo "Outtake is installed. Open it from the app menu, or run: $home/outtake"
echo "Older managed payloads are retained so a running editor/MCP can finish safely. To clear them, close Outtake and its MCP client, uninstall with --remove, then install the current bundle. Projects and settings stay."
