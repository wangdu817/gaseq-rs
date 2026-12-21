import json
from pathlib import Path
import re

out = Path(__file__).resolve().parent
root = out.parents[2]
web = root / "apps/gaseq-desktop/web"
checks = {
    "COLOR": re.compile(r"#(?:[0-9a-f]{8}|[0-9a-f]{6}|[0-9a-f]{4}|[0-9a-f]{3})\b|\b(?:rgba?|hsla?)\(", re.I),
    "URL": re.compile(r"https?://[^\s\"'<>]+", re.I),
    "EMOJI": re.compile(r"[\U0001F1E6-\U0001F1FF\U0001F300-\U0001FAFF\ufe0f\u20e3]"),
}
findings = {rule: [] for rule in checks}
allow = {"http://www.w3.org/2000/svg"}
for path in sorted(web.iterdir()):
    if path.suffix not in (".html", ".css", ".js"):
        continue
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        for rule, pattern in checks.items():
            if rule == "COLOR" and path.name == "tokens.css":
                continue
            for match in pattern.finditer(line):
                if rule == "URL" and match.group() in allow:
                    continue
                if rule == "COLOR" and path.suffix == ".css" and match.end() < len(line):
                    # Hex-looking ID selector can only occur outside a declaration block.
                    prefix = line[:match.start()]
                    if prefix.count("{") == prefix.count("}") and re.match(r"[\s.,#\[\]:>{]", line[match.end()]):
                        continue
                findings[rule].append({"file":path.name,"line":number,"match":match.group()})
summary = {f"{rule}_HITS":len(hits) for rule,hits in findings.items()}
(out / "section08_scan.json").write_text(json.dumps({**summary,"findings":findings}, indent=2), encoding="utf-8")
print(summary)
raise SystemExit(any(summary.values()))

