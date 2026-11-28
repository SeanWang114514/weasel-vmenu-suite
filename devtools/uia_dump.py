# -*- coding: utf-8 -*-
"""Read the focused control's text with a tiny UIA COM wrapper (no comtypes)."""
import ctypes, ctypes.wintypes as wt, os, io, traceback
BASE = os.path.join("D:/VibeCoding", "\u8f93\u5165\u6cd5")
OUT = os.path.join(BASE, "uia_dump.txt")

UIA_ValuePatternId = 10002
UIA_TextPatternId = 10014
CLSCTX_INPROC_SERVER = 1

class GUID(ctypes.Structure):
    _fields_ = [("Data1", ctypes.c_ulong), ("Data2", ctypes.c_ushort),
                ("Data3", ctypes.c_ushort), ("Data4", ctypes.c_ubyte * 8)]

def guid(s):
    import uuid
    u = uuid.UUID(s)
    g = GUID()
    g.Data1, g.Data2, g.Data3 = u.time_low, u.time_mid, u.time_hi_version
    b = u.bytes
    for i in range(8):
        g.Data4[i] = b[8 + i]
    return g

def vcall(ptr, index, restype, *argtypes):
    vtbl = ctypes.cast(ptr, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
    fn = ctypes.WINFUNCTYPE(restype, ctypes.c_void_p, *argtypes)(vtbl[index])
    return fn

out = []
try:
    ole32 = ctypes.windll.ole32
    oleaut = ctypes.windll.oleaut32
    ole32.CoInitialize(None)
    clsid = guid("FF48DBA4-60EF-4201-AA87-54103EEF594E")   # CUIAutomation
    iid = guid("30CBE57D-D9D0-452A-AB13-7AC5AC4825EE")     # IUIAutomation
    p = ctypes.c_void_p()
    hr = ole32.CoCreateInstance(ctypes.byref(clsid), None, CLSCTX_INPROC_SERVER,
                                ctypes.byref(iid), ctypes.byref(p))
    out.append("CoCreateInstance hr=%#x" % (hr & 0xFFFFFFFF))
    if hr == 0:
        # IUIAutomation::GetFocusedElement is vtable index 8 (IUnknown 0-2, then
        # ElementFromPoint 3, ElementFromIAccessible 4, ElementFromHandle 5,
        # GetFocusedElement 6 ...). Try 6.
        bstr = ctypes.c_void_p()
        for idx in (6, 7, 8):
            el = ctypes.c_void_p()
            fn = vcall(p, idx, ctypes.c_long, ctypes.POINTER(ctypes.c_void_p))
            hr2 = fn(p, ctypes.byref(el))
            out.append("idx %d hr=%#x el=%r" % (idx, hr2 & 0xFFFFFFFF, el.value))
            if hr2 == 0 and el.value:
                # get_CurrentName: index 23-ish; still try value pattern
                out.append("got element at idx %d" % idx)
                # release
                vcall(el, 2, ctypes.c_ulong)(el)
                break
except Exception:
    out.append("EXC\n" + traceback.format_exc())
io.open(OUT, "w", encoding="utf-8").write("\n".join(out))
print("ok")
