using System;
using System.Runtime.InteropServices;
using System.Text;

public class DG2
{
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte sc, uint f, UIntPtr e);
    [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint c, uint t);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int t, bool rr);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
    [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool f);
    [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);

    public delegate bool EnumProc(IntPtr h, IntPtr l);

    public static void Tap(byte vk)
    {
        byte sc = (byte)MapVirtualKey(vk, 0);
        keybd_event(vk, sc, 0, UIntPtr.Zero);
        System.Threading.Thread.Sleep(80);
        keybd_event(vk, sc, 2, UIntPtr.Zero);
        System.Threading.Thread.Sleep(240);
    }

    public static void TapMod(byte mod, byte vk)
    {
        byte sc = (byte)MapVirtualKey(vk, 0);
        keybd_event(mod, 0, 0, UIntPtr.Zero);
        System.Threading.Thread.Sleep(30);
        keybd_event(vk, sc, 0, UIntPtr.Zero);
        System.Threading.Thread.Sleep(50);
        keybd_event(vk, sc, 2, UIntPtr.Zero);
        System.Threading.Thread.Sleep(30);
        keybd_event(mod, 0, 2, UIntPtr.Zero);
        System.Threading.Thread.Sleep(240);
    }

    public static IntPtr FindByTitle(string t)
    {
        IntPtr res = IntPtr.Zero;
        EnumWindows((h, l) =>
        {
            if (!IsWindowVisible(h)) return true;
            var sb = new StringBuilder(300);
            GetWindowText(h, sb, 300);
            if (sb.ToString().Contains(t)) { res = h; return false; }
            return true;
        }, IntPtr.Zero);
        return res;
    }

    public static void Focus(IntPtr hwnd)
    {
        // Minimize the agent's own console window ("VP-TOP"): it sits on top and would
        // otherwise swallow the injected keys.
        IntPtr con = FindByTitle("VP-TOP");
        if (con != IntPtr.Zero) ShowWindow(con, 6);   // SW_MINIMIZE

        IntPtr fg = GetForegroundWindow();
        uint pid;
        uint tid = GetWindowThreadProcessId(fg, out pid);
        uint my = GetCurrentThreadId();
        AttachThreadInput(tid, my, true);
        ShowWindow(hwnd, 9);      // SW_RESTORE
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        AttachThreadInput(tid, my, false);

        keybd_event(0x12, 0, 0, UIntPtr.Zero);   // ALT unlock trick
        System.Threading.Thread.Sleep(40);
        keybd_event(0x12, 0, 2, UIntPtr.Zero);
        System.Threading.Thread.Sleep(80);
        SetForegroundWindow(hwnd);
        System.Threading.Thread.Sleep(450);
    }

    // Click at absolute screen coords (to place the caret in the textarea, since the
    // browser may have focus in the address bar).
    public static void ClickAt(int x, int y)
    {
        SetCursorPos(x, y);
        System.Threading.Thread.Sleep(150);
        mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
        System.Threading.Thread.Sleep(60);
        mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
        System.Threading.Thread.Sleep(350);
    }

    public static string RectOf(IntPtr h)
    {
        R r;
        GetWindowRect(h, out r);
        return r.L + "," + r.T + "," + r.Rr + "," + r.B;
    }

    public struct R { public int L, T, Rr, B; }

    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);

    public static string ForegroundTitle()
    {
        var sb = new StringBuilder(300);
        GetWindowText(GetForegroundWindow(), sb, 300);
        return sb.ToString();
    }
}
