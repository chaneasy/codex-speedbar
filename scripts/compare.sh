#!/bin/bash
# Compare a new Rust run with the archived 0.2.1 measurements.
set -eo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=13.0
mkdir -p target
out=$(mktemp -d "$PWD/target/comparison.XXXXXXXX")
echo "Results in $out"
work=$(mktemp -d)
trap 'rm -r "$work"' EXIT
baseline=docs/benchmarks/0.3.0-darwin-arm64
cp "$baseline/go.txt" "$baseline/go-macos.txt" "$out/"
cargo test --locked --test parity
if [[ -z "$RUST_BIN" ]]; then
  cargo build --locked --release
  RUST_BIN="$PWD/target/release/speedbar"
fi
{
  echo "Go measurements from $baseline (archived, not rerun)"
  sw_vers; sysctl -n machdep.cpu.brand_string; rustc --version
  "$RUST_BIN" --version
  shasum -a 256 "$RUST_BIN" | cut -d' ' -f1
} > "$out/environment.txt"
# Check that each release rendering is a valid PNG. The original comparison
# with 0.2.1 is archived separately in the report.
while read -r status command args; do
  [[ "$status" == PASS && "$command" == --self-test ]]
  read -r -a flags <<< "$args"
  "$RUST_BIN" --self-test "${flags[@]}" > "$work/rust.png"
  file -b "$work/rust.png" | grep -q '^PNG image data'
  echo "PASS --self-test $args" | sed 's/ *$//' >> "$out/ui.txt"
done < "$baseline/ui.txt"
clang -O2 -framework Cocoa -framework QuartzCore -framework CoreGraphics -framework ColorSync scripts/bench-macos.m -o "$work/probe"
"$work/probe" "$RUST_BIN" | tee "$out/rust-macos.txt"
cargo bench --locked --bench baseline > "$out/rust.txt"
cargo test --locked --release --test allocations -- --ignored --nocapture | grep '^Alloc/' > "$out/allocations.txt"
python3 scripts/summarize.py "$out" --svg
