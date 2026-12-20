"""Build deterministic SPDX 2.3 and notices from two lockfiles and actual staging evidence."""
import collections
import hashlib
import io
import json
from pathlib import Path
import re
import tarfile
import tomllib
from urllib.parse import quote

ROOT = Path(__file__).resolve().parents[2]
W7 = ROOT / 'evidence/w7'
CACHE = ROOT / '.local/conda-pkgs'
SDK = ROOT.parent / 'envs/ct32-win'
STAGE = ROOT / 'evidence/w5/portable_stage'
CARGOS = [ROOT / p for p in ('.local/cargo', 'spikes/w2_ui/cache/cargo', 'spikes/w2_ui/cache/gpui-cargo')]
LOCKS = ('Cargo.lock', 'apps/gaseq-desktop/Cargo.lock')
MSVC = 'https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files'
GCC = 'GPL-3.0-only WITH GCC-exception-3.1'
LGPL = 'LGPL-2.1-or-later'
GCC_LIBRARIES = {'libstdc++.so.6', 'libgcc_s.so.1', 'libgomp.so.1', 'libgfortran.so.5', 'libquadmath.so.0'}
GCC_TEXTS = {'COPYING3': 'GPL-3.0-only', 'COPYING.RUNTIME': 'GCC-exception-3.1'}
UNKNOWN = 'NOASSERTION'
license_blocks = {}
extracted = {}
packages = []
rows = collections.defaultdict(list)


def read_json(path):
    return json.loads(path.read_text(encoding='utf-8-sig'))


def sha(data):
    return hashlib.sha256(data).hexdigest()


def checksum(path):
    return sha(path.read_bytes())


def retain_text(label, data):
    key = sha(data)
    entry = license_blocks.setdefault(key, {'labels': set(), 'data': data})
    entry['labels'].add(label)
    return key


def add(kind, name, version, declared, digest=None, url=UNKNOWN, source='', texts=(), label=None):
    identity = sha(f'{kind}/{name}/{version}'.encode())[:20]
    package = {
        'name': name, 'SPDXID': f'SPDXRef-{kind}-{identity}', 'versionInfo': version,
        'downloadLocation': url, 'filesAnalyzed': False, 'licenseDeclared': declared,
        'licenseConcluded': UNKNOWN, 'copyrightText': UNKNOWN, 'sourceInfo': source,
        'primaryPackagePurpose': 'OTHER' if kind == 'Catalog' else 'LIBRARY',
    }
    if digest:
        package['checksums'] = [{'algorithm': 'SHA256', 'checksumValue': digest}]
    packages.append(package)
    rows[kind].append((name, version, label or declared, digest or '—', source, texts))


def archive(row):
    base = f"{row['name']}-{row['version']}.crate"
    paths = [W7 / '_crate_cache' / base]
    paths.extend(p for r in CARGOS for p in r.glob(f'registry/cache/*/{base}'))
    for file in paths:
        if file.is_file():
            data = file.read_bytes()
            if sha(data) == row['checksum']:
                return data
    return None


def notice_file(path):
    name = Path(path).name.lower()
    return name.startswith(('license', 'licence', 'copying', 'copyright', 'notice', 'unlicense'))


