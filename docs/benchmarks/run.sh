#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
set -euo pipefail

kit="$(cd "$(dirname "$0")" && pwd)"
repo="$(git -C "${1:-.}" rev-parse --show-toplevel)"
rev="$(git -C "$repo" rev-parse "${2:-HEAD}^{commit}")"
out="$(mktemp -d)"
echo "Benchmark workspace: $out"
echo "Current revision: $rev"
rustc --version
cargo --version
command -v ffmpeg >/dev/null && ffmpeg -version | sed -n 1p

git init -q "$out/sources"
git -C "$out/sources" fetch --no-tags --depth=1 https://github.com/jub0t/Concat.git \
  refs/tags/v0.2.14:refs/tags/upstream-v0.2.14
git -C "$out/sources" fetch --no-tags --depth=1 https://github.com/svlktv/confastcat.git \
  refs/tags/confastcat-0.2.14.3:refs/tags/fork-0.2.14.3
test "$(git -C "$out/sources" rev-parse upstream-v0.2.14)" = ef21b1520bb72fd49f6db26191f80784f0ab491f
test "$(git -C "$out/sources" rev-parse fork-0.2.14.3)" = b6c82e0784aaa62d437e423521bcb11c99173f51

python3 "$kit/import_jobs.py" "$out" "$repo" "$rev" | tee "$out/jobs.log"

mkdir -p "$out/engine/crates/concat-host/"{src,tests}
git -C "$repo" archive "$rev" src/crates/concat-core src/crates/concat-media src/crates/concat-stretch src/Cargo.lock \
  | tar -xf - -C "$out/engine" --strip-components=1
cp "$kit/benchmark_vfr.rs" "$out/engine/crates/concat-host/tests/"
version="$(git -C "$repo" show "$rev":src/Cargo.toml | sed -n 's/^version = "\([^"]*\)"/\1/p' | sed -n 1p)"
cd "$out/engine"
cat > Cargo.toml <<MANIFEST
[workspace]
resolver = "3"
members = ["crates/*"]

[workspace.package]
version = "$version"
edition = "2024"
rust-version = "1.95"
license = "AGPL-3.0-or-later"

[workspace.dependencies]
concat-core = { path = "crates/concat-core" }
concat-media = { path = "crates/concat-media" }
concat-stretch = { path = "crates/concat-stretch" }
thiserror = "2"

[workspace.lints.rust]
missing_docs = "warn"

[profile.test]
debug = 0
incremental = false
MANIFEST
cat > crates/concat-host/Cargo.toml <<'MANIFEST'
[package]
name = "concat-host"
version.workspace = true
edition.workspace = true
rust-version.workspace = true
license.workspace = true

[dependencies]
concat-core.workspace = true
concat-media.workspace = true
log = "0.4"
MANIFEST
cat > crates/concat-host/src/lib.rs <<'RUST'
pub mod proxy;
use concat_media::{Priority, ReaderPool};
use std::sync::OnceLock;
struct Schedule(ReaderPool);
impl Schedule {
 fn pool(&self)->&ReaderPool { &self.0 }
 fn submit(&self, _:Priority, job:impl FnOnce()+Send+'static) { job(); }
}
fn scheduler()->&'static Schedule {
 static CELL:OnceLock<Schedule> = OnceLock::new();
 CELL.get_or_init(|| Schedule(ReaderPool::new(64<<20,4)))
}
RUST
# On this fixture audio stretching is not used. Make compiling its
# dependencies faster without changing stream timing behavior.
export CXXFLAGS="${CXXFLAGS:--O0}"
for tag in current upstream-v0.2.14 fork-0.2.14.3; do
 if [[ "$tag" == current ]]; then
   git -C "$repo" show "$rev":src/crates/concat-host/src/proxy.rs > crates/concat-host/src/proxy.rs
 else
   git -C "$out/sources" archive "$tag" src/crates/concat-media \
     | tar -xf - --strip-components=1
   git -C "$out/sources" show "$tag":src/crates/concat-host/src/proxy.rs > crates/concat-host/src/proxy.rs
 fi
 printf '%s  %s\n' 6608b91eeb5cdc70828bf0bd058a42e033e3f4ea2cd50169d7f968a03b0513fd \
   crates/concat-media/fixtures/vfr-still-screen.mp4 | sha256sum -c
 BENCH_TAG="$tag" cargo test -p concat-host --test benchmark_vfr -- --nocapture > "$out/vfr-$tag.log" 2>&1 || {
   tail -50 "$out/vfr-$tag.log"
   exit 1
 }
 grep -E '^META |^BENCH |^test result:' "$out/vfr-$tag.log"
done
printf 'Detailed logs in %s\n' "$out"
