# -*- coding: utf-8 -*-
"""Full physical closed loop with read-back: restore Notepad, speak, trigger the
overlay, then dump the editor text through WM_GETTEXT and the log window."""
import ctypes, ctypes.wintypes as wt, os, io, subprocess, time, json
BASE = os.path.join("D:/VibeCoding", "\u8f93\u5165\u6cd5")
OUT = os.path.join(BASE, "loop_out.txt")
LOG = os.path.join(BASE, "voice-overlay.log")
SENT = "\u4eca\u5929\u5929\u6c14\u771f\u597d\uff0c\u6211\u4eec\u53bb\u516c\u56ed\u6563\u6b65\u5427"
u = ctypes.windll.user32
KEYEVENTF_KEYUP = 0x0002
VK_CTRL, VK_ALT, VK_SPACE = 0xA2, 0xA4, 0x20
EnumProc = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)

def key(vk, up=False):
    u.keybd_event(vk, 0, KEYEVENTF_KEYUP if up else 0, 0)

def find_frame():
    frames = []
    def cb(h, lp):
        if u.IsWindowVisible(h):
            cls = ctypes.create_unicode_buffer(256); u.GetClassNameW(h, cls, 256)
            if cls.value == "Notepad":
                frames.append(h)
        return True
    u.EnumWindows(EnumProc(cb), 0)
    return frames[0] if frames else None

def editor_text(frame):
    kids = []
    def cb(h, lp):
        cls = ctypes.create_unicode_buffer(256); u.GetClassNameW(h, cls, 256)
        if cls.value == "RichEditD2DPT":
            kids.append(h)
        return True
    u.EnumChildWindows(frame, EnumProc(cb), 0)
    out = []
    for h in kids:
        n = u.SendMessageW(h, 0x000E, 0, 0)
        buf = ctypes.create_unicode_buffer(n+1)
        u.SendMessageW(h, 0x000D, n+1, buf)
        out.append(buf.value)
    return out

res = []
fr = find_frame()
res.append("frame=%r" % (fr,))
if fr:
    u.ShowWindow(fr, 9)
    u.SetForegroundWindow(fr)
    time.sleep(0.8)
    res.append("before=%r" % (editor_text(fr),))
    # select-all + delete to clear
    key(VK_CTRL); u.keybd_event(0x41, 0, 0, 0); u.keybd_event(0x41, 0, KEYEVENTF_KEYUP, 0); key(VK_CTRL, True)
    time.sleep(0.2)
    u.keybd_event(0x2E, 0, 0, 0); u.keybd_event(0x2E, 0, KEYEVENTF_KEYUP, 0)
    time.sleep(0.4)
    res.append("cleared=%r" % (editor_text(fr),))
    size = os.path.getsize(LOG)
    key(VK_CTRL); time.sleep(0.05); key(VK_ALT); time.sleep(0.05); key(VK_SPACE)
    time.sleep(1.5)
    ps = ("Add-Type -AssemblyName System.Speech; $s=New-Object System.Speech.Synthesis.SpeechSynthesizer;"
          "$s.SelectVoice('Microsoft Huihui Desktop');$s.Volume=100;$s.Rate=-1;$s.Speak('%s')" % SENT)
    subprocess.run(["powershell", "-NoProfile", "-Command", ps], capture_output=True)
    time.sleep(1.5)
    key(VK_SPACE, True); time.sleep(0.05); key(VK_ALT, True); time.sleep(0.05); key(VK_CTRL, True)
    time.sleep(13)
    res.append("after=%r" % (editor_text(fr),))
    with io.open(LOG, "r", encoding="utf-8", errors="replace") as f:
        f.seek(size); new = f.read()
    res += [ln for ln in new.splitlines() if ln.startswith(("result:", "backend=", "record start", "record stop", "focus target", "reconcile: trim"))]
io.open(OUT, "w", encoding="utf-8").write(json.dumps(res, ensure_ascii=False, indent=1))
print("ok")
