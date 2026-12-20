#!/usr/bin/env sh
# Builds the macOS (.app/.dmg) or Linux (.deb/.AppImage) installer into dist/.
# Run from the project folder: ./packaging/build-installer.sh
set -eu
cd "$(dirname "$0")/.."
if ! command -v cargo-packager >/dev/null 2>&1; then
    echo "Installing cargo-packager (first time only)..."
    cargo install cargo-packager --locked
fi
case "$(uname -s)" in
    Darwin) formats="app,dmg" ;;
    *) formats="deb,appimage" ;;
esac
cargo packager --release --formats "$formats"
echo "Done. The installer is in $(pwd)/dist"
