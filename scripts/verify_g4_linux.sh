#!/usr/bin/env bash
set -euo pipefail
source_root=$(realpath "${1:-$(dirname "$0")/..}")
base=$(realpath "${2:-/home/wd/gaseq-rs-w1}")
out=$(realpath -m "${3:-$base/evidence-w7}")
[[ "$out/" == "$base/"* && "$out" != "$base" ]] || exit 2
source_dir="$out/build-source"
stage="$out/stage"
mkdir -p "$source_dir/crates" "$stage/lib" "$stage/inputs" "$out/tmp"
export PATH="$base/.cargo/bin:$base/tools/bin:/usr/bin:/bin"
export CARGO_HOME="$base/.cargo" RUSTUP_HOME="$base/.rustup" CARGO_TARGET_DIR="$out/target"
export TMPDIR="$out/tmp" LC_ALL=C
unset CANTERA_DATA CANTERA_PREFIX CONDA_PREFIX CONDA_DEFAULT_ENV LD_LIBRARY_PATH
locked=585905a499812031431087a6eba45c2c872f84dbd5e4f28f5496369e649a267d
test "$(sha256sum "$source_root/Cargo.lock" | cut -d' ' -f1)" = "$locked"
sha256sum "$source_root"/Cargo.{toml,lock} > "$out/linux_root_hashes.txt"
cp "$source_root"/Cargo.{toml,lock} "$source_dir/"
mkdir -p "$source_dir/evidence/w1/ref_cards"
cp -a "$source_root/data" "$source_dir/"
cp "$source_root/evidence/w1/ref_cards/C_subset_counterexamples.json" "$source_dir/evidence/w1/ref_cards/"
for crate in gaseq-app gaseq-backend-cantera gaseq-domain gaseq-shell gaseq-view-model; do
    cp -a "$source_root/crates/$crate" "$source_dir/crates/"
done
cp "$source_root/crates/gaseq-qual/qual.rs" "$source_dir/crates/gaseq-shell/src/qual.rs"
cp "$source_root/crates/gaseq-qual/leak.rs" "$source_dir/crates/gaseq-shell/src/qualification/leak.rs"
printf '\npub(super) mod leak;\n' >> "$source_dir/crates/gaseq-shell/src/qualification/mod.rs"
cd "$source_dir"
cargo +1.85.0 test --locked --offline -p gaseq-domain -p gaseq-app -p gaseq-view-model > "$out/linux_g0_pure.log" 2>&1
export CANTERA_PREFIX="$base/envs/ct32-linux"
cargo +1.85.0 rustc --locked --offline --release -p gaseq-shell --bin gaseq-qual -- \
    '-Clink-arg=-Wl,-rpath,$ORIGIN/lib' > "$out/linux_build.log" 2>&1
cp "$CARGO_TARGET_DIR/release/gaseq-qual" "$stage/"
cp -a "$base/evidence-w4/stage/lib/." "$stage/lib/"
cp "$base/evidence-w4/stage/inputs/"* "$stage/inputs/"
chmod a+x "$stage/gaseq-qual"
cd "$stage"
cp /etc/os-release "$out/linux_os_release"
dpkg-query -W -f='${Package} ${db:Status-Status} ${Version}\n' \
    libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev xvfb \
    > "$out/linux_gui_prerequisites.txt" 2>&1 || true
readelf -d gaseq-qual > "$out/linux_readelf.log"
grep -F '[$ORIGIN/lib]' "$out/linux_readelf.log"
test "$(find lib -maxdepth 1 -type f | wc -l)" -eq 36
for so in lib/*; do
    printf '%s\n' "$so"
    readelf -d "$so" | grep -F '[$ORIGIN]'
done > "$out/linux_private_runpath.log"
sha256sum gaseq-qual lib/* > "$out/linux_hashes.txt"
env -i PATH=/usr/bin:/bin ldd ./gaseq-qual > "$out/linux_ldd.log"
if grep -Eq 'not found|/envs/|/usr/local/' "$out/linux_ldd.log"; then exit 1; fi
clean=(env -i PATH=/usr/bin:/bin LANG=zh_CN.UTF-8 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1
       MKL_NUM_THREADS=1 BLIS_NUM_THREADS=1 GOTO_NUM_THREADS=1 VECLIB_MAXIMUM_THREADS=1)
test "$("${clean[@]}" locale charmap)" = UTF-8
rc=0
"${clean[@]}" ./gaseq-qual --leak-test 10000 > "$out/linux_leak_10k.json" 2> "$out/linux_leak_10k.stderr" || rc=$?
printf '%s\n' "$rc" > "$out/linux_leak_10k.exit"
rc=0
"${clean[@]}" ./gaseq-qual > "$out/linux_qual.json" 2> "$out/linux_qual.stderr" || rc=$?
printf '%s\n' "$rc" > "$out/linux_qual.exit"
sha256sum -c "$out/linux_root_hashes.txt"
test "$(cat "$out/linux_leak_10k.exit")" -eq 0
test "$rc" -eq 0
python3 -B - "$out" <<'PY'
import json, pathlib, re, sys
out = pathlib.Path(sys.argv[1])
g0 = (out / 'linux_g0_pure.log').read_text()
results = re.findall(r'test result: (\w+)\. (\d+) passed; (\d+) failed; (\d+) ignored;', g0)
if sum(int(n) for _, n, _, _ in results) != 29 or any(
    status != 'ok' or failed != '0' or ignored != '0' for status, _, failed, ignored in results
):
    raise SystemExit('G0-pure expected 29 passes')
qual = json.loads((out / 'linux_qual.json').read_text())
cards = qual['cards']
if qual['status'] != 'PASS' or qual['version'] != '3.2.0' or len(cards) != 58 or any(
    card['status'] != 'PASS' for card in cards
):
    raise SystemExit('Cantera 3.2.0 qualification expected 58 passes')
PY
