#!/usr/bin/env bash
# Сборка Linux-версии: релизная сборка, затем .deb и AppImage (если есть dpkg-deb и linuxdeploy).
# Запуск из корня репозитория: bash packaging/linux/build.sh
# Нужны: Rust, Qt 6.8 (QMAKE указывает на qmake6), libssl-dev не нужен (rustls).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
VERSION="${VERSION:-0.1.10}"
cd "$ROOT"

cargo build --release -p vrpg-ui -p vrpg-cli

DIST="$ROOT/dist/linux"
rm -rf "$DIST"
mkdir -p "$DIST/usr/bin" "$DIST/usr/share/applications" "$DIST/usr/share/icons/hicolor"
install -m755 target/release/void-launcher "$DIST/usr/bin/void-launcher"
install -m755 target/release/vrpg "$DIST/usr/bin/vrpg"
install -m644 packaging/linux/void-launcher.desktop "$DIST/usr/share/applications/void-launcher.desktop"
for s in 16 32 48 64 128 256 512; do
  mkdir -p "$DIST/usr/share/icons/hicolor/${s}x${s}/apps"
  install -m644 "packaging/linux/icons/void-launcher-$s.png" "$DIST/usr/share/icons/hicolor/${s}x${s}/apps/void-launcher.png"
done

# .deb
if command -v dpkg-deb >/dev/null; then
  PKG="$ROOT/dist/deb"
  rm -rf "$PKG"; mkdir -p "$PKG/DEBIAN"
  cp -r "$DIST/usr" "$PKG/"
  cat > "$PKG/DEBIAN/control" <<EOF
Package: void-launcher
Version: $VERSION
Section: games
Priority: optional
Architecture: amd64
Depends: libqt6quick6 (>= 6.8), libqt6qml6, libqt6widgets6, qt6-qpa-plugins, qt6-svg-plugins, libdbus-1-3, qml6-module-qtquick, qml6-module-qtquick-controls, qml6-module-qtquick-templates, qml6-module-qtquick-layouts, qml6-module-qtquick-window, qml6-module-qtquick-effects, qml6-module-qtquick-dialogs, qml6-module-qt-labs-platform, qml6-module-qtqml-workerscript
Maintainer: Void Servers <contact@encdev.uk>
Description: Void Launcher - game launcher for Void Servers
EOF
  dpkg-deb --build "$PKG" "$ROOT/dist/void-launcher_${VERSION}_amd64.deb"
fi

# AppImage (linuxdeploy с плагином Qt должен быть в PATH)
if command -v linuxdeploy >/dev/null; then
  QML_SOURCES_PATHS="$ROOT/crates/ui/qml" OUTPUT="$ROOT/dist/VoidLauncher-$VERSION-x86_64.AppImage" linuxdeploy --appdir "$DIST" \
    --desktop-file packaging/linux/void-launcher.desktop \
    --icon-file packaging/linux/icons/void-launcher-256.png --icon-filename void-launcher \
    --plugin qt --output appimage
fi

# Arch: pkg.tar.zst через PKGBUILD
echo "Готово: $ROOT/dist. Для Arch используйте packaging/linux/PKGBUILD (makepkg)."
