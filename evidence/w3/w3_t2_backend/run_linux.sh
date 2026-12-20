#!/bin/bash
set -Eeuo pipefail
base=/home/wd/gaseq-rs-w1
out=$base/evidence-w3-t2
prefix=$base/envs/ct32-linux
export PATH="$base/.cargo/bin:$base/tools/bin:/usr/bin:/bin"
export RUSTUP_HOME="$base/.rustup" CARGO_HOME="$base/.cargo" CANTERA_PREFIX="$prefix"
export CARGO_TARGET_DIR="$out/target17"
cd "$base/repo"
profile=${1:-17}
label=${2:-qual}
exe=gaseq-qual
features=()
if [[ $profile == 20 ]]; then
    CARGO_TARGET_DIR="$out/target20"
    features=(--no-default-features --features ct32-cxx20)
    exe=gaseq-smoke
elif [[ $label == smoke ]]; then
    exe=gaseq-smoke
fi
if [[ $label == pure ]]; then
    CARGO_TARGET_DIR="$out/target-pure"
    unset CANTERA_PREFIX CONDA_PREFIX CANTERA_DATA
    exec cargo test --locked --offline -p gaseq-domain -p gaseq-app -p gaseq-view-model
fi
cargo build --locked --offline --release -p gaseq-shell --bin "$exe" "${features[@]}" > "$out/linux${profile}_${label}_build.log" 2>&1
stage="$out/stage-$profile-$label"
mkdir -p "$stage/lib"
cp "$CARGO_TARGET_DIR/release/$exe" "$stage/$exe"
readelf -d "$stage/$exe" > "$out/linux${profile}_${label}_readelf.log"
grep -F '[$ORIGIN/lib]' "$out/linux${profile}_${label}_readelf.log"
LD_LIBRARY_PATH="$prefix/lib" ldd "$stage/$exe" > "$out/linux${profile}_${label}_dev_ldd.log"
! grep -q 'not found' "$out/linux${profile}_${label}_dev_ldd.log"
stage_lib() {
    local name=$1 source=$2
    cp -L "$source" "$stage/lib/$name"
    if [[ $(patchelf --print-rpath "$stage/lib/$name") != '$ORIGIN' ]]; then
        patchelf --set-rpath '$ORIGIN' "$stage/lib/$name"
    fi
}
while read -r soname arrow path _; do
    if [[ $arrow == '=>' && $path == "$prefix/lib/"* ]]; then
        stage_lib "$soname" "$path"
    fi
done < "$out/linux${profile}_${label}_dev_ldd.log"
for name in libstdc++.so.6 libgcc_s.so.1 libblas.so.3; do
    if [[ ! -f "$stage/lib/$name" ]]; then
        stage_lib "$name" "$prefix/lib/$name"
    fi
done
env -i PATH=/usr/bin:/bin ldd "$stage/$exe" > "$out/linux${profile}_${label}_clean_ldd.log"
! grep -E 'not found|/envs/ct32-linux' "$out/linux${profile}_${label}_clean_ldd.log"
for name in libcantera.so libstdc++.so.6 libgcc_s.so.1 libblas.so.3; do
    if [[ $name == libblas.so.3 ]] && ! grep -F "=> $stage/lib/$name " "$out/linux${profile}_${label}_clean_ldd.log"; then
        # The loader may report one of the two identical OpenBLAS SONAME routes.
        test -f "$stage/lib/$name"
    else
        grep -F "=> $stage/lib/$name" "$out/linux${profile}_${label}_clean_ldd.log"
    fi
done
cd "$stage"
sha256sum "$exe" lib/* > "$out/linux${profile}_${label}_hashes.txt"
if [[ $exe == gaseq-qual ]]; then
    mkdir -p inputs
    cp "$out"/inputs/* inputs/
    [[ $(find lib -maxdepth 1 -type f | wc -l) -eq 36 ]]
fi
language=()
if [[ $label == zh ]]; then language=(LANG=zh_CN.UTF-8 LC_ALL=zh_CN.UTF-8); fi
set +e
env -i PATH=/usr/bin:/bin "${language[@]}" "./$exe" > "$out/linux${profile}_${label}.stdout" 2> "$out/linux${profile}_${label}.stderr"
rc=$?
set -e
echo "$rc" > "$out/linux${profile}_${label}.exit"
exit "$rc"