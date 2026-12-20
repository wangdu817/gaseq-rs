import ctypes as C
from ctypes import wintypes as W
from PIL import Image, ImageGrab

USER = C.windll.user32
GDI = C.windll.gdi32
USER.GetWindowDC.argtypes, USER.GetWindowDC.restype = [W.HWND], W.HDC
USER.ReleaseDC.argtypes = [W.HWND,W.HDC]
USER.PrintWindow.argtypes = [W.HWND,W.HDC,W.UINT]
USER.GetForegroundWindow.restype = W.HWND
USER.GetWindowThreadProcessId.argtypes = [W.HWND,C.POINTER(W.DWORD)]
USER.SetForegroundWindow.argtypes = [W.HWND]
USER.GetClientRect.argtypes = [W.HWND,C.POINTER(W.RECT)]
USER.ClientToScreen.argtypes = [W.HWND,C.POINTER(W.POINT)]
GDI.CreateCompatibleDC.argtypes, GDI.CreateCompatibleDC.restype = [W.HDC], W.HDC
GDI.CreateCompatibleBitmap.argtypes, GDI.CreateCompatibleBitmap.restype = [W.HDC,C.c_int,C.c_int], W.HBITMAP
GDI.SelectObject.argtypes, GDI.SelectObject.restype = [W.HDC,W.HGDIOBJ], W.HGDIOBJ
GDI.DeleteObject.argtypes = [W.HGDIOBJ]
GDI.DeleteDC.argtypes = [W.HDC]

class Info(C.Structure):
    _fields_=[("size",W.DWORD),("width",W.LONG),("height",W.LONG),
              ("planes",W.WORD),("bits",W.WORD),("compression",W.DWORD),
              ("image_size",W.DWORD),("xpels",W.LONG),("ypels",W.LONG),
              ("used",W.DWORD),("important",W.DWORD)]

GDI.GetDIBits.argtypes = [W.HDC,W.HBITMAP,W.UINT,W.UINT,C.c_void_p,C.POINTER(Info),W.UINT]

def print_window(hwnd, width, height):
    source=USER.GetWindowDC(hwnd)
    dc=GDI.CreateCompatibleDC(source)
    bitmap=GDI.CreateCompatibleBitmap(source,width,height)
    old=GDI.SelectObject(dc,bitmap)
    try:
        if not USER.PrintWindow(hwnd,dc,3):
            raise OSError("PrintWindow failed")
        GDI.SelectObject(dc,old)
        info=Info(C.sizeof(Info),width,-height,1,32,0,0,0,0,0,0)
        pixels=C.create_string_buffer(width*height*4)
        if GDI.GetDIBits(dc,bitmap,0,height,pixels,C.byref(info),0)!=height:
            raise OSError("GetDIBits failed")
        return Image.frombytes("RGB",(width,height),pixels.raw,"raw","BGRX")
    finally:
        GDI.SelectObject(dc,old)
        GDI.DeleteObject(bitmap)
        GDI.DeleteDC(dc)
        USER.ReleaseDC(hwnd,source)

def capture(hwnd):
    origin=W.POINT(0,0)
    rect=W.RECT()
    USER.ClientToScreen(hwnd,C.byref(origin))
    USER.GetClientRect(hwnd,C.byref(rect))
    bbox=(origin.x,origin.y,origin.x+rect.right,origin.y+rect.bottom)
    if USER.GetForegroundWindow()==hwnd:
        return ImageGrab.grab(bbox,all_screens=True), bbox, "foreground"
    return print_window(hwnd,rect.right,rect.bottom), bbox, "PrintWindow client"

