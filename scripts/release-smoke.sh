#!/usr/bin/env bash
# Smoke test of a release package (scripts/release.sh): unpacks it away from the checkout
# and checks, runs and builds one program with the packaged lust alone. A package whose
# tcc cannot find its headers, or whose std sources are missing, fails here and is not
# published (.github/workflows/release.yml).
#   scripts/release-smoke.sh dist/lust-<version>-<platform>.tar.gz
set -euo pipefail
pkg=${1:?usage: release-smoke.sh <package.tar.gz>}
pkg=$(cd "$(dirname "$pkg")" && pwd)/$(basename "$pkg")
interface_out=$pkg.interface.json
if command -v sha256sum >/dev/null 2>&1; then
  (cd "$(dirname "$pkg")" && sha256sum -c "$(basename "$pkg").sha256")
else
  (cd "$(dirname "$pkg")" && shasum -a 256 -c "$(basename "$pkg").sha256")
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tar xzf "$pkg" -C "$work"
root=$work/$(basename "$pkg" .tar.gz)
lust=$root/bin/lust
[ -x "$lust" ] || { echo "release-smoke: no bin/lust in $pkg" >&2; exit 1; }
# Nothing of the checkout or of a dev build may help the packaged binaries.
unset LUST_TCC_HOME LUST_STD_SRC
export LUST_NO_DAEMON=1 LUST_CACHE_DIR=$work/cache
mkdir "$work/try"
cd "$work/try"
cat > hello.rs <<'RS'
use std::collections::BTreeMap;
fn main() {
    let v: Vec<u32> = (1..=4).collect();
    let mut m = BTreeMap::new();
    m.insert("sum", v.iter().sum::<u32>());
    println!("hello {:?}", m);
}
RS
want='hello {"sum": 10}'
"$lust" --version
"$lust" capabilities --json > capabilities.json
python3 -c 'import json,sys; json.dump(json.load(open("capabilities.json"))["interface"], open(sys.argv[1], "w"), sort_keys=True)' "$interface_out"
if [ "$(uname -s)" = Darwin ]; then
  arch=$(uname -m)
  for binary in "$lust" "$root/bin/lust-core" "$root/lib/lust/tcc/bin/tcc"; do
    file "$binary" | grep -q "Mach-O.*$arch" || { echo "release-smoke: wrong architecture: $binary" >&2; exit 1; }
  done
fi
"$lust" check hello.rs
got=$("$lust" run hello.rs)
[ "$got" = "$want" ] || { echo "release-smoke: lust run printed: $got" >&2; exit 1; }
"$lust" build hello.rs -o hello
got=$(./hello)
[ "$got" = "$want" ] || { echo "release-smoke: the built program printed: $got" >&2; exit 1; }
# Compile with the package's sandbox and compare floating-point bytes with
# rustc on the same architecture (the recipe runtime uses these operations).
cat > trig.rs <<'RS'
fn main() {
    for x in [-1.25f64, -0.5, 0.0, 0.125, 0.75, 1.5] {
        println!("{} {} {}", x.sin().to_bits(), x.cos().to_bits(), x.tan().to_bits());
    }
}
RS
rustc --edition=2024 trig.rs -o trig-oracle
"$lust" build --sandbox trig.rs -o trig
if [ "$(uname -s)" = Darwin ]; then
  file ./trig | grep -q "Mach-O.*$(uname -m)"
fi
./trig-oracle > oracle.out
./trig > lust.out
cmp oracle.out lust.out
echo "release-smoke: $(basename "$pkg") ok"
