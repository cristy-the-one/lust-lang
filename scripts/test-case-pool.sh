#!/usr/bin/env bash
set -euo pipefail
# A long-running case must drain earlier workers and finish before later ones start.
# These synthetic cases observe scheduler behavior; no compiler or timeout is mocked.
repo=$(cd "$(dirname "$0")/.." && pwd)
source_file=$repo/scripts/case-pool.sh
probe=$(mktemp -d)
trap 'rm -rf "$probe"' EXIT
root=$probe/fixtures
work=$probe/work
mkdir -p "$root/tests/pass" "$work"
for n in a b d; do printf '// ordinary\n' >"$root/tests/pass/$n.rs"; done
printf '// run-serial\r\n' >"$root/tests/pass/c.rs"
filter=""
DIFFTEST_JOBS=2 DIFFTEST_RUSTC_CACHE=off RUN_TIMEOUT=10
source "$source_file"
check_case() {
  local name=$1
  printf '%s start\n' "$name" >>"$probe/events"
  case "$name" in
    a) sleep .1; touch "$probe/a.done" ;;
    b) sleep .8; touch "$probe/b.done" ;;
    c)
      if [ ! -f "$probe/a.done" ] || [ ! -f "$probe/b.done" ]; then report bad "$name" 'earlier parallel work is still active'; return; fi
      sleep .1
      touch "$probe/c.done"
      ;;
    d) if [ ! -f "$probe/c.done" ]; then report bad "$name" 'serial work is still active'; return; fi ;;
  esac
  printf '%s end\n' "$name" >>"$probe/events"
  report ok "$name"
}
run_all check_case "$root/tests/pass/a.rs" "$root/tests/pass/b.rs" "$root/tests/pass/c.rs" "$root/tests/pass/d.rs"
echo "case-pool: $pass passed, $fail failed (parallel drain, exclusive case, CRLF marker, unchanged 10s bound)"
[ "$pass" -eq 4 ] && [ "$fail" -eq 0 ] && [ "$seen" -eq 4 ] && [ "$matched" -eq 4 ] && [ "$run_timeout" = 10 ]