def cargo():
    unique = {}
    for lock in LOCKS:
        for row in tomllib.loads((ROOT / lock).read_text(encoding='utf-8'))['package']:
            key = row['name'], row['version'], row.get('source')
            previous, locks = unique.setdefault(key, (row, []))
            if previous.get('checksum') != row.get('checksum'):
                raise ValueError(f'Lock conflict for {key}')
            locks.append(lock)
    missing = []
    for name, version, source in sorted(unique, key=lambda key: (key[0], key[1], key[2] or '')):
        row, locks = unique[name, version, source]
        provenance = ', '.join(locks)
        digest = row.get('checksum')
        url = UNKNOWN
        text_keys = []
        declared = UNKNOWN
        label = None
        if not source:
            manifest = ROOT / ('apps' if name == 'gaseq-desktop' else 'crates') / name / 'Cargo.toml'
            m = tomllib.loads(manifest.read_text(encoding='utf-8'))['package']
            declared = m['license'] if isinstance(m['license'], str) else tomllib.loads(
                (ROOT / 'Cargo.toml').read_text(encoding='utf-8'))['workspace']['package']['license']
            text_keys.append(retain_text('Gas Core MVP LICENSE', (ROOT / 'LICENSE').read_bytes()))
            provenance += f'; {manifest.relative_to(ROOT).as_posix()}'
        else:
            url = f'https://static.crates.io/crates/{quote(name)}/{quote(name)}-{quote(version)}.crate'
            data = archive(row)
            if data is None:
                missing.append(f'{name} {version}')
                provenance += '; archive unavailable'
            else:
                with tarfile.open(fileobj=io.BytesIO(data), mode='r:gz') as tar:
                    base = f'{name}-{version}/'
                    meta = tomllib.loads(tar.extractfile(base + 'Cargo.toml').read().decode())['package']
                    explicit = meta.get('license-file')
                    raw = meta.get('license')
                    if raw:
                        declared = re.sub(r'\s*/\s*', ' OR ', raw)
                    if explicit:
                        label = (raw + ' + ' if raw else '') + f'license-file {explicit}'
                        member_name = base + str(Path(explicit).as_posix()).removeprefix('./')
                        content = tar.extractfile(member_name).read()
                        key = retain_text(f'{name} {version} / {explicit}', content)
                        text_keys.append(key)
                        if not raw:
                            declared = f'LicenseRef-Cargo-{key[:20]}'
                            extracted[declared] = {
                                'licenseId': declared, 'name': f'Cargo license file ({explicit})',
                                'extractedText': content.decode('utf-8', errors='replace'),
                            }
                    for member in tar.getmembers():
                        suffix = member.name.removeprefix(base)
                        if member.isfile() and '/' not in suffix and notice_file(suffix):
                            text_keys.append(retain_text(f'{name} {version} / {suffix}',
                                                         tar.extractfile(member).read()))
                provenance += '; checksum-verified Cargo.toml'
        add('Rust', name, version, declared, digest, url, provenance, sorted(set(text_keys)), label)
    return missing


def conda_cache_texts(meta):
    directory = CACHE / meta['fn'].removesuffix('.conda').removesuffix('.tar.bz2') / 'info/licenses'
    return {p.relative_to(directory).as_posix(): p.read_bytes()
            for p in sorted(directory.rglob('*')) if p.is_file() and p.suffix.lower() != '.docx'}


def normalized_lic(meta, texts):
    value = meta.get('license', UNKNOWN)
    if value.startswith('LicenseRef-'):
        plain = [content for key, content in texts.items() if Path(key).suffix.lower() != '.rtf']
        if not plain:
            return UNKNOWN
        extracted[value] = {
            'licenseId': value, 'name': value.removeprefix('LicenseRef-'),
            'extractedText': '\n\n'.join(v.decode('utf-8-sig', errors='replace') for v in plain),
        }
    return value


def windows():
    dlls = sorted(STAGE.glob('*.dll'), key=lambda p: p.name.lower())
    if len(dlls) != 36:
        raise ValueError(f'Windows inventory is {len(dlls)} DLLs')
    metadata = [read_json(p) for p in sorted((SDK / 'conda-meta').glob('*.json'))]
    for p in dlls:
        same = [f for f in (SDK / 'Library/bin').glob(p.name) if f.is_file() and checksum(p) == checksum(f)]
        if len(same) != 1:
            raise ValueError(f'Cannot bind Windows payload to SDK bytes: {p.name}')
        path = same[0].relative_to(SDK).as_posix()
        owners = [m for m in metadata if path.lower() in [f.lower() for f in m['files']]]
        if len(owners) != 1:
            raise ValueError(f'Ambiguous Conda owner {p.name}: {[m["name"] for m in owners]}')
        meta = owners[0]
        texts = conda_cache_texts(meta)
        declared = normalized_lic(meta, texts)
        provenance = f"{meta['name']} {meta['version']} {meta['build']}; {path}"
        if meta['name'] in ('vc14_runtime', 'ucrt'):
            provenance += '; Microsoft app-local redistributable, see VC/UCRT section'
        raw = meta.get('license', UNKNOWN)
        label = raw if raw != declared else None
        text_keys = [retain_text(f"win-64 {meta['fn']} / {n}", content) for n, content in texts.items()]
        add('WindowsDll', p.name, meta['version'], declared, checksum(p), meta['url'], provenance, text_keys, label)


