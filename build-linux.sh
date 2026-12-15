#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

case "${1:-all}" in
  all) bundles=deb,rpm,pacman ;;
  deb|rpm) bundles=$1 ;;
  arch|pacman) bundles=pacman ;;
  *) bundles= ;;
esac
if [[ -z $bundles || $# -gt 1 || $(uname -s) != Linux ]]; then
  echo "Usage on Linux: ./build-linux.sh [all|deb|rpm|arch]" >&2
  exit 2
fi

if [[ $bundles == *pacman* ]]; then
  if command -v makepkg >/dev/null && (( EUID != 0 )); then
    native=true
  elif command -v docker >/dev/null; then
    native=false
  else
    echo "Arch packaging requires makepkg as a non-root user or Docker." >&2
    exit 1
  fi
fi

if command -v cargo-tauri >/dev/null && cargo tauri build --help | grep -w pacman >/dev/null; then
  cli=(cargo tauri)
elif command -v npx >/dev/null; then
  cli=(npx --yes @tauri-apps/cli@2.13.1)
else
  echo 'Install Node.js with npx or run cargo install tauri-cli --version 2.13.1 --locked' >&2
  exit 1
fi

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
"${cli[@]}" build --bundles "$bundles" -- --locked

# Tauri produces a local archive and PKGBUILD. Finish the installable package here.
if [[ $bundles == *pacman* ]]; then
  cd "$CARGO_TARGET_DIR/release/bundle/pacman"
  if $native; then
    PKGDEST="$PWD" PKGEXT=.pkg.tar.zst makepkg --force --clean --noconfirm
  else
    # The binary is already built. No Arch build or runtime libraries are needed.
    docker run --rm -v "$PWD:/build" -w /build archlinux:base-devel bash -ec '
      work=$(mktemp -d)
      cp PKGBUILD ./*.tar.gz "$work/"
      chown -R nobody "$work"
      cd "$work"
      runuser -u nobody -- makepkg --nodeps --noconfirm
      install -m644 -o "$(stat -c %u /build)" -g "$(stat -c %g /build)" ./*.pkg.tar.zst /build/
    '
  fi
  ls -lh ./*.pkg.tar.zst
fi
