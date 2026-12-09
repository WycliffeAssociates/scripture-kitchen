#!/usr/bin/env bash
# Builds the aligner job's image (JOB.md). The build context is a staged copy
# of the three crates pairing-pack-build needs (mise, pairing-pack,
# pairing-pack/gen) at their workspace paths, the workspace's root Cargo.toml
# with only those members, and this directory: the whole checkout (corpora,
# target/) is too big to send to docker.
#
#   word_aligner/build-image.sh [tag]       default tag: pairing-aligner-job
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TAG=${1:-pairing-aligner-job}
CTX=$(mktemp -d)
trap 'rm -rf "$CTX"' EXIT

mkdir -p "$CTX/pairing-pack"
cp -r "$ROOT/mise" "$CTX/"
cp -r "$ROOT/pairing-pack/src" "$ROOT/pairing-pack/gen" "$ROOT/pairing-pack/Cargo.toml" "$CTX/pairing-pack/"
cp -r "$ROOT/word_aligner" "$CTX/"
cp "$ROOT/Cargo.lock" "$ROOT/rust-toolchain.toml" "$ROOT/clippy.toml" "$CTX/"
awk 'BEGIN { skip = 0 }
     /^members = \[/ { print "members = [\"mise\", \"pairing-pack\", \"pairing-pack/gen\"]"; skip = 1; next }
     skip && /^\]/ { skip = 0; next }
     !skip' "$ROOT/Cargo.toml" > "$CTX/Cargo.toml"
sha=$(git -C "$ROOT" rev-parse --short HEAD 2>/dev/null || echo unknown)
docker build -f "$CTX/word_aligner/Dockerfile" -t "$TAG" --build-arg GIT_SHA="$sha" "$CTX"
echo "built $TAG"
