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


def find_hwnd_for_pid(pid, timeout=20.0):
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
            if rect.right >= 800 and rect.bottom >= 500:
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


def isolated_env(portable_dir):
    env = os.environ.copy()
    for k in ("CANTERA_PREFIX", "CONDA_PREFIX", "CANTERA_DATA", "CONDA_DEFAULT_ENV", "CONDA_EXE", "CONDA_SHLVL"):
        env.pop(k, None)
    sysroot = env.get("SystemRoot", r"C:\Windows")
    env["PATH"] = f"{portable_dir};{sysroot}\\System32;{sysroot}\\System32\\Wbem"
    for k in ("OPENBLAS_NUM_THREADS", "OMP_NUM_THREADS", "MKL_NUM_THREADS", "BLIS_NUM_THREADS", "GOTO_NUM_THREADS", "VECLIB_MAXIMUM_THREADS"):
        env[k] = "1"
    return env


def run_shot(exe, portable_dir, out_dir, tag, out_png, extra_args, wait_file=None, wait_s=3.5):
    args = [str(exe), "--evidence", f"--evidence-dir={out_dir}", f"--tag={tag}"] + extra_args
    env = isolated_env(portable_dir)
    target_metric = out_dir / (wait_file or f"metrics_{tag}.json")
    if target_metric.exists():
        target_metric.unlink()
    print(f"[RUN] {tag}: {' '.join(extra_args)}", flush=True)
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
            print(f"  [SAVED] {out_path.name} ({img.width}x{img.height}, {out_path.stat().st_size} B, title={title!r})", flush=True)
        return target_metric.exists()
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()


def main():
    portable_dir = pathlib.Path(r"E:\gaseq-rust\gaseq-rs\evidence\w5\portable_stage")
    out_dir = pathlib.Path(r"E:\gaseq-rust\gaseq-rs\evidence\w5\w5_ui")
    exe = portable_dir / "gaseq-desktop.exe"
    if not exe.exists():
        raise SystemExit(f"Missing {exe}")
    out_dir.mkdir(parents=True, exist_ok=True)

    only = set(sys.argv[1:])

    jobs = [
        ("desktop_dark_b05_live", "desktop_dark_b05_live.png", [], None, 2.0),
        ("desktop_light_b05_live", "desktop_light_b05_live.png", ["--light"], None, 2.0),
        ("desktop_sv_cr10_eq_dark", "desktop_sv_cr10_eq_dark.png", ["--mode=SV", "--cr=10"], None, 2.0),
        ("desktop_sv_cr10_frz_dark", None, ["--mode=SV", "--cr=10", "--frozen"], None, 1.0),
        ("desktop_r_from_p_sp_dark", "desktop_r_from_p_sp_dark.png", ["--action=r_from_p_sp"], None, 2.5),
        ("desktop_drawer_live_dark", "desktop_drawer_live_dark.png", ["--drawer"], None, 2.0),
        ("desktop_solid_fallback", "desktop_solid_fallback.png", ["--solid"], None, 2.0),
        ("desktop_sweep_live_dark", "desktop_sweep_live_dark.png", ["--action=sweep_b05"], None, 3.0),
        ("verify_io", None, ["--verify-io"], "verify_live_matrix.json", 1.0),
        ("stress_race", None, ["--stress-race"], "stress_race_100.json", 1.0),
    ]

    for tag, png, extra, wf, ws in jobs:
        if only and tag not in only:
            continue
        ok = run_shot(exe, portable_dir, out_dir, tag, png, extra, wait_file=wf, wait_s=ws)
        print(f"  [STATUS] {tag}: metric_ready={ok}", flush=True)

    if not only or "stress_scroll" in only:
        # 3 x 30s + background TP ticks = ~100-110s
        args = [str(exe), "--evidence", f"--evidence-dir={out_dir}", "--tag=stress_scroll", "--stress-scroll"]
        env = isolated_env(portable_dir)
        target = out_dir / "stress_scroll_500.json"
        if target.exists():
            target.unlink()
        print("[RUN] stress_scroll (3x30s + 250ms background Cantera TP)...", flush=True)
        proc = subprocess.Popen(args, cwd=str(portable_dir), env=env)
        try:
            deadline = time.time() + 180.0
            while time.time() < deadline:
                if target.exists() and target.stat().st_size > 10:
                    break
                time.sleep(1.0)
            print(f"  [STATUS] stress_scroll: ready={target.exists()}", flush=True)
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()


if __name__ == "__main__":
    main()
