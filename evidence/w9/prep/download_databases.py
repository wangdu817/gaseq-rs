import urllib.request
import json
import ssl
import hashlib
import time
from pathlib import Path

OUT = Path(r"E:\gaseq-rust\gaseq-rs\evidence\w9\prep\raw_sources")
OUT.mkdir(parents=True, exist_ok=True)
ctx = ssl.create_default_context()

def fetch(url, retries=4, timeout=120):
    last = None
    for i in range(retries):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": "gaseq-rs-w9-prep"})
            with urllib.request.urlopen(req, context=ctx, timeout=timeout) as r:
                return r.read(), dict(r.headers)
        except Exception as e:
            last = e
            print(f"RETRY {i+1}/{retries} {url}: {e}")
            time.sleep(2)
    raise last

def save(url, name):
    data, hdrs = fetch(url)
    p = OUT / name
    p.write_bytes(data)
    h = hashlib.sha256(data).hexdigest()
    print(f"SAVED {name} | bytes={len(data)} | sha256={h} | last-mod={hdrs.get('Last-Modified')} | url={url}")
    return data

# 1. C3Mech GitHub Releases
print("=== C3Mech Releases ===")
raw, _ = fetch("https://api.github.com/repos/C3Mech/C3Mech/releases")
rels = json.loads(raw.decode("utf-8"))
for rel in rels[:8]:
    print(f"TAG={rel['tag_name']} | name={rel['name']} | pub={rel['published_at']} | pre={rel['prerelease']} | draft={rel['draft']}")
    for a in rel.get("assets", []):
        print(f"  ASSET: {a['name']} ({a['size']} bytes) -> {a['browser_download_url']}")

# Also inspect SUBMODULES/ and RELEASES/
print("\n=== C3Mech RELEASES & SUBMODULES ===")
SHA = "c44ea80f437a9d93a0081145f54883c6e7ffb000"
for path in ["RELEASES", "SUBMODULES", "README.md"]:
    raw, _ = fetch(f"https://api.github.com/repos/C3Mech/C3Mech/contents/{path}?ref={SHA}")
    info = json.loads(raw.decode("utf-8"))
    if isinstance(info, list):
        print(path, "->", [(x["name"], x["type"], x.get("size", 0)) for x in info])

# 2. Burcat files from ReSpecTh
print("\n=== ReSpecTh Burcat Downloads ===")
for remote, local in [
    ("https://respecth.elte.hu/burcat/READ.ME.txt", "burcat_READ.ME.txt"),
    ("https://respecth.elte.hu/burcat/THERM.DAT", "burcat_THERM.DAT"),
    ("https://respecth.elte.hu/burcat/BURCAT.THR.txt", "burcat_BURCAT.THR.txt"),
]:
    try:
        save(remote, local)
    except Exception as e:
        print(f"FAIL {local}: {e}")
