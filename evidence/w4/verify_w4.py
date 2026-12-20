import json
import re
from collections import Counter
from pathlib import Path

root = Path(__file__).resolve().parent
expected = {"A-core": 2, "W4": 6, "B": 16, "C": 10, "He": 13, "CR10": 2, "D1": 6, "D2": 3}
all_results = {}
for platform in ("windows", "linux"):
    prefix = root / platform
    doc = json.loads(Path(f"{prefix}_qual.json").read_text(encoding="utf-8"))
    checkpoint = [json.loads(line) for line in Path(f"{prefix}_cards.jsonl").read_text(encoding="utf-8").splitlines()]
    assert doc["status"] == "PASS" and doc["version"] == "3.2.0"
    assert checkpoint == doc["cards"]
    assert Counter(card["group"] for card in checkpoint if card["status"] == "PASS") == expected
    assert len(checkpoint) == sum(expected.values())
    assert Path(f"{prefix}_qual.stderr").stat().st_size == 0
    assert Path(f"{prefix}_smoke.stderr").stat().st_size == 0
    smoke = json.loads(Path(f"{prefix}_smoke.json").read_text(encoding="utf-8"))
    assert smoke["status"] == "pass" and smoke["create_destroy_cycles"] == 100
    tests = Path(f"{prefix}_g0_pure.log").read_text(encoding="utf-8")
    assert all("0 failed" in row for row in tests.splitlines() if row.startswith("test result:"))
    assert sum(map(int, re.findall(r"test result: ok. (\d+) passed", tests))) == 29
    all_results[platform] = {(card["group"], card["id"]): card for card in checkpoint}
    if platform == "windows":
        for label in ("qual", "smoke"):
            receipt = json.loads(Path(f"{prefix}_{label}_receipt.json").read_text(encoding="utf-8"))
            assert receipt["exit_code"] == 0
            assert receipt["modules"]
            assert all(module.lower().startswith("c:\\windows\\system32\\") or "\\w4\\.scratch\\stage\\" in module for module in receipt["modules"])
            assert not {"CANTERA_PREFIX", "CONDA_PREFIX", "CANTERA_DATA"} & set(receipt["environment"])
    else:
        assert Path(f"{prefix}_qual.exit").read_text().strip() == Path(f"{prefix}_smoke.exit").read_text().strip() == "0"
        ldd = Path(f"{prefix}_ldd.log").read_text()
        assert "not found" not in ldd and "/envs/ct32-linux" not in ldd

for mode in ("frozen", "equilibrium"):
    win, lin = (all_results[p]["A-core", mode] for p in all_results)
    assert win == lin
    for row in win["metrics"]:
        relative = abs(row["observed"] / row["reference"] - 1.0)
        assert relative == row["relative"] and relative <= .002 and row["step_check"] <= 1e-4
        print(mode, row["field"], f'{row["reference"]:.12g}', f'{row["observed"]:.12g}', f'{row["relative"]:.5g}', f'{row["step_check"]:.5g}')

for p, cards in all_results.items():
    sweep = cards["W4", "Sweep-1000"]
    print(p, "sweep", round(sweep["wall_ms"], 3), sweep["peak_rss_bytes"], round(sweep["peak_rss_bytes"] / 2**20, 3))
    print(p, "cancel", cards["W4", "Sweep-cancel-and-stale"])
    for mode in ("Frozen", "Equilibrium"):
        case = cards["CR10", f"CR10-{mode}"]
        out = case["state"]
        print(p, "CR10", mode, out["T_K"], out["P_Pa"])
