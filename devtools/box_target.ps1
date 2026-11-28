Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$dir = $PSScriptRoot
$out = Join-Path $dir "box_text.txt"
$trace = Join-Path $dir "box_trace.txt"
Set-Content -Path $trace -Value "start" -Encoding UTF8
$f = New-Object System.Windows.Forms.Form
$f.Text = "VOICE_READBACK"
$f.Width = 780
$f.Height = 240
$f.StartPosition = "CenterScreen"
$f.TopMost = $true
$tb = New-Object System.Windows.Forms.TextBox
$tb.Multiline = $true
$tb.Dock = "Fill"
$tb.Font = New-Object System.Drawing.Font("Microsoft YaHei", 16)
$f.Controls.Add($tb)
$f.Show()
$f.Activate()
$tb.Focus()
Add-Content -Path $trace -Value ("shown handle=" + $f.Handle + " focused=" + $tb.Focused) -Encoding UTF8
$deadline = (Get-Date).AddSeconds(30)
while ((Get-Date) -lt $deadline) {
    [System.Windows.Forms.Application]::DoEvents()
    Start-Sleep -Milliseconds 50
}
$txt = $tb.Text
Add-Content -Path $trace -Value ("captured len=" + $txt.Length) -Encoding UTF8
[System.IO.File]::WriteAllText($out, $txt, (New-Object System.Text.UTF8Encoding($false)))
$f.Close()
Add-Content -Path $trace -Value "written" -Encoding UTF8