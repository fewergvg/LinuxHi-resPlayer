# Maintainer: ArchiveTune Linux
# Build safely with: BUILDDIR=/tmp/archivetune-makepkg makepkg -f
pkgname=archivetune-linux
pkgver=0.2.2
pkgrel=1
pkgdesc="Bit-perfect local FLAC music player with synced lyrics and DAC engine for Arch Linux, inspired by ArchiveTune"
arch=('x86_64')
url="https://github.com/rukamori/ArchiveTune"
license=('GPL-3.0-or-later')
depends=('mpv' 'webkit2gtk-4.1' 'gtk3' 'alsa-utils')
optdepends=(
  'pipewire: Native dynamic sample-rate switching via pw-metadata'
  'zenity: Native folder picker dialog'
)
makedepends=('rust' 'cargo' 'nodejs' 'npm')
options=('!lto')
source=()

build() {
  cd "$startdir"
  npm install
  npm run build
  cd src-tauri
  unset CFLAGS CXXFLAGS CPPFLAGS
  cargo build --release --features custom-protocol --locked || cargo build --release --features custom-protocol
}

package() {
  cd "$startdir"
  install -Dm755 "src-tauri/target/release/archivetune-linux" "$pkgdir/usr/bin/archivetune"
  install -Dm644 "archivetune.desktop" "$pkgdir/usr/share/applications/archivetune.desktop"
  install -Dm644 "src-tauri/icons/icon.png" "$pkgdir/usr/share/icons/hicolor/512x512/apps/archivetune.png"
}
