import concurrent.futures as cf
import hashlib, json, pathlib, tomllib, urllib.request
root = pathlib.Path(__file__).resolve().parents[2]
scratch = root / 'evidence/w7/_crate_cache'
scratch.mkdir(exist_ok=True)
caches = [root/p for p in ('.local/cargo','spikes/w2_ui/cache/cargo','spikes/w2_ui/cache/gpui-cargo')]
entries = {}
for f in ('Cargo.lock','apps/gaseq-desktop/Cargo.lock'):
    for row in tomllib.loads((root/f).read_text(encoding='utf-8'))['package']:
        if 'checksum' in row:
            key=(row['name'],row['version'])
            if key in entries and entries[key] != row['checksum']:
                raise ValueError(f'conflicting checksums {key}')
            entries[key]=row['checksum']

def fetch(item):
    (name, version), checksum = item
    file = f'{name}-{version}.crate'
    for p in [scratch/file, *(p for r in caches for p in r.glob(f'registry/cache/*/{file}'))]:
        if p.is_file() and hashlib.sha256(p.read_bytes()).hexdigest() == checksum:
            return 'cached', name, version, ''
    errors = []
    for url in (f'https://static.crates.io/crates/{name}/{file}',
                f'https://static.crates.io/crates/{name}/{version}/download',
                f'https://rsproxy.cn/api/v1/crates/{name}/{version}/download',
                f'https://crates.io/api/v1/crates/{name}/{version}/download'):
        try:
            with urllib.request.urlopen(url, timeout=10) as result:
                data = result.read()
            if hashlib.sha256(data).hexdigest() != checksum:
                raise ValueError('checksum mismatch')
            (scratch/file).write_bytes(data)
            return 'downloaded', name, version, url
        except (OSError, ValueError) as err:
            errors.append(str(err))
    return 'missing', name, version, ' | '.join(errors)

with cf.ThreadPoolExecutor(max_workers=12) as pool:
    results=list(pool.map(fetch, sorted(entries.items())))
(root/'evidence/w7/crate_archive_fetch.json').write_text(json.dumps(results, indent=2)+'\n',encoding='utf-8')
print({state:sum(row[0]==state for row in results) for state in ('cached','downloaded','missing')})
