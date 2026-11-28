param(
  [string]$Match = '',
  [string]$Out = '',
  [int]$AddH = 700
)
# Grow a window taller (so a long settings page fits without scrolling), capture
# its full rectangle, then restore the original height.
# ASCII-only source on purpose (see shot-window.ps1 for why).
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;using System.Text;using System.Runtime.InteropServices;
public class Gw {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int c);
  [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr SetFocus(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool f);
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
  public struct RECT { public int Left, Top, Right, Bottom; }
  public static IntPtr Found = IntPtr.Zero;
  public static string Needle = "";
  public static bool Cb(IntPtr h, IntPtr l){
    if(!IsWindowVisible(h)) return true;
    var sb=new StringBuilder(512); GetWindowText(h,sb,512);
    if(sb.ToString().Contains(Needle)) { Found = h; return false; }
    return true;
  }
  public static IntPtr Find(string n){ Found=IntPtr.Zero; Needle=n; EnumWindows(Cb, IntPtr.Zero); return Found; }
  public static void Force(IntPtr h){
    ShowWindow(h, 9);
    uint pid; uint t = GetWindowThreadProcessId(h, out pid);
    uint cur = GetCurrentThreadId();
    AttachThreadInput(cur, t, true);
    BringWindowToTop(h); SetForegroundWindow(h); SetFocus(h);
    AttachThreadInput(cur, t, false);
  }
}
"@
[void][Gw]::SetProcessDPIAware()

$h = [Gw]::Find($Match)
if ($h -eq [IntPtr]::Zero) { "WINDOW_NOT_FOUND: $Match"; exit 2 }
[Gw]::Force($h)
Start-Sleep -Milliseconds 500

$r = New-Object Gw+RECT
[void][Gw]::GetWindowRect($h, [ref]$r)
$ow = $r.Right - $r.Left
$oh = $r.Bottom - $r.Top
$scrH = 1440
Add-Type -AssemblyName System.Windows.Forms
$scrH = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Height
$newH = [Math]::Min($oh + $AddH, $scrH - 40)
# SWP_NOSIZE=0x0001 (we DO resize), SWP_NOMOVE=0x0002, SWP_NOZORDER=0x0004
[void][Gw]::SetWindowPos($h, [IntPtr]::Zero, $r.Left, 0, $ow, $newH, 0x0006)
Start-Sleep -Milliseconds 900

$r2 = New-Object Gw+RECT
[void][Gw]::GetWindowRect($h, [ref]$r2)
$w = $r2.Right - $r2.Left
$ht = $r2.Bottom - $r2.Top
$bmp = New-Object Drawing.Bitmap $w, $ht
$g = [Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($r2.Left, $r2.Top, 0, 0, (New-Object Drawing.Size($w, $ht)))
$dir = Split-Path -Parent $Out
if ($dir -and -not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
$bmp.Save($Out, [Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose()

# 还原原高度
[void][Gw]::SetWindowPos($h, [IntPtr]::Zero, $r2.Left, $r2.Top, $ow, $oh, 0x0006)
"CAPTURED $w x $ht (was ${ow}x${oh}, grew to $newH) -> $Out"
