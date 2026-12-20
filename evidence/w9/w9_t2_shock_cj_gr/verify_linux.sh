#!/usr/bin/env bash
set -euo pipefail
mode=${1:-full}
[[ "$mode" == full || "$mode" == overdrive ]] || exit 2
base=/home/wd/gaseq-rs-w1
source_root=$base/tmp/source
out=$base/tmp/out
stage=$base/tmp/stage
mkdir -p "$stage/lib" "$out" "$base/tmp/build-tmp"
export PATH="$base/.cargo/bin:$base/tools/bin:/usr/bin:/bin"
export CARGO_HOME="$base/.cargo" RUSTUP_HOME="$base/.rustup" CARGO_TARGET_DIR="$base/tmp/target"
export TMPDIR="$base/tmp/build-tmp" LC_ALL=C
unset CANTERA_DATA CANTERA_PREFIX CONDA_PREFIX CONDA_DEFAULT_ENV LD_LIBRARY_PATH
cd "$source_root"
prefix=linux
if [[ "$mode" == overdrive ]]; then prefix=linux_overdrive; fi
sha256sum Cargo.toml Cargo.lock > "$out/${prefix}_root_hashes.txt"
grep -qi '^585905a499812031431087a6eba45c2c872f84dbd5e4f28f5496369e649a267d ' "$out/${prefix}_root_hashes.txt"
if [[ "$mode" == full ]]; then
    cargo +1.85.0 test --locked --offline -p gaseq-domain -p gaseq-app -p gaseq-view-model > "$out/linux_g0_pure.log" 2>&1
fi
export CANTERA_PREFIX="$base/envs/ct32-linux"
cargo +1.85.0 rustc --locked --offline --release -p gaseq-shell --bin gaseq-qual --     '-Clink-arg=-Wl,-rpath,$ORIGIN/lib' > "$out/${prefix}_build.log" 2>&1
cp "$CARGO_TARGET_DIR/release/gaseq-qual" "$stage/"
cp -a "$base/evidence-w4/stage/lib/." "$stage/lib/"
cp -a "$base/evidence-w4/stage/inputs" "$stage/"
cp /etc/os-release "$out/${prefix}_os_release"
clean=(env -i PATH=/usr/bin:/bin LANG=zh_CN.UTF-8 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1
       MKL_NUM_THREADS=1 BLIS_NUM_THREADS=1 GOTO_NUM_THREADS=1 VECLIB_MAXIMUM_THREADS=1)
test "$("${clean[@]}" locale charmap)" = UTF-8
cd "$stage"
"${clean[@]}" ldd ./gaseq-qual > "$out/${prefix}_ldd.log"
if grep -Eq 'not found|/envs/|/usr/local/' "$out/${prefix}_ldd.log"; then exit 1; fi
sha256sum gaseq-qual lib/libcantera.so.3 > "$out/${prefix}_qual_hashes.txt"
run_card_set() {
    local name=$1 rc=0
    shift
    "${clean[@]}" ./gaseq-qual "$@" > "$out/linux_$name.json" 2> "$out/linux_$name.stderr" || rc=$?
    printf '%s\n' "$rc" > "$out/linux_$name.exit"
    if [[ ! -s "$out/linux_$name.json" ]]; then
        printf 'Missing JSON from %s (exit %s)\n' "$name" "$rc" >&2
        return 1
    fi
}
if [[ "$mode" == full ]]; then
    run_card_set qual
    run_card_set def_qual --def-qual "$source_root/evidence/w9/prep/cea_ref_def" "$source_root/data/catalogs/nasa_gas_graphite_23.yaml"
fi
run_card_set overdrive --def-qual-overdrive "$source_root/evidence/w9/w9_t2_shock_cj_gr/same_data_cea" \
    "$source_root/data/catalogs/nasa_gas_graphite_23.yaml"
cd "$source_root"
sha256sum -c "$out/${prefix}_root_hashes.txt"