def linux():
    metas = {m['name']: m for m in read_json(W7 / '_vm_meta.json')}
    baseline = ROOT / 'evidence/w1/linux_vm_fix'
    table = (baseline / 'linux_license_addendum.md').read_text(encoding='utf-8')
    expected = {Path(p).name: h for h, p in (l.split(maxsplit=1) for l in
                (baseline / 'private_elf_staged_hashes.txt').read_text().splitlines())}
    actual = {}
    if (W7 / 'linux_hashes.txt').exists():
        actual = {Path(p).name: h for h, p in (l.split(maxsplit=1) for l in
                  (W7 / 'linux_hashes.txt').read_text().splitlines()) if p.startswith('lib/')}
        if set(expected) != set(actual):
            raise ValueError('Linux file names differ from W1 inventory')
    mapping = re.findall(r'^\| \d+ \| \x60([^\x60]+)\x60 \| \x60([^\x60]+)\x60[^\n]*\| \x60([^\x60]+)\x60 \|$', table, re.M)
    if len(mapping) != 36 or set(expected) != {name for name, _, _ in mapping}:
        raise ValueError('Linux license rows differ from staged names')
    if {name for name, _, lic in mapping if lic == GCC} != GCC_LIBRARIES:
        raise ValueError('Linux GCC runtime set differs')
    for name, package, declared in sorted(mapping):
        meta = metas[package]
        if meta['license'] != declared:
            raise ValueError(f'VM conda-meta / W1 license conflict: {name}')
        version = meta['version']
        owner_names = {m['name'] for m in metas.values() if 'lib/' + name in m['files']}
        alias = "lib/libgomp.so.1.0.0" if name == "libgomp.so.1" else None
        if package not in owner_names and not (alias in meta["files"] and "_openmp_mutex" in owner_names):
            raise ValueError(f'VM path owner differs from the W1 record for {name}: {owner_names}')
        texts = {n: s.encode() for n, s in meta['texts'].items()}
        upstream = ''
        if name in ('liblapack.so.3', 'libblas.so.3'):
            openblas = metas['libopenblas']
            upstream = f"; OpenBLAS target {openblas['version']} {openblas['build']}"
            texts.update({f'OpenBLAS/{n}': s.encode() for n, s in openblas['texts'].items()})
        if name in GCC_LIBRARIES:
            for filename, identifier in GCC_TEXTS.items():
                local = W7 / ('_gcc_' + filename)
                if local.is_file():
                    texts[f'GCC/{identifier}'] = local.read_bytes()
        if name == 'libquadmath.so.0':
            quad_license = W7 / '_gcc_quadmath_COPYING.LIB'
            if quad_license.is_file():
                texts['upstream libquadmath/COPYING.LIB'] = quad_license.read_bytes()
        keys = [retain_text(f"linux-64 {meta['fn']} / {n}", content) for n, content in sorted(texts.items())]
        provenance = f"{package} {version} {meta['build']}{upstream}; staged ELF with patched RUNPATH"
        if name == 'libquadmath.so.0':
            provenance += '; GCC 16.2.0 libquadmath/COPYING.LIB conflicts with Conda package-wide declaration'
        if alias:
            provenance += f"; _openmp_mutex symlink to {alias}"
        add('LinuxSo', name, version, declared, actual.get(name, expected[name]), meta['url'], provenance, keys)
    return sorted(name for name, h in actual.items() if h != expected[name])


