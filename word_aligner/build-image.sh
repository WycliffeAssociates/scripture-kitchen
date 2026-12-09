#!/usr/bin/env bash
# Builds the aligner job's image (JOB.md). The build context is a staged copy
# of the crates pairing-pack-build needs (mise, canon, recipe, pairing-pack,
# pairing-pack/gen) at their workspace paths, the workspace's root Cargo.toml
# with only those members, the recipe packs (target/recipe/{nt,ot}.recipe,
# which a pack's MACULA source ids are checked against), and this directory:
# the whole checkout (corpora, target/) is too big to send to docker.
#
#   word_aligner/build-image.sh [tag]       default tag: pairing-aligner-job
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TAG=${1:-pairing-aligner-job}
CTX=$(mktemp -d)
trap 'rm -rf "$CTX"' EXIT

for p in nt ot; do
  [ -s "$ROOT/target/recipe/$p.recipe" ] || {
    echo "target/recipe/$p.recipe is missing: bash recipe/gen/fetch.sh && cargo run --release -p recipe-gen -- packs target/recipe-src target/recipe" >&2
    exit 1
  }
done
mkdir -p "$CTX/pairing-pack" "$CTX/canon" "$CTX/recipe" "$CTX/recipe-packs"
cp -r "$ROOT/mise" "$CTX/"
cp -r "$ROOT/canon/src" "$ROOT/canon/Cargo.toml" "$CTX/canon/"
cp -r "$ROOT/recipe/src" "$ROOT/recipe/Cargo.toml" "$CTX/recipe/"
cp "$ROOT/target/recipe/nt.recipe" "$ROOT/target/recipe/ot.recipe" "$CTX/recipe-packs/"
cp -r "$ROOT/pairing-pack/src" "$ROOT/pairing-pack/gen" "$ROOT/pairing-pack/Cargo.toml" "$CTX/pairing-pack/"
cp -r "$ROOT/word_aligner" "$CTX/"
cp "$ROOT/Cargo.lock" "$ROOT/rust-toolchain.toml" "$ROOT/clippy.toml" "$CTX/"
awk 'BEGIN { skip = 0 }
     /^members = \[/ { print "members = [\"mise\", \"canon\", \"recipe\", \"pairing-pack\", \"pairing-pack/gen\"]"; skip = 1; next }
     skip && /^\]/ { skip = 0; next }
     !skip' "$ROOT/Cargo.toml" > "$CTX/Cargo.toml"
sha=$(git -C "$ROOT" rev-parse --short HEAD 2>/dev/null || echo unknown)
docker build -f "$CTX/word_aligner/Dockerfile" -t "$TAG" --build-arg GIT_SHA="$sha" "$CTX"
echo "built $TAG"
