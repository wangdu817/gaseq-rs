"""Windows W2 recorder. Starts one candidate, records its own process tree, then closes it."""
import argparse
import ctypes as C
from ctypes import wintypes as W
import hashlib
import json
import os
from pathlib import Path
import statistics
import subprocess
import time

from PIL import ImageGrab
import psutil

SPIKE = Path(__file__).resolve().parent
OUTPUT = SPIKE.parent.parent / "evidence" / "w2"
USER = C.windll.user32
USER.SetProcessDpiAwarenessContext(C.c_void_p(-4))
CALLBACK = C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
USER.GetForegroundWindow.restype = W.HWND
USER.PostMessageW.argtypes = [W.HWND, W.UINT, W.WPARAM, W.LPARAM]

def window(pid):
    result = []
    @CALLBACK
    def collect(hwnd, _):
        owner = W.DWORD()
        USER.GetWindowThreadProcessId(hwnd, C.byref(owner))
        if owner.value == pid and USER.IsWindowVisible(hwnd):
            title = C.create_unicode_buffer(200)
            USER.GetWindowTextW(hwnd, title, len(title))
            if title.value.startswith("Gaseq W2"):
                result.append(hwnd)
        return True
    USER.EnumWindows(collect, 0)
    return result[0] if result else None

def shot(hwnd, file):
    from capture import capture
    try:
        image,bbox,method=capture(hwnd)
        lo,hi=image.convert("L").getextrema()
        if hi-lo<12:
            return {"error":"screen capture lacked contrast","size":image.size,"method":method}
        image.save(file)
        return {"size":image.size,"bbox":bbox,"file":file.name,"dpi":USER.GetDpiForWindow(hwnd),"method":method}
    except (OSError,ValueError) as error:
        return {"error":str(error)}

def samples(process):
    tree=[]
    for member in [process,*process.children(recursive=True)]:
        try:
            tree.append({"pid":member.pid,"exe":member.name(),"rss_bytes":member.memory_info().rss})
        except (psutil.NoSuchProcess,psutil.AccessDenied):
            continue
    return tree

def percentile(points, fraction):
    values=sorted(points)
    return values[max(0, int(-(-fraction*len(values)//1))-1)]

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument("candidate",choices=["tauri","egui"])
    ap.add_argument("mode",choices=["evidence","bench","cold"])
    ap.add_argument("--light",action="store_true")
    ap.add_argument("--solid",action="store_true")
    ap.add_argument("--sample",type=int,default=1)
    ap.add_argument("--view",choices=["equilibrium","sweep","species"],default="equilibrium")
    cfg=ap.parse_args()
    flavor="light" if cfg.light else "dark"
    tag=f"{cfg.candidate}_{cfg.mode}_{flavor}_{cfg.sample}"
    workspace="tauri_v2" if cfg.candidate=="tauri" else "egui_app"
    executable=SPIKE/workspace/"target"/"debug"/f"{cfg.candidate}-spike.exe"
    env=os.environ.copy()
    env["PATH"]=r"E:\gaseq-rust\envs\ct32-win\Library\bin;"+env["PATH"]
    env["W2_EVIDENCE"]=str(OUTPUT)
    env["TEMP"]=env["TMP"]=str(SPIKE/"cache"/"tmp")
    env["W2_WEBVIEW_DATA"]=str(SPIKE/"cache"/"profiles"/tag)
    env.pop("W2_MICA",None)
    if cfg.candidate=="tauri" and not cfg.solid and env.get("SESSIONNAME")=="Console":
        import winreg
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER,r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize") as key:
                if winreg.QueryValueEx(key,"EnableTransparency")[0] == 1:
                    env["W2_MICA"]="1"
        except OSError:
            pass
    flags=["--light"] if cfg.light else []
    if cfg.view!="equilibrium":
        flags.append("--"+cfg.view)
        tag+="_"+cfg.view
    if cfg.mode!="cold":
        flags.append("--"+cfg.mode)
    child_file=OUTPUT/(cfg.candidate+("_frames.json" if cfg.mode=="bench" else "_gui.json"))
    original_stamp=child_file.stat().st_mtime_ns if child_file.exists() else 0
    profile_preexisted=Path(env["W2_WEBVIEW_DATA"]).exists()
    start=time.perf_counter()
    proc=subprocess.Popen([executable,*flags],env=env,cwd=SPIKE)
    ps=psutil.Process(proc.pid)
    max_seconds=120 if cfg.mode=="bench" else 26
    report={"exe":str(executable),"bytes":executable.stat().st_size,
            "sha256":hashlib.file_digest(executable.open("rb"),"sha256").hexdigest(),
            "pid":proc.pid,"mode":cfg.mode,"theme":flavor,"mica_requested":bool(env.get("W2_MICA")),
            "profile_preexisted":profile_preexisted,"rss":[]}
    hwnd=None
    ready=None
    try:
        while time.perf_counter()-start<max_seconds and proc.poll() is None:
            elapsed=time.perf_counter()-start
            if hwnd is None:
                hwnd=window(proc.pid)
                if hwnd is not None:
                    report["first_visible_window_ms"]=round(elapsed*1000,2)
            try:
                report["rss"].append({"ms":round(elapsed*1000,2),"tree":samples(ps)})
            except psutil.NoSuchProcess:
                break
            if cfg.mode!="cold" and child_file.exists() and child_file.stat().st_mtime_ns!=original_stamp:
                try:
                    ready=json.loads(child_file.read_text(encoding="utf-8"))
                    report["artifact_ready_ms"]=round(elapsed*1000,2)
                    break
                except json.JSONDecodeError:
                    pass
            if cfg.mode=="cold" and hwnd and elapsed>=3:
                break
            time.sleep(.075 if elapsed<2.0 else .24)
        if hwnd and cfg.mode=="evidence" and ready:
            time.sleep(.35)
            report["screenshot"]=shot(hwnd,OUTPUT/(cfg.candidate+"_"+flavor+("_solid" if cfg.solid else "")+("_"+cfg.view if cfg.view!="equilibrium" else "")+".png"))
        if proc.poll() is None:
            try:
                report["cantera_images"] = [
                    mm.path for mm in ps.memory_maps(grouped=True)
                    if mm.path.lower().endswith("\\cantera_shared.dll")
                ]
                report["webview_exes"] = sorted({
                    member.exe() for member in ps.children(recursive=True) if member.name().lower()=="msedgewebview2.exe"
                })
            except (psutil.NoSuchProcess, psutil.AccessDenied):
                pass
        if ready:
            report["result"]=ready if cfg.mode!="bench" else {
                "dpi":ready["dpr"],"viewport":ready["viewport"],"method":ready["method"],
                "rounds":[{"n":len(r),"p50_ms":statistics.median(r),
                           "p95_ms":percentile(r,.95),"max_ms":max(r)} for r in ready["rounds"] if r],
            }
        else:
            report["artifact_pending"]=cfg.mode!="cold"
        report["process_status_before_close"]=proc.poll()
    finally:
        if hwnd is not None and proc.poll() is None:
            USER.PostMessageW(hwnd,0x0010,0,0)
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.terminate()
            proc.wait(timeout=5)
        report["exit_code"]=proc.returncode
        report["peak_tree_rss_bytes"]=max((sum(item["rss_bytes"] for item in point["tree"]) for point in report["rss"]),default=0)
        (OUTPUT/(tag+".json")).write_text(json.dumps(report,ensure_ascii=False,indent=2),encoding="utf-8")
    print(json.dumps({k:v for k,v in report.items() if k not in ("rss","result")},ensure_ascii=False))

if __name__=="__main__":
    main()



