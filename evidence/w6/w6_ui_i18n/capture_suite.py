import ctypes as C
from ctypes import wintypes as W
import json
import os
import pathlib
import subprocess
import sys
import time
from PIL import Image

USER = C.windll.user32
GDI = C.windll.gdi32
USER.GetWindowDC.argtypes, USER.GetWindowDC.restype = [W.HWND], W.HDC
USER.ReleaseDC.argtypes = [W.HWND, W.HDC]
USER.PrintWindow.argtypes = [W.HWND, W.HDC, W.UINT]
USER.GetClientRect.argtypes = [W.HWND, C.POINTER(W.RECT)]
USER.IsWindowVisible.argtypes = [W.HWND]
USER.GetWindowTextW.argtypes = [W.HWND, W.LPWSTR, C.c_int]
USER.GetWindowThreadProcessId.argtypes = [W.HWND, C.POINTER(W.DWORD)]
GDI.CreateCompatibleDC.argtypes, GDI.CreateCompatibleDC.restype = [W.HDC], W.HDC
GDI.CreateCompatibleBitmap.argtypes, GDI.CreateCompatibleBitmap.restype = [W.HDC, C.c_int, C.c_int], W.HBITMAP
GDI.SelectObject.argtypes, GDI.SelectObject.restype = [W.HDC, W.HGDIOBJ], W.HGDIOBJ
GDI.DeleteObject.argtypes = [W.HGDIOBJ]
GDI.DeleteDC.argtypes = [W.HDC]


class BitmapInfo(C.Structure):
    _fields_ = [
        ("size", W.DWORD), ("width", W.LONG), ("height", W.LONG),
        ("planes", W.WORD), ("bits", W.WORD), ("compression", W.DWORD),
        ("image_size", W.DWORD), ("xpels", W.LONG), ("ypels", W.LONG),
        ("used", W.DWORD), ("important", W.DWORD),
    ]


GDI.GetDIBits.argtypes = [W.HDC, W.HBITMAP, W.UINT, W.UINT, C.c_void_p, C.POINTER(BitmapInfo), W.UINT]


def find_hwnd_for_pid(pid, timeout=25.0):
    deadline = time.time() + timeout
    WNDENUMPROC = C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    found = []

    def cb(hwnd, _):
        if not USER.IsWindowVisible(hwnd):
            return True
        wpid = W.DWORD()
        USER.GetWindowThreadProcessId(hwnd, C.byref(wpid))
        if wpid.value == pid:
            buf = C.create_unicode_buffer(256)
            USER.GetWindowTextW(hwnd, buf, 256)
            rect = W.RECT()
            USER.GetClientRect(hwnd, C.byref(rect))
            if rect.right >= 600 and rect.bottom >= 350:
                found.append((hwnd, buf.value, rect.right, rect.bottom))
        return True

    enum_cb = WNDENUMPROC(cb)
    while time.time() < deadline:
        found.clear()
        USER.EnumWindows(enum_cb, 0)
        if found:
            return found[0]
        time.sleep(0.25)
    raise RuntimeError(f"Timed out waiting for window of PID {pid}")


def print_window(hwnd):
    rect = W.RECT()
    USER.GetClientRect(hwnd, C.byref(rect))
    width, height = rect.right, rect.bottom
    source = USER.GetWindowDC(hwnd)
    dc = GDI.CreateCompatibleDC(source)
    bitmap = GDI.CreateCompatibleBitmap(source, width, height)
    old = GDI.SelectObject(dc, bitmap)
    try:
        # PW_CLIENTONLY (1) | PW_RENDERFULLCONTENT (2) = 3
        if not USER.PrintWindow(hwnd, dc, 3):
            raise OSError("PrintWindow failed")
        GDI.SelectObject(dc, old)
        info = BitmapInfo(C.sizeof(BitmapInfo), width, -height, 1, 32, 0, 0, 0, 0, 0, 0)
        pixels = C.create_string_buffer(width * height * 4)
        if GDI.GetDIBits(dc, bitmap, 0, height, pixels, C.byref(info), 0) != height:
            raise OSError("GetDIBits failed")
        return Image.frombytes("RGB", (width, height), pixels.raw, "raw", "BGRX")
    finally:
        GDI.SelectObject(dc, old)
        GDI.DeleteObject(bitmap)
        GDI.DeleteDC(dc)
        USER.ReleaseDC(hwnd, source)


