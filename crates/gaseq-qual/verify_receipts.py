"""Replay G4 numeric and inventory checks from raw W7 receipts."""
import hashlib
import json
from pathlib import Path
import re
import statistics
import sys

ROOT = Path(__file__).resolve().parents[2]
W7 = ROOT / 'evidence/w7'
LOCK = '585905a499812031431087a6eba45c2c872f84dbd5e4f28f5496369e649a267d'
MANIFEST = '12c3ea514093e2fb3f080f9a9b9f3d9fa83679a8a78de4eb025f7cc4bd952d18'


def read(path):
    return json.loads(path.read_text(encoding='utf-8-sig'))


def check(condition, msg):
    if not condition:
        raise ValueError(msg)


def regression(platform):
    results = re.findall(r'test result: (\w+)\. (\d+) passed; (\d+) failed; (\d+) ignored;',
                         (W7 / f'{platform}_g0_pure.log').read_text(encoding='utf-8', errors='replace'))
    g0 = sum(int(n) for _, n, _, _ in results)
    check(g0 == 29 and all(status == 'ok' and failed == ignored == '0'
                           for status, _, failed, ignored in results), f'{platform} G0-pure')
    qual = read(W7 / f'{platform}_qual.json')
    cards = qual['cards']
    check(qual['status'] == 'PASS' and qual['version'] == '3.2.0' and len(cards) == 58 and
          all(card['status'] == 'PASS' for card in cards), f'{platform} cards')
    check((W7 / f'{platform}_qual.exit').read_text().strip() == '0', f'{platform} qual exit')
    return {'g0_pure': g0, 'qualification_cards': len(cards), 'cantera': qual['version'],
            'git_commit': qual['git_commit']}


def leak(platform):
    data = read(W7 / f'{platform}_leak_10k.json')
    samples = data['samples']
    check([s['iter'] for s in samples] == list(range(0, 10001, 500)), f'{platform} sample schedule')
    check(all(s['rss_kib'] > 0 and s['handles_or_fds'] > 0 for s in samples), f'{platform} sample values')
    check(all(a['elapsed_ms'] <= b['elapsed_ms'] for a, b in zip(samples, samples[1:])), 'elapsed time')
    warm = samples[4:]
    start, end = warm[0], warm[-1]
    delta = (end['rss_kib'] - start['rss_kib']) / 1024
    slope = statistics.linear_regression([s['iter'] / 1000 for s in warm], [s['rss_kib'] for s in warm]).slope
    handles = end['handles_or_fds'] - start['handles_or_fds']
    check(data['iterations'] == 10000 and data['block_backend_instances'] == 20 and data['counts_by_mode'] ==
          dict.fromkeys(('TP', 'HP', 'UV', 'SP', 'SV_CR10'), 2000), f'{platform} workload')
    check((delta, handles) == (data['warm_rss_delta_mib'], data['handle_or_fd_delta']) and
          abs(slope - data['rss_slope_kib_per_1k']) < 1e-8, f'{platform} recomputation')
    pass_numeric = delta < 5.0 and handles <= 4 and data['solve_failures'] == 0
    trend_hold = warm[-3]['rss_kib'] < warm[-2]['rss_kib'] < warm[-1]['rss_kib'] and delta * 1024 > start['rss_kib'] * 0.05
    expected = ('PASS' if pass_numeric else 'FAIL', 'HOLD' if trend_hold else 'PASS')
    check(expected == (data['status'], data['spec_trend_check']), f'{platform} decision')
    check((W7 / f'{platform}_leak_10k.exit').read_text().strip() == ('0' if pass_numeric and not trend_hold else '1'),
          f'{platform} leak exit')
    if platform == 'linux':
        check(data['lang'] == 'zh_CN.UTF-8' and data['lc_all'] is None, 'Ubuntu locale')
    return {'status': expected[0], 'spec_trend_check': expected[1],
            'samples_0_2k_10k': [samples[0], start, end], 'warm_rss_delta_mib': delta,
            'rss_slope_kib_per_1k': slope, 'handle_or_fd_delta': handles, 'solve_failures': data['solve_failures']}


def sbom():
    import jsonschema
    document = read(ROOT / 'docs/sbom.spdx.json')
    jsonschema.Draft7Validator(read(W7 / '_spdx-schema.json')).validate(document)
    required = ('spdxVersion', 'dataLicense', 'SPDXID', 'name', 'documentNamespace', 'creationInfo', 'packages')
    check(all(document.get(key) for key in required), 'missing document fields')
    check(document['spdxVersion'] == 'SPDX-2.3' and document['dataLicense'] == 'CC0-1.0', 'SPDX constants')
    packages = document['packages']
    ids = {p['SPDXID'] for p in packages}
    check(len(ids) == len(packages) and {r['relatedSpdxElement'] for r in document['relationships']} == ids,
          'SPDX identifiers')
    known = {row['licenseId'] for row in read(W7 / '_spdx-licenses.json')['licenses']}
    known |= {row['licenseExceptionId'] for row in read(W7 / '_spdx-exceptions.json')['exceptions']}
    known |= {row['licenseId'] for row in document.get('hasExtractedLicensingInfos', [])}
    known |= {'NOASSERTION', 'NONE', 'OR', 'AND', 'WITH'}
    for p in packages:
        for token in re.findall(r'[\w.+-]+', p['licenseDeclared']):
            check(token.removesuffix('+') in known, f"{p['name']} unknown SPDX license token {token}")
    summary = read(W7 / 'sbom_inventory.json')
    check(sum(summary['by_category'].values()) == len(packages) == summary['packages'], 'package totals')
    check(not summary['missing_crate_archives'], 'missing crate archives')
    return {'SPDX_schema': 'PASS', 'packages': len(packages), 'by_category': summary['by_category'],
            'NOASSERTION': summary['noassertion']}


def main():
    hashes = {name: hashlib.sha256((ROOT / name).read_bytes()).hexdigest()
              for name in ('Cargo.lock', 'Cargo.toml')}
    check(hashes == {'Cargo.lock': LOCK, 'Cargo.toml': MANIFEST}, 'workspace lock or manifest hash changed')
    result = {'root_hashes': hashes, 'sbom': sbom()}
    if '--inventory-only' not in sys.argv:
        for platform in ('win', 'linux'):
            result[platform] = {'regression': regression(platform), 'leak': leak(platform)}
        portable = read(W7 / 'g4_portable_extreme_path.json')
        check(portable['status'] == 'PASS' and all(portable['tests'].values()), 'portable receipt')
        result['portable'] = {'status': portable['status'], 'runtime': portable['webview2']['version'],
                              'network_disconnected_host': portable['network_disconnected_operator_attestation']}
    print(json.dumps(result, ensure_ascii=False, indent=2))


if __name__ == '__main__':
    main()
