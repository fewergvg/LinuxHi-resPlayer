# Maintainer: ArchiveTune Linux contributors

pkgname=archivetune-linux
pkgver=0.1.0
pkgrel=1
pkgdesc='Local-first Wayland music player — GTK4 UI bootstrap'
arch=('x86_64')
url='https://github.com/rukamori/ArchiveTune'
license=('MIT')

depends=(
  'glibc'
  'gcc-libs'
  'glib2'
  'gtk4>=4.12'
  'libadwaita>=1.6'
)

makedepends=(
  'rust'
  'pkgconf'
)

optdepends=(
  'xdg-desktop-portal-gtk: desktop settings and file chooser portal'
  'xdg-desktop-portal-hyprland: Hyprland desktop portal integration'
)

source=("${pkgname}-${pkgver}.tar.gz")

# Local bootstrap only.
# Run updpkgsums after generating the archive, before makepkg.
sha256sums=('SKIP')

prepare() {
  cd "${srcdir}/${pkgname}-${pkgver}"

  export CARGO_HOME="${srcdir}/cargo-home"

  # Dependency downloads happen here, not during the frozen build.
  cargo fetch --locked
}

build() {
  cd "${srcdir}/${pkgname}-${pkgver}"

  export CARGO_HOME="${srcdir}/cargo-home"
  export CARGO_TARGET_DIR="${srcdir}/target"

  cargo build --frozen --release
}

check() {
  cd "${srcdir}/${pkgname}-${pkgver}"

  export CARGO_HOME="${srcdir}/cargo-home"
  export CARGO_TARGET_DIR="${srcdir}/target"

  cargo test --frozen --release
}

package() {
  cd "${srcdir}/${pkgname}-${pkgver}"

  install -Dm755 \
    "${srcdir}/target/release/archivetune-linux" \
    "${pkgdir}/usr/bin/archivetune-linux"

  install -Dm644 \
    "data/io.github.rukamori.ArchiveTuneLinux.desktop" \
    "${pkgdir}/usr/share/applications/io.github.rukamori.ArchiveTuneLinux.desktop"

  install -Dm644 \
    LICENSE \
    "${pkgdir}/usr/share/licenses/${pkgname}/LICENSE"
}