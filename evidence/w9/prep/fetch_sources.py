import urllib.request
import json
import ssl
import re
import hashlib
from pathlib import Path

OUT = Path(r"E:\gaseq-rust\gaseq-rs\evidence\w9\prep\raw_sources")
OUT.mkdir(parents=True, exist_ok=True)
ctx = ssl.create_default_context()

def download(url, dest=None):
    req = urllib.request.Request(url, headers={"User-Agent": "gaseq-rs-w9-prep"})
    with urllib.request.urlopen(req, context=ctx, timeout=60) as r:
        data = r.read()
    if dest:
        p = OUT / dest
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(data)
        h = hashlib.sha256(data).hexdigest()
        print(f"SAVED {dest} | bytes={len(data)} | sha256={h} | url={url}")
    return data

# 1. C3Mech V4.2.0 pinned to HEAD SHA c44ea80f437a9d93a0081145f54883c6e7ffb000
SHA = "c44ea80f437a9d93a0081145f54883c6e7ffb000"
base = f"https://raw.githubusercontent.com/C3Mech/C3Mech/{SHA}"
for rel, name in [
    ("LICENSE", "c3mech_LICENSE"),
    ("CITATION.cff", "c3mech_CITATION.cff"),
    ("RELEASES/V4.2.0/RELEASE_NOTES.md", "c3mech_v420_RELEASE_NOTES.md"),
    ("RELEASES/V4.2.0/USAGE_TERMS.md", "c3mech_v420_USAGE_TERMS.md"),
    ("RELEASES/V4.2.0/c3mech.yaml", "c3mech_v420_manifest.yaml"),
    ("RELEASES/V4.2.0/release.yaml", "c3mech_v420_release.yaml"),
]:
    download(f"{base}/{rel}", name)

print("\n--- c3mech_v420_RELEASE_NOTES.md ---")
print((OUT / "c3mech_v420_RELEASE_NOTES.md").read_text(encoding="utf-8", errors="replace"))
print("\n--- c3mech_v420_USAGE_TERMS.md ---")
print((OUT / "c3mech_v420_USAGE_TERMS.md").read_text(encoding="utf-8", errors="replace"))
print("\n--- c3mech_v420_manifest.yaml (first 120 lines) ---")
lines = (OUT / "c3mech_v420_manifest.yaml").read_text(encoding="utf-8", errors="replace").splitlines()
print("\n".join(lines[:120]))

# 2. Check ReSpecTh Burcat mirror
print("\n--- ReSpecTh Burcat probe ---")
try:
    html = download("https://respecth.elte.hu/burcat.php").decode("utf-8", errors="replace")
    print("burcat.php length:", len(html))
    links = sorted(set(re.findall(r'href=["\']([^"\']+)["\']', html, re.I)))
    for lk in links:
        if any(k in lk.lower() for k in ("burcat", "thr", "therm", "dat", "xml", "txt", "zip", "gz")):
            print("LINK:", lk)
    # Print text excerpt for license / update date
    text = re.sub(r"<[^>]+>", " ", html)
    text = re.sub(r"\s+", " ", text)
    print("EXCERPT:", text[:1200])
except Exception as e:
    print("burcat.php error:", e)
