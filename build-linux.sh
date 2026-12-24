#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

case "${1:-all}" in
  all) bundles=(deb rpm archlinux) ;;
  deb|rpm) bundles=("$1") ;;
  arch|pacman) bundles=(archlinux) ;;
  *) bundles=() ;;
esac
if (( ${#bundles[@]} == 0 || $# > 1 )) || [[ $(uname -s) != Linux ]]; then
  echo "Usage on Linux: ./build-linux.sh [all|deb|rpm|arch]" >&2
  exit 2
fi

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
nfpm=$(command -v nfpm || true)
if [[ -z $nfpm ]]; then
  if ! command -v go >/dev/null; then
    echo "Install nFPM 2.43.4 or Go to build Linux packages." >&2
    exit 1
  fi
  tools=$(realpath -m "$CARGO_TARGET_DIR/tools")
  GOBIN="$tools" go install github.com/goreleaser/nfpm/v2/cmd/nfpm@v2.43.4
  nfpm="$tools/nfpm"
fi

case $(uname -m) in
  x86_64) export PACKAGE_ARCH=amd64 ;;
  aarch64) export PACKAGE_ARCH=arm64 ;;
  *) echo "Unsupported architecture: $(uname -m)" >&2; exit 1 ;;
esac
PACKAGE_VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
export PACKAGE_VERSION
cargo build --release --locked
export APP_BINARY="$CARGO_TARGET_DIR/release/codex-session-extraction"
for format in "${bundles[@]}"; do
  output="$CARGO_TARGET_DIR/release/bundle/${format/archlinux/pacman}"
  mkdir -p "$output"
  "$nfpm" package -f packaging/nfpm.yaml -p "$format" -t "$output/"
done
