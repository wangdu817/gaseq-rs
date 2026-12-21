import hashlib
import json
import sys
from pathlib import Path

root, stage = map(Path, sys.argv[1:])
dest = stage / "data" / "catalogs" / "c3mech_v420"
manifest = json.loads((dest / "c3mech_v420_manifest.json").read_bytes())
isolated = json.loads((dest / "c3mech_v420_quarantine.json").read_bytes())["entries"]
upstream = root / "evidence/w9/prep/raw_sources/C3Mech_V4.2.0_SOURCE-C3Mech.THERM"
raw = upstream.read_bytes()
if hashlib.sha256(raw).hexdigest() != manifest["source_sha256"]:
    raise ValueError("Unexpected C3Mech source hash")
lines = raw.splitlines()
records = lines[:2]
for row in isolated:
    source = row["source_line"] - 1
    record = lines[source:source+4]
    if [line[79:80] for line in record] != [b"1", b"2", b"3", b"4"]:
        raise ValueError(f"Invalid four-line source record at {source + 1}")
    records.extend(record)
(dest / "c3mech_v420_quarantine.dat").write_bytes(b"\n".join([*records, b"END", b""]))

