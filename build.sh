#!/usr/bin/env bash

# Build script for astralia-shell
# Use:
# <empty>: build the release binary
# setup: install build and runtime dependencies
# test: run the unit tests
# install: build and deploy system-wide (DESTDIR=dir stages into dir without sudo)
# restart: stop the running shell, wait 1s, start it; extra arguments are passed to it
# run: install and restart
# uninstall: stop the running shell and remove everything install placed (honours DESTDIR)
# release: build, pack and upload to the rolling "latest" GitHub release (needs gh)
# fetch: download the "latest" GitHub release and unpack it over /, no compile
# ASTRALIA_SHELL_BUILD_JOBS=N: parallel compile jobs (default: all cores)

set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

BIN=astralia
JOBS="${ASTRALIA_SHELL_BUILD_JOBS:-$(nproc)}"
DESTDIR="${DESTDIR:-}"
DATA=/usr/share/astralia-shell
ASSETS=(
    fonts/tabler-icons.ttf
    fonts/ComicShannsMono-Regular.otf
    fonts/YujiMai.ttf
    stiletto.svg
    wallpaper/default.jpg
    bamboo/bamboo.png
    logout/logo.png
    polkit/electro.png
    pam/astralia-shell
    constellation/C1.png
    constellation/C2.png
    constellation/C3.png
    constellation/C4.png
    constellation/C5.png
    constellation/C6.png
)

as_root() { if [[ -z "$DESTDIR" ]]; then sudo "$@"; else "$@"; fi; }

cmd_default() { cargo build --release -j "$JOBS"; }
cmd_setup() {
    sudo pacman -Syu --needed rust clang pkgconf cairo pango libxkbcommon mesa libglvnd wayland wayland-protocols pipewire wireplumber pam ffmpeg polkit bluez networkmanager upower brightnessctl fd
}

cmd_test() { cargo test --release -j "$JOBS"; cargo test --release -j "$JOBS" --no-default-features; }

cmd_install() {
    cmd_default
    as_root install -Dm755 "target/release/$BIN" "$DESTDIR/usr/bin/$BIN"
    local asset
    for asset in "${ASSETS[@]}"; do
        as_root install -Dm644 "assets/$asset" "$DESTDIR$DATA/$asset"
    done
    sed "s|@icon@|$DATA/bamboo/bamboo.png|" assets/bamboo/astralia-shell-bamboo.desktop.in |
        as_root install -Dm644 /dev/stdin "$DESTDIR/usr/share/applications/astralia-shell-bamboo.desktop"
}

cmd_restart() { "$BIN" kill 2>/dev/null || true; sleep 1; "$BIN" "$@"; }
cmd_run() { cmd_install; cmd_restart "$@"; }

cmd_uninstall() {
    [[ -n "$DESTDIR" ]] || "$BIN" kill 2>/dev/null || true
    as_root rm -rf "$DESTDIR/usr/bin/$BIN" "$DESTDIR$DATA" "$DESTDIR/usr/share/applications/astralia-shell-bamboo.desktop"
}

TARBALL="astralia-shell-$(uname -m).tar.gz"

cmd_release() {
    rm -rf target/pkg
    local DESTDIR="$PWD/target/pkg"
    cmd_install
    tar -C target/pkg -czf "target/$TARBALL" usr
    gh release upload latest "target/$TARBALL" --clobber ||
        gh release create latest "target/$TARBALL" --title latest --notes "rolling build"
}

cmd_fetch() {
    local tmp
    tmp="$(mktemp -d)"
    curl -fL -o "$tmp/$TARBALL" "https://github.com/astralia-suite/astralia-shell/releases/download/latest/$TARBALL"
    sudo tar -C / --no-same-owner -xzf "$tmp/$TARBALL"
    rm -rf "$tmp"
}

main() {
    local cmd="${1:-default}"
    case "$cmd" in
    default | setup | test | install | restart | run | uninstall | release | fetch) shift || true; "cmd_$cmd" "$@" ;;
    *) echo "unknown command: $cmd" >&2; exit 2 ;;
    esac
}

main "$@"
