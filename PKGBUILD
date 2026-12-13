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
  'lilv'
  # Klyntone Orchestra (VST3) enlaza libsfizz y, a través de ella, pugixml.
  'sfizz-lib'
  'pugixml'
)
# yabridge se compila desde un commit fijado (ver _yabridge_commit) para
# incluir el arreglo de input de Wine 9.22+.
makedepends=(
  'rust' 'cargo' 'pkgconf' 'clang' 'base-devel'
  'git' 'meson' 'ninja' 'cmake' 'wine' 'libxcb'
  'asio' 'bitsery' 'function2' 'tomlplusplus' 'ghc-filesystem' 'clap'
)
optdepends=(
  'polkit: instalar plugins desde el catálogo'
  'wine: ejecutar plugins de Windows a través del yabridge incluido'
  'curl: descargar librerías de orquesta'
  'unzip: extraer librerías de orquesta'
  'surge-xt-vst3: sintetizador Surge XT'
  'dexed-vst3: sintetizador FM Dexed'
  'ob-xf-vst3: sintetizador Oberheim OB-Xf'
  'odin2-synthesizer-vst3: sintetizador Odin 2'
  'cardinal-vst3: sintetizador modular Cardinal'
  'sfizz-vst3: sampler SFZ para orquestas'
  'drumgizmo-lv2: batería DrumGizmo'
  'geonkick-vst3: percusión Geonkick'
  'lsp-plugins-vst3: suite de efectos LSP'
  'dragonfly-reverb-vst3: reverbs Dragonfly'
  'zam-plugins-vst3: efectos ZamAudio'
  'aida-x-vst3: modelos de amplificadores AIDA-X'
  'master_me-vst3: mastering Master Me'
  'calf: suite de efectos LV2'
  'x42-plugins-lv2: utilidades LV2 x42'
  'distrho-ports-vst3: efectos DISTRHO'
)
options=(!lto)
_yabridge_commit=7529c2d67330f7507649e903ce90782b58153a95
source=("git+https://github.com/robbert-vdh/yabridge#commit=$_yabridge_commit")
sha256sums=('SKIP')

build() {
  cd "$startdir"
  cargo build --release --locked
  # Klyntone Orchestra, Klyntone NOCTYRA y Klyntone Fracture son workspaces
  # Cargo independientes.
  ( cd plugins/klyntone-orchestra && cargo build --release --locked )
  ( cd plugins/klyntone-noctyra && cargo build --release --locked )
  ( cd plugins/klyntone-fracture && cargo build --release --locked )

  # yabridge fijado: incluye el nuevo embebido de ventanas que arregla los
  # clicks en los editores con Wine 9.22+ (upstream master, sin release).
  meson setup "$srcdir/yabridge/build" "$srcdir/yabridge" \
    --cross-file "$srcdir/yabridge/cross-wine.conf" \
    --buildtype=release \
    -Dbitbridge=false
  ninja -C "$srcdir/yabridge/build"
  ( cd "$srcdir/yabridge/tools/yabridgectl" && CARGO_TARGET_DIR="$srcdir/yabridge/tools/yabridgectl/target" cargo build --release )
}

package() {
  cd "$startdir"
  install -Dm755 target/release/klyntone "$pkgdir/usr/bin/klyntone"
  install -Dm644 packaging/klyntone.desktop \
    "$pkgdir/usr/share/applications/klyntone.desktop"
  install -Dm644 packaging/klyntone.svg \
    "$pkgdir/usr/share/icons/hicolor/scalable/apps/klyntone.svg"
  for size in 16 22 24 32 48 64 96 128 256 512; do
    install -Dm644 "packaging/icons/hicolor/${size}x${size}/apps/klyntone.png" \
      "$pkgdir/usr/share/icons/hicolor/${size}x${size}/apps/klyntone.png"
  done
  install -Dm644 LICENSE "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
  install -Dm644 THIRD_PARTY_LICENSES.md \
    "$pkgdir/usr/share/licenses/$pkgname/THIRD_PARTY_LICENSES.md"
  install -Dm644 plugins/klyntone-orchestra/THIRD_PARTY_LICENSES.md \
    "$pkgdir/usr/share/licenses/$pkgname/Klyntone-Orchestra-THIRD_PARTY_LICENSES.md"
  install -Dm644 plugins/klyntone-noctyra/THIRD_PARTY_LICENSES.md \
    "$pkgdir/usr/share/licenses/$pkgname/Klyntone-Noctyra-THIRD_PARTY_LICENSES.md"
  install -Dm644 plugins/klyntone-fracture/THIRD_PARTY_LICENSES.md \
    "$pkgdir/usr/share/licenses/$pkgname/Klyntone-Fracture-THIRD_PARTY_LICENSES.md"

  # Bundles VST3 (solo necesitan Contents/x86_64-linux/<name>.so).
  local orchestra_bundle="$pkgdir/usr/lib/vst3/Klyntone Orchestra.vst3"
  install -d "$orchestra_bundle/Contents/x86_64-linux"
  install -Dm755 plugins/klyntone-orchestra/target/release/libklyntone_orchestra.so \
    "$orchestra_bundle/Contents/x86_64-linux/Klyntone Orchestra.so"

  local noctyra_bundle="$pkgdir/usr/lib/vst3/Klyntone Noctyra.vst3"
  install -d "$noctyra_bundle/Contents/x86_64-linux"
  install -Dm755 plugins/klyntone-noctyra/target/release/libklyntone_noctyra.so \
    "$noctyra_bundle/Contents/x86_64-linux/Klyntone Noctyra.so"

  local fracture_bundle="$pkgdir/usr/lib/vst3/Klyntone Fracture.vst3"
  install -d "$fracture_bundle/Contents/x86_64-linux"
  install -Dm755 plugins/klyntone-fracture/target/release/libklyntone_fracture.so \
    "$fracture_bundle/Contents/x86_64-linux/Klyntone Fracture.so"

  install -Dm755 scripts/install_orchestra.sh \
    "$pkgdir/usr/share/klyntone/scripts/install_orchestra.sh"

  # Puente de plugins de Windows incluido y fijado. Klyntone lo antepone al
  # PATH, así que el paquete `yabridge` de la distro no lo pisa.
  local bridge="$pkgdir/usr/lib/klyntone/yabridge"
  install -dm755 "$bridge"
  install -m755 "$srcdir/yabridge/build/yabridge-host.exe" \
    "$srcdir/yabridge/build/yabridge-host.exe.so" "$bridge/"
  install -m755 "$srcdir/yabridge/build/libyabridge-chainloader-vst2.so" \
    "$srcdir/yabridge/build/libyabridge-chainloader-vst3.so" \
    "$srcdir/yabridge/build/libyabridge-chainloader-clap.so" "$bridge/"
  install -m755 "$srcdir/yabridge/build/libyabridge-vst2.so" \
    "$srcdir/yabridge/build/libyabridge-vst3.so" \
    "$srcdir/yabridge/build/libyabridge-clap.so" "$bridge/"
  install -m755 "$srcdir/yabridge/tools/yabridgectl/target/release/yabridgectl" "$bridge/"
  if [ -f "$srcdir/yabridge/COPYING" ]; then
    install -Dm644 "$srcdir/yabridge/COPYING" \
      "$pkgdir/usr/share/licenses/$pkgname/yabridge-COPYING"
  elif [ -f "$srcdir/yabridge/LICENSE" ]; then
    install -Dm644 "$srcdir/yabridge/LICENSE" \
      "$pkgdir/usr/share/licenses/$pkgname/yabridge-LICENSE"
  fi
}
