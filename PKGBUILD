# Maintainer: Klyntone contributors
pkgname=klyntone-git
pkgver=0.1.0
pkgrel=1
pkgdesc="Editor de audio multipista con timeline de video y plugins VST/VSTi"
arch=('x86_64')
url="https://example.invalid/klyntone"
license=('GPL-3.0-or-later')
depends=(
  'ffmpeg'
  'alsa-lib'
  'libx11'
  'libxkbcommon'
  'wayland'
  'vulkan-icd-loader'
  'rubberband'
)
makedepends=('rust' 'cargo' 'pkgconf' 'clang' 'base-devel')
options=(!lto)
source=()
sha256sums=()

build() {
  cd "$startdir"
  cargo build --release --locked
}

package() {
  cd "$startdir"
  install -Dm755 target/release/klyntone "$pkgdir/usr/bin/klyntone"
  install -Dm644 packaging/klyntone.desktop \
    "$pkgdir/usr/share/applications/klyntone.desktop"
  install -Dm644 packaging/klyntone.svg \
    "$pkgdir/usr/share/icons/hicolor/scalable/apps/klyntone.svg"
  install -Dm644 LICENSE "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
  install -Dm644 THIRD_PARTY_LICENSES.md \
    "$pkgdir/usr/share/licenses/$pkgname/THIRD_PARTY_LICENSES.md"
}