def isolated_env(portable_dir, force_dpr=None):
    env = os.environ.copy()
    for k in ("CANTERA_PREFIX", "CONDA_PREFIX", "CANTERA_DATA", "CONDA_DEFAULT_ENV", "CONDA_EXE", "CONDA_SHLVL"):
        env.pop(k, None)
    sysroot = env.get("SystemRoot", r"C:\Windows")
    env["PATH"] = f"{portable_dir};{sysroot}\\System32;{sysroot}\\System32\\Wbem"
    for k in ("OPENBLAS_NUM_THREADS", "OMP_NUM_THREADS", "MKL_NUM_THREADS", "BLIS_NUM_THREADS", "GOTO_NUM_THREADS", "VECLIB_MAXIMUM_THREADS"):
        env[k] = "1"
    if force_dpr is not None:
        env["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = f"--force-device-scale-factor={force_dpr}"
    else:
        env.pop("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", None)
    return env


def run_shot(exe, portable_dir, out_dir, tag, out_png, extra_args, force_dpr=None, wait_file=None, wait_s=2.0):
    args = [str(exe), "--evidence", f"--evidence-dir={out_dir}", f"--tag={tag}"] + extra_args
    env = isolated_env(portable_dir, force_dpr=force_dpr)
    target_metric = out_dir / (wait_file or f"metrics_{tag}.json")
    if target_metric.exists():
        target_metric.unlink()
    dpr_label = f"dpr={force_dpr}" if force_dpr is not None else "dpr=native"
    print(f"[RUN] {tag} ({dpr_label}): {' '.join(extra_args)}", flush=True)
    proc = subprocess.Popen(args, cwd=str(portable_dir), env=env)
    try:
        hwnd, title, cw, ch = find_hwnd_for_pid(proc.pid, timeout=25.0)
        deadline = time.time() + 60.0
        while time.time() < deadline:
            if target_metric.exists() and target_metric.stat().st_size > 10:
                break
            time.sleep(0.25)
        time.sleep(wait_s)
        if out_png:
            img = print_window(hwnd)
            out_path = out_dir / out_png
            img.save(out_path)
            print(f"  [SAVED] {out_path.name} ({img.width}x{img.height}, {out_path.stat().st_size} B)", flush=True)
        return target_metric.exists()
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()


def main():
    portable_dir = pathlib.Path(r"E:\gaseq-rust\gaseq-rs\evidence\w6\portable_stage")
    out_dir = pathlib.Path(r"E:\gaseq-rust\gaseq-rs\evidence\w6\w6_ui_i18n")
    exe = portable_dir / "gaseq-desktop.exe"
    if not exe.exists():
        raise SystemExit(f"Missing {exe}")
    out_dir.mkdir(parents=True, exist_ok=True)

    only = set(sys.argv[1:])

    # Primary 6 required screenshots captured at 150% DPI (1280x800 physical -> 854x534 logical)
    jobs = [
        ("desktop_zh_dark_b05_mol", "desktop_zh_dark_b05_mol.png", ["--lang=zh"], 1.5, None, 2.0),
        ("desktop_zh_light_o2_mol", "desktop_zh_light_o2_mol.png", ["--lang=zh", "--light", "--select-feed=O2"], 1.5, None, 2.0),
        ("desktop_en_dark_b05_mol", "desktop_en_dark_b05_mol.png", ["--lang=en"], 1.5, None, 2.0),
        ("desktop_zh_sv_cr10_eq_dark", "desktop_zh_sv_cr10_eq_dark.png", ["--lang=zh", "--mode=SV", "--cr=10"], 1.5, None, 2.0),
        ("desktop_zh_sweep_live_dark", "desktop_zh_sweep_live_dark.png", ["--lang=zh", "--action=sweep_b05"], 1.5, None, 3.0),
        ("desktop_zh_drawer_live_dark", "desktop_zh_drawer_live_dark.png", ["--lang=zh", "--drawer"], 1.5, None, 2.0),

        # Bilingual 100% / 150% / 200% DPR alignment matrix
        ("dpr_en_100", None, ["--lang=en"], 1.0, None, 0.8),
        ("dpr_en_150", None, ["--lang=en"], 1.5, None, 0.8),
        ("dpr_en_200", None, ["--lang=en"], 2.0, None, 0.8),
        ("dpr_zh_100", None, ["--lang=zh"], 1.0, None, 0.8),
        ("dpr_zh_150", None, ["--lang=zh"], 1.5, None, 0.8),
        ("dpr_zh_200", None, ["--lang=zh"], 2.0, None, 0.8),

        # Live matrix verification (B05 HP, SV CR=10 Frz/Eq, R<<P->SP, schema 1.0, DataMismatch, Farkas)
        ("verify_io", None, ["--lang=zh", "--verify-io"], 1.5, "verify_live_matrix.json", 1.0),
    ]

    for tag, png, extra, dpr, wf, ws in jobs:
        if only and tag not in only:
            continue
        ok = run_shot(exe, portable_dir, out_dir, tag, png, extra, force_dpr=dpr, wait_file=wf, wait_s=ws)
        print(f"  [STATUS] {tag}: metric_ready={ok}", flush=True)


if __name__ == "__main__":
    main()