def catalogs():
    catalog_dir = ROOT / 'data/catalogs'
    manifest = read_json(catalog_dir / 'CATALOG_MANIFEST.json')
    data = {row['filename']: row for row in manifest['catalogs']}
    cantera = next(m for m in read_json(W7 / '_vm_meta.json') if m['name'] == 'libcantera')
    cantera_texts = [retain_text(f"Cantera 3.2.0 / {n}", value.encode()) for n, value in cantera['texts'].items()]
    for path in sorted(catalog_dir.glob('*.yaml')):
        meta = data[path.name]
        digest = checksum(path)
        if digest != meta['sha256'] or meta['source_sha256'] != manifest['sources'][meta['source_file']]['sha256']:
            raise ValueError(f'Catalog checksum mismatch: {path}')
        bundled = STAGE / 'data/catalogs' / path.name
        if bundled.exists() and checksum(bundled) != digest:
            raise ValueError(f'Windows catalog differs from manifest: {path}')
        source = f"Cantera v3.2.0 data/{meta['source_file']} ({meta['source_sha256']}); {meta['provenance']}"
        source += '; W5 portable payload' if bundled.exists() else '; repository catalog / qualification scope'
        add('Catalog', path.name, 'Cantera-3.2.0-derived', UNKNOWN, digest, source=source, texts=cantera_texts)


