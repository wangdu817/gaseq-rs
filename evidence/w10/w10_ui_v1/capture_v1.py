import ctypes as C
from ctypes import wintypes as W
import hashlib
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import time

OUT = Path(__file__).resolve().parent
ROOT = OUT.parents[2]
STAGE = OUT.parent / "portable_stage"
W6 = runpy.run_path(str(ROOT / "evidence/w6/w6_ui_i18n/capture_suite.py"))
USER = C.windll.user32
USER.GetDpiForWindow.argtypes = [W.HWND]
USER.GetDpiForWindow.restype = W.UINT
BURCAT_LOCAL = ROOT / "evidence/w9/prep/raw_sources" / "burcat_THERM.DAT"
LEGACY = ROOT / "evidence/w6/w6_ui_i18n/verify_b05.gaseq.json"

def run(tag, args, dpr=1.5, screenshot=False, output=None):
    env = W6["isolated_env"](STAGE, dpr)
    profile = OUT / "runtime" / tag
    env["GASEQ_WEBVIEW_DATA"] = str(profile / "webview")
    env["GASEQ_SESSION_DIR"] = str(profile / "catalog")
    metric = OUT / (output or f"metrics_{tag}.json")
    extra = [f"--tag={tag}", "--evidence", f"--evidence-dir={OUT}", "--auto-exit-ms=75000"]
    before = metric.stat().st_mtime_ns if metric.exists() else 0
    error = OUT / f"error_{tag}.json"
    error_before = error.stat().st_mtime_ns if error.exists() else 0
    sha256 = hashlib.sha256((STAGE / "gaseq-desktop.exe").read_bytes()).hexdigest()
    start = time.monotonic()
    proc = subprocess.Popen([str(STAGE / "gaseq-desktop.exe"), *extra, *args], cwd=STAGE, env=env)
    try:
        hwnd, title, width, height = W6["find_hwnd_for_pid"](proc.pid)
        window_seconds = time.monotonic() - start
        deadline = start + 65
        while time.monotonic() < deadline and proc.poll() is None:
            if error.exists() and error.stat().st_mtime_ns > error_before:
                raise RuntimeError(error.read_text(encoding="utf-8"))
            if metric.exists() and metric.stat().st_mtime_ns > before:
                try:
                    result = json.loads(metric.read_bytes())
                except (ValueError, OSError):
                    pass
                else:
                    ready_seconds = time.monotonic() - start
                    break
            time.sleep(0.15)
        else:
            raise RuntimeError(f"{tag}: no current receipt, PID exit {proc.poll()}")
        dpi = USER.GetDpiForWindow(hwnd)
        if screenshot:
            time.sleep(0.5)
            image = W6["print_window"](hwnd)
            if image.size != (1280, 800):
                raise RuntimeError(f"{tag}: Windows client is {image.size}, DPI {dpi}")
            image.save(OUT / (tag + ".png"))
        record = {"window_title": title, "size": [width,height], "os_dpi": dpi, "webview_dpr":dpr,
                  "window_seconds":window_seconds, "ready_seconds":ready_seconds, "receipt":metric.name,"exe_sha256":sha256,
                  "capture_api": "PrintWindow(PW_CLIENTONLY | PW_RENDERFULLCONTENT)" if screenshot else None}
        (OUT / ("capture_" + tag + ".json")).write_text(json.dumps(record, indent=2), encoding="utf-8")
        print(tag, record, flush=True)
    finally:
        if proc.poll() is None:
            proc.terminate()
        proc.wait(timeout=8)

def main():
    zh = ["--lang=zh"]
    cases = [
        ("v1_zh_dark_b05_mol", zh, 1.5, True, None),
        ("v1_zh_dark_graphite_d03", zh + ["--action=d03"], 1.5, True, None),
        ("v1_zh_dark_shock_e05b", zh + ["--action=e05b"], 1.5, True, None),
        ("v1_zh_dark_cj_f04", zh + ["--action=f04"], 1.5, True, None),
        ("v1_zh_dark_db_conflict", zh + ["--view=species", "--species=CH4", "--action=db_conflict"], 1.5, True, None),
        ("v1_zh_light_db_conflict", zh + ["--view=species", "--species=CH4", "--action=db_conflict", "--light"], 1.5, True, None),
        ("v1_zh_e05", zh + ["--action=e05"], 1.5, False, None),
        ("v1_en_e05", ["--lang=en", "--action=e05"], 1.5, False, None),
        ("v1_sv_cr10", zh + ["--mode=SV", "--cr=10"], 1.5, False, None),
        ("mixed", zh + ["--action=mixed", "--import-db", str(BURCAT_LOCAL)], 1.5, False, "v1_mixed.json"),
        ("offline", zh + ["--action=offline"], 1.5, False, "v1_offline.json"),
        ("legacy", zh + ["--action=legacy", "--open-project=" + str(LEGACY)], 1.5, False, "v1_legacy.json"),
    ]
    cases.extend((f"v1_{lang}_{int(dpr*100)}", [f"--lang={lang}"], dpr, False, None)
                 for lang in ("en", "zh") for dpr in (1.0,1.5,2.0))
    only = set(sys.argv[1:])
    failed = []
    for case in cases:
        if only and case[0] not in only:
            continue
        try:
            run(*case)
        except (OSError, RuntimeError) as error:
            failed.append(case[0])
            print(f"{case[0]}: {error}", flush=True)
    return bool(failed)

if __name__ == "__main__":
    sys.exit(main())

