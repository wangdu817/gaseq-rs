set -eu
base=/home/wd/gaseq-rs-w1
cd "$base/repo"
export PATH="$base/.cargo/bin:$base/tools/bin:/usr/bin:/bin" RUSTUP_HOME="$base/.rustup" CARGO_HOME="$base/.cargo"
export CARGO_TARGET_DIR="$base/evidence-w3-t2/target17" CANTERA_PREFIX="$base/envs/ct32-linux"
export TMPDIR="$base/tmp"
unset CONDA_PREFIX CANTERA_DATA
out="$base/evidence-w4"
cargo build --locked --offline --release -p gaseq-shell > "$out/linux_build.log" 2>&1
cd "$out/stage"
cp -p "$CARGO_TARGET_DIR/release/gaseq-qual" "$CARGO_TARGET_DIR/release/gaseq-smoke" .
set +e
env -i PATH=/usr/bin:/bin ldd ./gaseq-qual > ../linux_ldd.log
sha256sum gaseq-qual gaseq-smoke lib/libcantera.so.3 > ../linux_hashes.txt
rustc --version > ../linux_rustc.txt
cat /etc/os-release > ../linux_platform.txt
env -i PATH=/usr/bin:/bin OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 MKL_NUM_THREADS=1 BLIS_NUM_THREADS=1 GOTO_NUM_THREADS=1 VECLIB_MAXIMUM_THREADS=1 ./gaseq-qual inputs ../linux_cards.jsonl > ../linux_qual.json 2> ../linux_qual.stderr
qual_rc=$?
echo "$qual_rc" > ../linux_qual.exit
env -i PATH=/usr/bin:/bin ./gaseq-smoke > ../linux_smoke.json 2> ../linux_smoke.stderr
smoke_rc=$?
echo "$smoke_rc" > ../linux_smoke.exit
test "$qual_rc" -eq 0 && test "$smoke_rc" -eq 0 && ! grep -qE "not found|/envs/ct32-linux" ../linux_ldd.log
