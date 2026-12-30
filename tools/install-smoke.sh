#!/bin/bash
# Transactional install integration test using the actual release payload and
# isolated home. Never touches real shortcuts, preferences, or projects.
set -euo pipefail
src=$(cd "$1" && pwd)
qa=$(mktemp -d)
trap 'rm -rf "$qa"' EXIT
export HOME="$qa/home" XDG_CONFIG_HOME="$qa/config" XDG_DATA_HOME="$qa/data"
mkdir -p "$HOME/.local/bin" "$XDG_DATA_HOME/applications" "$qa/package" "$qa/fault"
cp -a "$src/." "$qa/package/"
install_package() { bash "$qa/package/install.sh"; }
# Unrelated stable executable or desktop entry must not be replaced.
printf 'unrelated' >"$HOME/.local/bin/outtake"
if install_package; then exit 1; fi
test "$(cat "$HOME/.local/bin/outtake")" = unrelated
rm "$HOME/.local/bin/outtake"
printf 'unrelated' >"$XDG_DATA_HOME/applications/outtake.desktop"
if install_package; then exit 1; fi
test "$(cat "$XDG_DATA_HOME/applications/outtake.desktop")" = unrelated
rm "$XDG_DATA_HOME/applications/outtake.desktop"
# Migrate a previous flat payload.
mkdir -p "$HOME/.local/lib/outtake"
cp -a "$src/." "$HOME/.local/lib/outtake/"
install_package
test -L "$HOME/.local/lib/outtake"
old=$(readlink "$HOME/.local/lib/outtake")
"$HOME/.local/bin/outtake" --version
"$HOME/.local/bin/outtake-mcp" --version
sha256sum "$XDG_DATA_HOME/applications/outtake.desktop" "$XDG_DATA_HOME/mime/packages/outtake.xml" "$XDG_DATA_HOME/icons/hicolor/scalable/apps/outtake.svg" >"$qa/before"
# Failure before switch: incomplete package.
mv "$qa/package/outtake-mcp-media" "$qa/missing"
if install_package; then exit 1; fi
mv "$qa/missing" "$qa/package/outtake-mcp-media"
test "$(readlink "$HOME/.local/lib/outtake")" = "$old"
# Failure after switching and touching launcher/icon metadata: restore everything.
cat >"$qa/fault/install" <<'FAULT'
#!/bin/sh
for arg in "$@"; do case "$arg" in */outtake.xml) exit 7;; esac; done
exec /usr/bin/install "$@"
FAULT
chmod +x "$qa/fault/install"
if PATH="$qa/fault:$PATH" bash "$qa/package/install.sh"; then exit 1; fi
test "$(readlink "$HOME/.local/lib/outtake")" = "$old"
sha256sum -c "$qa/before"
"$HOME/.local/bin/outtake" --version
# Simulate a second failure while restoring metadata: keep the snapshot and
# whatever previous launcher content could not be restored, rather than erase it.
cat >"$qa/fault/cp" <<'FAULT'
#!/bin/sh
case "$2" in */.outtake-metadata-*/desktop) exit 8;; esac
exec /usr/bin/cp "$@"
FAULT
chmod +x "$qa/fault/cp"
if PATH="$qa/fault:$PATH" bash "$qa/package/install.sh" >"$qa/failed-rollback" 2>&1; then exit 1; fi
grep -q 'rollback could not be completed' "$qa/failed-rollback"
test "$(readlink "$HOME/.local/lib/outtake")" = "$old"
backup=$(find "$HOME/.local/lib" -maxdepth 1 -type d -name '.outtake-metadata-*' | head -n1)
test -s "$backup/desktop"
sha256sum -c "$qa/before"
rm "$qa/fault/cp"
install_package
test "$(readlink "$HOME/.local/lib/outtake")" != "$old"
test -x "$old/outtake"
mkdir -p "$XDG_DATA_HOME/outtake"; printf 'keep' >"$XDG_DATA_HOME/outtake/sentinel"
bash "$qa/package/install.sh" --remove
test ! -e "$HOME/.local/lib/outtake"
test "$(cat "$XDG_DATA_HOME/outtake/sentinel")" = keep
echo "Transactional installation, rollback, collision refusal, upgrade and uninstall verified"
