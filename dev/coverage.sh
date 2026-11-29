#!/usr/bin/env bash
# Measure line coverage of the whole test suite with cargo-tarpaulin, and print each file's covered and total lines with the overall percentage.
#
#   dev/coverage.sh
#
# The configuration is tarpaulin.toml, and the report goes to target/coverage/tarpaulin-report.json. The run takes a lock on the cargo cache folder, so only one coverage run happens on the machine at a time. CI runs no coverage, because the test job already runs close to the runner's disk limit and tarpaulin rebuilds every test binary with full debug information.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

# cargo install puts cargo-tarpaulin here, and it is not on PATH by default.
export PATH="$HOME/.cargo/bin:$PATH"

command -v cargo-tarpaulin >/dev/null || {
  echo "cargo-tarpaulin is not installed: run cargo install cargo-tarpaulin" >&2
  exit 1
}
command -v jq >/dev/null || {
  echo "jq is not installed: the per-file summary needs it" >&2
  exit 1
}

mkdir -p "$HOME/.cache"
cargo_lock="$HOME/.cache/flywheel-cargo.lock"

# Tarpaulin runs the test binaries itself, so the runner in .cargo/config.toml does not apply to it. Give the run the same temporary data, cache and config folders and dead session bus that dev/test-run.sh gives each test binary, so tests never touch the developer's folders or keyring. crates/flywheel-core/tests/isolation.rs fails if these are wrong.
scratch=$(mktemp -d)
status=0
flock "$cargo_lock" env \
  XDG_DATA_HOME="$scratch/data" \
  XDG_CACHE_HOME="$scratch/cache" \
  XDG_CONFIG_HOME="$scratch/config" \
  DBUS_SESSION_BUS_ADDRESS="unix:path=$scratch/no-bus" \
  cargo tarpaulin || status=$?
rm -rf "$scratch"

report=target/coverage/tarpaulin-report.json
if [ "$status" = 0 ] && [ -f "$report" ]; then
  # Tarpaulin also counts the lines of the test files themselves, which are about three quarters of what it reports, so the library (the src folders of the three crates) is listed and totalled apart from them. The library total is the number that coverage-ratchet.txt holds. The example under crates/flywheel/examples is in neither.
  #
  # Two files are left out of the library total and listed on their own, because they only talk to the real system and no test can reach them: the BlueZ client and the idle inhibit (ADR 0003 has them checked by hand). They stay in the report so their size stays in view. Only a whole file belongs here. System-bound code inside a file that also holds testable code stays in the total as a gap.
  jq -r '
    def path: .path | join("/") | sub("^.*/crates/"; "crates/");
    def pct($c; $t): if $t == 0 then 100 else ($c * 10000 / $t | round / 100) end;
    def total($label; $files):
      "\($label): \($files | map(.covered) | add) of \($files | map(.coverable) | add) lines, \(pct($files | map(.covered) | add; $files | map(.coverable) | add))%";
    def row: "\(path)\t\(.covered)\t\(.coverable)\t\(pct(.covered; .coverable))";
    def hardware: ["crates/flywheel-trainer/src/bluez.rs", "crates/flywheel/src/screen_keeper.rs"];
    def bound: path as $p | hardware | any(. == $p);
    [.files[] | select(path | test("^crates/[^/]+/src/"))] as $source
    | [$source[] | select(bound | not)] as $library
    | [$source[] | select(bound)] as $hardware
    | [.files[] | select(path | test("^crates/[^/]+/tests/"))] as $tests
    | ($library | sort_by(path)[] | row)
    , total("library"; $library)
    , (if ($hardware | length) > 0 then "hardware-bound, left out of the library total:", ($hardware | sort_by(path)[] | row) else empty end)
    , total("test files"; $tests)
  ' "$report" | awk -F'\t' 'NF == 4 { printf "%-52s %5d / %5d  %6.2f%%\n", $1, $2, $3, $4; next } { print }'
fi
exit "$status"
