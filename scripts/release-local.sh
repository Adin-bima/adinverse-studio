#!/usr/bin/env bash
# Build Linux release artifacts locally and publish them as a GitHub (pre)release.
# Usage: scripts/release-local.sh            (uses the version in src-tauri/tauri.conf.json)
# Windows/macOS installers are not built here (they need their own OS or a manual
# run of the "Release" workflow).
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION=$(jq -r .version src-tauri/tauri.conf.json)
TAG="v$VERSION"
REPO=${REPO:-Adin-bima/adinverse-studio}
HEAVY=${HEAVY:-}   # optional wrapper that queues heavy commands (e.g. a memory guard)
export PATH="$HOME/.cargo/bin:$PATH" CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-2}

git rev-parse "$TAG" >/dev/null 2>&1 || { echo "tag $TAG belum ada: buat dulu (git tag -a $TAG)"; exit 1; }
[ "$(git rev-parse "$TAG^{commit}")" = "$(git rev-parse HEAD)" ] || { echo "HEAD bukan $TAG"; exit 1; }
[ -z "$(git status --porcelain --untracked-files=no)" ] || { echo "working tree kotor"; exit 1; }

$HEAVY pnpm install --frozen-lockfile
$HEAVY pnpm tauri build --bundles deb,appimage

BUNDLE=src-tauri/target/release/bundle
mapfile -t FILES < <(ls "$BUNDLE"/deb/*"_${VERSION}_"*.deb "$BUNDLE"/appimage/*"_${VERSION}_"*.AppImage)
[ "${#FILES[@]}" -ge 2 ] || { echo "artefak tidak lengkap"; exit 1; }

NOTES=$(awk -v v="$VERSION" '$0 ~ "^## \\["v"\\]" {f=1; next} /^## \[/ {f=0} f' CHANGELOG.md)
PRE=""; [[ "$VERSION" == *-* ]] && PRE="--prerelease"
git push origin "$TAG"
gh release create "$TAG" --repo "$REPO" --title "Adinverse Studio $VERSION" --notes "$NOTES" $PRE "${FILES[@]}"
echo "rilis: https://github.com/$REPO/releases/tag/$TAG"
