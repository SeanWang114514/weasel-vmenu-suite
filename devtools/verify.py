# -*- coding: utf-8 -*-
"""Bring Notepad to front, run the physical voice loop, then read the editor
text back through UI Automation-free means: WM_GETTEXT on the child RichEdit."""
import ctypes, ctypes.wintypes as wt, os, io, subprocess, time, json
BASE = os.path.join("D:/VibeCoding", "\u8f93\u5165\u6cd5")
OUT = os.path.join(BASE, "verify_out.txt")
LOG = os.path.join(BASE, "voice-overlay.log")
SENT = "\u4eca\u5929\u5929\u6c14\u771f\u597d\uff0c\u6211\u4eec\u53bb\u516c\u56ed\u6563\u6b65\u5427"
u = ctypes.windll.user32
KEYEVENTF_KEYUP = 0x0002
VK_CTRL, VK_ALT, VK_SPACE = 0xA2, 0xA4, 0x20

def key(vk, up=False):
    u.keybd_event(vk, 0, KEYEVENTF_KEYUP if up else 0, 0)

# find notepad frame
EnumProc = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
frames = []
def cb(hwnd, lp):
    if u.IsWindowVisible(hwnd):
        cls = ctypes.create_unicode_buffer(256); u.GetClassNameW(hwnd, cls, 256)
        ttl = ctypes.create_unicode_buffer(512); u.GetWindowTextW(hwnd, ttl, 512)
        if cls.value == "Notepad" and "Notepad" in ttl.value:
            frames.append(hwnd)
    return True
u.EnumWindows(EnumProc(cb), 0)
txt = []
if frames:
    fr = frames[0]
    u.ShowWindow(fr, 9)   # SW_RESTORE
    u.SetForegroundWindow(fr)
    time.sleep(0.6)
    # read current text before
    def read_text(frame):
        before = []
        def c2(hwnd, lp):
            cls = ctypes.create_unicode_buffer(256); u.GetClassNameW(hwnd, cls, 256)
            if cls.value in ("RichEditD2DPT", "Edit", "NotepadTextBox"):
                n = u.SendMessageW(hwnd, 0x000E, 0, 0)
                buf = ctypes.create_unicode_buffer(n+1)
                u.SendMessageW(hwnd, 0x000D, n+1, buf)
                before.append(buf.value)
            return True
        u.EnumChildWindows(frame, EnumProc(c2), 0)
        return before
    txt.append("before=%r" % (read_text(fr),))
    size = os.path.getsize(LOG)
    key(VK_CTRL); time.sleep(0.05); key(VK_ALT); time.sleep(0.05); key(VK_SPACE)
    time.sleep(1.5)
    ps = ("Add-Type -AssemblyName System.Speech; $s=New-Object System.Speech.Synthesis.SpeechSynthesizer;"
          "$s.SelectVoice('Microsoft Huihui Desktop');$s.Volume=100;$s.Rate=-1;$s.Speak('%s')" % SENT)
    subprocess.run(["powershell", "-NoProfile", "-Command", ps], capture_output=True)
    time.sleep(1.5)
    key(VK_SPACE, True); time.sleep(0.05); key(VK_ALT, True); time.sleep(0.05); key(VK_CTRL, True)
    time.sleep(12)
    txt.append("after=%r" % (read_text(fr),))
    with io.open(LOG, "r", encoding="utf-8", errors="replace") as f:
        f.seek(size); new = f.read()
    txt += [ln for ln in new.splitlines() if ln.startswith(("result:", "backend=", "record start", "record stop", "reconcile: trim", "focus target"))]
io.open(OUT, "w", encoding="utf-8").write(json.dumps(txt, ensure_ascii=False, indent=1))
print("ok")
