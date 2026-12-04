# Maintainer: The-duckling-Group <https://github.com/The-duckling-Group/ducklingAI-Bar>
pkgname=ducklingos-ai-bar
pkgver=0.1.0
pkgrel=1
pkgdesc="Native quick-access AI interface for ducklingOS (Alt+Space)"
arch=('x86_64' 'aarch64')
url="https://github.com/The-duckling-Group/ducklingAI-Bar"
license=('GPL-3.0-or-later')
depends=(
    'gcc-libs'
    'glibc'
    'dbus'
    'fontconfig'
    'freetype2'
    'libxkbcommon'
    'wayland'
    'libx11'
    'vulkan-icd-loader'
    'ducklingai-services'
)
optdepends=(
    'kconfig: KDE Plasma global shortcut configuration (Alt+Space)'
    'qt6-tools: qdbus6 shortcut reload support'
)
makedepends=(
    'cargo'
    'pkgconf'
    'clang'
)
source=("$pkgname-$pkgver.tar.gz::https://github.com/The-duckling-Group/ducklingAI-Bar/archive/refs/tags/v$pkgver.tar.gz")
sha256sums=('SKIP')

prepare() {
    cd "$srcdir/ducklingAI-Bar-$pkgver"
    export RUSTUP_TOOLCHAIN=stable
    cargo fetch --locked --target "$(rustc -vV | sed -n 's/host: //p')"
}

build() {
    cd "$srcdir/ducklingAI-Bar-$pkgver"
    export RUSTUP_TOOLCHAIN=stable
    export CARGO_TARGET_DIR="$srcdir/target"
    cargo build --frozen --release --manifest-path Cargo.toml
}

package() {
    local root="$srcdir/ducklingAI-Bar-$pkgver"

    install -Dm755 "$srcdir/target/release/ducklingai-bar" \
        "$pkgdir/usr/bin/ducklingai-bar"

    install -Dm644 "$root/assets/ducklingai-bar.desktop" \
        "$pkgdir/usr/share/applications/ducklingai-bar.desktop"

    install -Dm644 "$root/assets/ducklingai-bar-autostart.desktop" \
        "$pkgdir/etc/xdg/autostart/ducklingai-bar-autostart.desktop"

    install -Dm755 "$root/scripts/setup-shortcut.sh" \
        "$pkgdir/usr/lib/ducklingai-bar/setup-shortcut.sh"
}
