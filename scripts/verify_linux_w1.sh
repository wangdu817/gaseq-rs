#!/usr/bin/env bash
set -Eeuo pipefail
export LC_ALL=C LANG=C LANGUAGE=C

root=$(cd -- "$(dirname -- "$0")/.." && pwd -P)
cd -- "$root"
if [[ $# != 2 || $1 != /* || $2 != /* ]]; then
    echo "Usage: bash scripts/verify_linux_w1.sh /absolute/isolated-prefix /absolute/new-evidence-dir" >&2
    exit 2
fi
prefix=$1
evidence=$2
[[ $(uname -s) == Linux && $(uname -m) == x86_64 ]]
mkdir -p -- "$(dirname -- "$evidence")"
mkdir -- "$evidence"
exec > >(tee "$evidence/linux_w1.log") 2>&1
trap 'status=$?; echo "exit_code=$status"; exit "$status"' EXIT
set -x

for tool in conda cargo rustc gcc g++ readelf ldd patchelf sha256sum python3; do
    command -v "$tool"
done
unset CONDA_PREFIX CANTERA_PREFIX CANTERA_DATA LD_LIBRARY_PATH LD_PRELOAD CARGO_ENCODED_RUSTFLAGS RUSTFLAGS
export CONDA_SUBDIR=linux-64 CONDA_REGISTER_ENVS=false CONDA_NUMBER_CHANNEL_NOTICES=0
export CONDA_PKGS_DIRS="$prefix.w1-package-cache"
export CARGO_TARGET_DIR="$evidence/target"
export CC=gcc CXX=g++
uname -a
cat /etc/os-release
rustc -Vv
cargo -V
gcc --version
ldd --version
cargo fetch --locked
cargo test --locked --offline -p gaseq-domain -p gaseq-app -p gaseq-view-model

if [[ ! -e "$prefix" ]]; then
    conda create --yes --prefix "$prefix" --override-channels -c conda-forge --no-default-packages \
        'libcantera=3.2.0=h5f241fa_0' 'libcantera-devel=3.2.0=h56f8a46_0'
fi
python3 -B - "$prefix" "$CONDA_PKGS_DIRS" "$evidence" <<'PY'
import hashlib
import json
from pathlib import Path
import sys

prefix, cache, output = map(Path, sys.argv[1:])
pins = {
    'libcantera': ('h5f241fa_0', '9b810bbe82eb34f44dfa9ee58c5a7d259ba5161174d997c9ba58410f9c72885e'),
    'libcantera-devel': ('h56f8a46_0', '33b30c9116524bf756e2196337065debbdd59f0d0036c86da3f604fb756a5cae'),
}
packages, found = [], set()
for path in sorted((prefix / 'conda-meta').glob('*.json')):
    data = json.loads(path.read_text())
    archive = cache / data['fn']
    sha = hashlib.sha256()
    with archive.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            sha.update(block)
    actual = sha.hexdigest()
    if actual != data['sha256'] or data['url'] != f"https://conda.anaconda.org/conda-forge/{data['subdir']}/{data['fn']}":
        raise SystemExit(f'Archive identity mismatch: {archive}')
    if data['name'] in pins:
        found.add(data['name'])
        build, expected_hash = pins[data['name']]
        if (data['version'], data['subdir'], data['build'], actual) != ('3.2.0', 'linux-64', build, expected_hash):
            raise SystemExit(f'Locked build mismatch: {archive}')
    packages.append({key: data.get(key) for key in (
        'name', 'version', 'build', 'subdir', 'url', 'sha256', 'license', 'depends')})
if found != pins.keys():
    raise SystemExit('Missing Cantera pins')
(output / 'conda_manifest.json').write_text(json.dumps(packages, indent=2) + '\n')
PY

export CANTERA_PREFIX
CANTERA_PREFIX=$(realpath -- "$prefix")
sdk_so="$CANTERA_PREFIX/lib/libcantera.so"
readelf -h -d --version-info "$sdk_so" > "$evidence/cantera_readelf.txt"
sha256sum "$root/Cargo.lock" "$CANTERA_PREFIX/include/cantera/base/config.h" "$sdk_so" > "$evidence/sdk_hashes.txt"
cargo build --locked --offline -p gaseq-shell --bin gaseq-smoke
cargo build --locked --offline -p gaseq-shell --bin gaseq-smoke --release

exe="$CARGO_TARGET_DIR/release/gaseq-smoke"
readelf -h -d --version-info "$exe" > "$evidence/release_readelf.txt"
grep -E 'Machine:.*X86-64' "$evidence/release_readelf.txt"
grep -E '\(NEEDED\).*Shared library: \[libcantera\.so([.0-9]+)?\]' "$evidence/release_readelf.txt"
grep -F '(RUNPATH)' "$evidence/release_readelf.txt" | grep -F '[$ORIGIN/lib]'
if grep -F '(RPATH)' "$evidence/release_readelf.txt"; then
    echo 'Unexpected DT_RPATH on release executable' >&2
    exit 1
fi
stage="$evidence/staging"
mkdir -p -- "$stage/lib" "$evidence/private_elf"
cp -- "$exe" "$stage/gaseq-smoke"
sha256sum "$exe" "$CARGO_TARGET_DIR/debug/gaseq-smoke" "$stage/gaseq-smoke" > "$evidence/exe_hashes.txt"

stage_private_so() {
    local soname=$1
    local src=$2
    [[ $soname =~ ^[a-zA-Z0-9_.+-]+$ ]]
    local dest="$stage/lib/$soname"
    [[ ! -e "$dest" ]]
    sha256sum "$src" >> "$evidence/private_elf_original_hashes.txt"
    cp -L -- "$src" "$dest"
    if [[ $(patchelf --print-rpath "$dest") != '$ORIGIN' ]]; then
        patchelf --set-rpath '$ORIGIN' "$dest"
    fi
    readelf -h -d --version-info "$dest" > "$evidence/private_elf/$soname.txt"
    grep -F '(RUNPATH)' "$evidence/private_elf/$soname.txt" | grep -F '[$ORIGIN]'
    sha256sum "$dest" >> "$evidence/private_elf_staged_hashes.txt"
}

# SDK paths are used only for discovering the trusted ELF closure.
LD_LIBRARY_PATH="$CANTERA_PREFIX/lib" ldd "$exe" > "$evidence/development_ldd.txt"
if grep -F 'not found' "$evidence/development_ldd.txt"; then exit 1; fi
while read -r soname arrow path _; do
    [[ $arrow == '=>' ]] || continue
    case "$soname" in
        libc.so.*|libdl.so.*|libm.so.*|libpthread.so.*|librt.so.*|libresolv.so.*|libutil.so.*)
            continue ;;
    esac
    case "$path" in
        "$CANTERA_PREFIX"/lib/*) ;;
        /lib/*|/lib64/*|/usr/lib/*|/usr/lib64/*) continue ;;
        *) echo "Untrusted library resolution: $path" >&2; exit 1 ;;
    esac
    stage_private_so "$soname" "$path"
done < "$evidence/development_ldd.txt"
# ldd deduplicates symlink aliases (e.g. libblas.so.3 -> libopenblasp-r0.3.34.so
# sharing the same inode as liblapack.so.3), so ensure required conda runtime
# libraries are always staged from $CANTERA_PREFIX/lib/.
for req in libstdc++.so.6 libgcc_s.so.1 libblas.so.3; do
    if [[ ! -e "$stage/lib/$req" ]]; then
        if [[ ! -e "$CANTERA_PREFIX/lib/$req" ]]; then
            echo "Required private library missing in CANTERA_PREFIX/lib: $req" >&2
            exit 1
        fi
        stage_private_so "$req" "$CANTERA_PREFIX/lib/$req"
    fi
done
compgen -G "$stage/lib/libcantera.so*" > /dev/null
for req in libstdc++.so.6 libgcc_s.so.1 libblas.so.3; do
    [[ -f "$stage/lib/$req" ]]
done

prefix_real=$CANTERA_PREFIX
unset CANTERA_PREFIX CONDA_PREFIX CANTERA_DATA LD_LIBRARY_PATH LD_PRELOAD
loader_path=/usr/bin:/bin
env -i PATH="$loader_path" /usr/bin/ldd "$stage/gaseq-smoke" > "$evidence/staged_ldd.txt"
if grep -F 'not found' "$evidence/staged_ldd.txt"; then exit 1; fi
if grep -F "$prefix/" "$evidence/staged_ldd.txt"; then exit 1; fi
if grep -F "$prefix_real/" "$evidence/staged_ldd.txt"; then exit 1; fi
grep -F "=> $stage/lib/libcantera.so" "$evidence/staged_ldd.txt"
for req in libstdc++.so.6 libgcc_s.so.1 libblas.so.3; do
    grep -F "=> $stage/lib/$req " "$evidence/staged_ldd.txt"
done
if grep -F '/lib/x86_64-linux-gnu/libblas.so.3' "$evidence/staged_ldd.txt"; then
    echo 'Unexpected system libblas.so.3 resolution' >&2
    exit 1
fi
if grep -F '/lib/x86_64-linux-gnu/libstdc++.so.6' "$evidence/staged_ldd.txt"; then
    echo 'Unexpected system libstdc++.so.6 resolution' >&2
    exit 1
fi
set +x +e
(cd -- "$stage" && env -i PATH="$loader_path" ./gaseq-smoke) \
    > "$evidence/offline_smoke.stdout.json" 2> "$evidence/offline_smoke.stderr.log"
smoke_code=$?
set -e -x
echo "$smoke_code" > "$evidence/offline_smoke.exit"
[[ $smoke_code == 0 && ! -s "$evidence/offline_smoke.stderr.log" ]]
python3 -B - "$evidence/offline_smoke.stdout.json" <<'PY'
import json
from pathlib import Path
import sys

result = json.loads(Path(sys.argv[1]).read_text())
if not (result['status'] == 'pass' and result['cantera']['version'] == '3.2.0'
        and result['invalid_phase']['kind'] == 'InvalidInput'
        and result['invalid_feed']['kind'] == 'InvalidInput'
        and result['invalid_bridge_input']['kind'] == 'InvalidInput'
        and result['create_destroy_cycles'] == 100):
    raise SystemExit('Smoke assertions missing or failed')
print('Linux smoke passed; independently review ABI, runtime Git identity, licences and the target VM baseline.')
PY