def write():
    missing = cargo()
    windows()
    differences = linux()
    catalogs()
    # Distribution identities come from input package metadata and artifact digests.
    fingerprint = sha(json.dumps(packages, sort_keys=True).encode())
    document = {
        'spdxVersion': 'SPDX-2.3', 'dataLicense': 'CC0-1.0', 'SPDXID': 'SPDXRef-DOCUMENT',
        'name': 'Gaseq-RS Gas Core MVP W7 dual-platform inventory',
        'documentNamespace': f'https://spdx.org/spdxdocs/gaseq-rs-w7-{fingerprint}',
        'creationInfo': {'created': '2026-12-20T00:00:00Z', 'creators': ['Tool: gaseq-qual/create_sbom.py']},
        'packages': packages,
        'relationships': [{'spdxElementId': 'SPDXRef-DOCUMENT', 'relationshipType': 'DESCRIBES',
                           'relatedSpdxElement': p['SPDXID']} for p in packages],
    }
    if extracted:
        document['hasExtractedLicensingInfos'] = [extracted[k] for k in sorted(extracted)]
    docs = ROOT / 'docs'
    (docs / 'sbom.spdx.json').write_text(json.dumps(document, ensure_ascii=False, indent=2)+'\n', encoding='utf-8')
    notices = [
        '# Gaseq-RS Gas Core MVP · Third-party notices', '',
        'Inventory date 2026-12-20. License declarations below identify the upstream metadata '
        'and license texts. Release obligations require review against the final distributed binaries.',
        '',
        '## Scope', '',
        'Both Cargo lockfiles are fully inventoried, including build-time and target-specific crates. '
        'A lock entry does not imply that its code appears in a shipped executable. '
        'The native inventory identifies the 36 DLLs in the W5 Windows sample and the 36 ELF shared libraries '
        'in the Ubuntu W7 CLI runtime. The catalog list covers both shipped and qualification YAML.',
        '',
        'Gas Core MVP excludes C3MechV3.5, C3MechV4.2.0 and Burcat from distribution. '
        'The W5 payload includes nasa21_gas.yaml and nasa22_gas_he.yaml only. '
        'The Cantera notice is retained with the derived YAML provenance. '
        'Rights to the underlying NASA or GRI data are recorded as NOASSERTION pending release review.',
        '',
        '## Native runtime obligations', '',
        '- Windows VC/UCRT files originate in Conda vc14_runtime and ucrt records and are inventoried with the '
        'original declarations. Confirm that the exact Microsoft files are covered by the applicable '
        f'Visual Studio license and REDIST list before redistribution. [Microsoft Visual C++ redistribution]({MSVC})',
        '- WebView2 Evergreen and Windows system libraries are host prerequisites. Include separate '
        'vendor notices, version, hash and applicable terms if a future package embeds a Fixed Version runtime.',
        '- libstdc++.so.6, libgcc_s.so.1, libgomp.so.1, libgfortran.so.5 and libquadmath.so.0 are declared '
        f'{GCC}. Retain the GCC copyright and license and exception texts. Review exception eligibility '
        'and satisfy corresponding-source obligations for each redistributed runtime binary, including the '
        'Conda build inputs and staged ELF changes. [GCC Runtime Library Exception](https://spdx.org/licenses/GCC-exception-3.1.html)',
        '- GCC 16.2.0 libquadmath carries separate LGPL text upstream. The Conda libgcc package-wide '
        'declaration is preserved in SPDX licenseDeclared for libquadmath.so.0. Review the file-level '
        'license and corresponding source for that exact Conda binary before release. '
        '[GCC 16.2.0 libquadmath COPYING.LIB](https://github.com/gcc-mirror/gcc/blob/releases/gcc-16.2.0/libquadmath/COPYING.LIB)',
        '- libkeyutils.so.1 is declared LGPL-2.1-or-later. It remains a separate replaceable shared object '
        'through the krb5 dependency. Ship notices and LGPL text, provide the corresponding library source '
        'and staging patches through an applicable distribution method, and preserve the ability to use '
        'a compatible modified library and debug those modifications. [LGPL 2.1](https://spdx.org/licenses/LGPL-2.1-or-later.html)',
        '',
    ]
    headings = {'Rust': 'Cargo lock inventory', 'WindowsDll': 'Windows 11 private DLLs',
                'LinuxSo': 'Ubuntu 22.04.5 private shared libraries', 'Catalog': 'Layer 0 YAML provenance'}
    for kind in headings:
        notices.extend([f'## {headings[kind]} ({len(rows[kind])})', '',
                        '| Component | Version | License declaration | SHA-256 | Source | Texts |',
                        '|---|---|---|---|---|---|'])
        for name, version, declared, digest, source, texts in rows[kind]:
            links = ', '.join(f'[{key[:12]}](#text-{key[:12]})' for key in texts) or '—'
            notices.append(f'| {name} | {version} | {declared} | {digest} | {source} | {links} |')
        notices.append('')
    notices.extend(['## License and copyright texts', ''])
    for key, entry in sorted(license_blocks.items()):
        data = entry['data'].decode('utf-8-sig', errors='replace').rstrip()
        fence = '~' * max(3, 1 + max((len(x) for x in re.findall(r'~+', data)), default=0))
        labels = ', '.join(sorted(entry['labels']))
        notices.extend([f'### Text {key[:12]}', '', f'{labels}', '', f'SHA-256 {key}', '',
                        fence + 'text', data, fence, ''])
    (docs / 'THIRD_PARTY_NOTICES.md').write_text('\n'.join(notices)+'\n', encoding='utf-8')
    summary = {
        'packages': len(packages), 'by_category': {kind: len(items) for kind, items in rows.items()},
        'licenses': dict(sorted(collections.Counter(p['licenseDeclared'] for p in packages).items())),
        'noassertion': [p['name'] for p in packages if p['licenseDeclared'] == UNKNOWN],
        'missing_crate_archives': missing, 'linux_digests_differing_from_w1': differences,
        'gcc_runtime_names': sorted(GCC_LIBRARIES), 'lgpl_runtime_names': ['libkeyutils.so.1'],
        'embedded_license_texts': len(license_blocks),
    }
    (W7 / 'sbom_inventory.json').write_text(json.dumps(summary, indent=2)+'\n', encoding='utf-8')


if __name__ == '__main__':
    write()



