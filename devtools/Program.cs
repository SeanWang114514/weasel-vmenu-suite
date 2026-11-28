using System.Diagnostics;
using System.Reflection;
using System.Text;

namespace RimeDictionaryManager;

internal static class Program
{
    [STAThread]
    private static int Main()
    {
        string? scriptPath = null;
        try
        {
            var resourceName = "RimeDictionaryManager.dict-manager.ps1";
            using var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream(resourceName)
                ?? throw new InvalidOperationException("Embedded PowerShell script was not found.");

            var tempRoot = Path.Combine(Path.GetTempPath(), "RimeDictionaryManager", Environment.ProcessId.ToString());
            Directory.CreateDirectory(tempRoot);
            scriptPath = Path.Combine(tempRoot, "dict-manager.ps1");
            using (var file = File.Create(scriptPath))
                stream.CopyTo(file);

            var psi = new ProcessStartInfo
            {
                FileName = Environment.GetEnvironmentVariable("WINDIR") is { } windir
                    ? Path.Combine(windir, "System32", "WindowsPowerShell", "v1.0", "powershell.exe")
                    : "powershell.exe",
                UseShellExecute = false,
                CreateNoWindow = true,
                WindowStyle = ProcessWindowStyle.Hidden,
                Arguments = "-NoLogo -NoProfile -ExecutionPolicy Bypass -STA -File " + Quote(scriptPath),
                WorkingDirectory = AppContext.BaseDirectory,
            };

            using var child = Process.Start(psi) ?? throw new InvalidOperationException("PowerShell could not be started.");
            child.WaitForExit();
            return child.ExitCode;
        }
        catch (Exception ex)
        {
            try
            {
                System.Windows.Forms.MessageBox.Show(
                    ex.Message,
                    "Rime 个人词库管理器",
                    System.Windows.Forms.MessageBoxButtons.OK,
                    System.Windows.Forms.MessageBoxIcon.Error);
            }
            catch { }
            return 1;
        }
        finally
        {
            if (scriptPath is not null)
            {
                try { File.Delete(scriptPath); } catch { }
                try { Directory.Delete(Path.GetDirectoryName(scriptPath)!, true); } catch { }
            }
        }
    }

    private static string Quote(string path) => "\"" + path.Replace("\"", "\\\"") + "\"";
}
