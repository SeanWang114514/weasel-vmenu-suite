# -*- coding: utf-8 -*-
"""把带 WinKeyGate 的新构建部署到 D:\rime-sandbox 并起新实例。

为什么用 python 而不是 .ps1：PowerShell 5.1 读无 BOM 的 .ps1 会按 ANSI 解码，
文件里的中文字节会把后面的引号吞掉（报 Missing ')' in method call / The string
is missing the terminator）。python 里没有这个坑。
"""
import os, shutil, subprocess, sys, time

SRC = r"D:\VibeCoding\输入法"
SAND = r"D:\rime-sandbox"
MIRROR = os.path.join(SRC, "repo", "weasel-vmenu-suite")
NEW = os.path.join(SRC, "_tmp-session", "pyi-build", "dist", "VoiceOverlay.exe")


def kill_old():
    ps = ("Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'VoiceOverlay.exe' -or "
          "($_.Name -like 'python*' -and $_.CommandLine -like '*voice-overlay.py*') } | "
          "ForEach-Object { Write-Output ($_.ProcessId.ToString() + ' ' + $_.Name); "
          "Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }")
    r = subprocess.run(["powershell", "-NoProfile", "-Command", ps],
                       capture_output=True, text=True)
    print("killed:", r.stdout.strip().replace("\r\n", ", ") or "(none)")


def main():
    if not os.path.exists(NEW):
        sys.exit("missing build: " + NEW)
    print("build:", os.path.getsize(NEW), "bytes",
          time.strftime("%H:%M:%S", time.localtime(os.path.getmtime(NEW))))
    kill_old()
    time.sleep(2)

    dsts = [os.path.join(SAND, "VoiceOverlay.exe"),
            os.path.join(SRC, "dist", "VoiceOverlay.exe")]
    for d in dsts:
        os.makedirs(os.path.dirname(d), exist_ok=True)
        shutil.copy2(NEW, d)
        print("copied ->", d, os.path.getsize(d))

    for f in ("voice-overlay.py", "voice_overlay_focus.py",
              "voice_overlay_uia.py", "使用说明.md"):
        s = os.path.join(SRC, f)
        if not os.path.exists(s):
            print("skip missing", f)
            continue
        for d in (SAND, MIRROR):
            shutil.copy2(s, os.path.join(d, f))
        print("synced", f)

    log = os.path.join(SAND, "voice-overlay.log")
    if os.path.exists(log):
        stamp = time.strftime("%H%M%S")
        os.replace(log, os.path.join(SAND, "voice-overlay.log.prev-" + stamp))
        print("rotated log")

    subprocess.Popen([os.path.join(SAND, "VoiceOverlay.exe")], cwd=SAND)
    print("started exe, waiting 20s for boot ...")
    time.sleep(20)
    with open(log, "r", encoding="utf-8", errors="replace") as f:
        print("--- boot log ---")
        print("\n".join(f.read().splitlines()[:28]))


if __name__ == "__main__":
    main()