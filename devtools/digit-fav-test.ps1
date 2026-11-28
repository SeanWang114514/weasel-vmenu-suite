# ASCII-only. Verifies the digit-favorite rule using two reliable signals:
#   1) vmenu-debug.log "本页" lines -> the true candidate list built by menu_filter
#   2) the pinned browser test page -> what actually got committed (screenshot mirror)
param([string]$Filter = '')

Add-Type -Path 'D:\VibeCoding\输入法\DigitTest.cs'
Add-Type -AssemblyName System.Drawing

$LOG = 'D:\rime-sandbox\vmenu-debug.log'
$OUT = 'D:\VibeCoding\输入法\shots\verify'
New-Item -ItemType Directory -Force -Path $OUT | Out-Null

$VK = @{ '1'=0x31; '2'=0x32; '3'=0x33; '5'=0x35; 'enter'=0x0D; 'space'=0x20; 'esc'=0x1B; 'period'=0xBE }

function Shot([string]$n) {
  $bmp = New-Object Drawing.Bitmap 1000,460
  $g = [Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen(190,130,0,0,(New-Object Drawing.Size(1000,460)))
  $bmp.Save("$OUT\$n.png"); $g.Dispose(); $bmp.Dispose()
}

$hwnd = [DG2]::FindByTitle('DIGIT FAV TEST')
if ($hwnd -eq [IntPtr]::Zero) { $hwnd = [DG2]::FindByTitle('Google Chrome') }
if ($hwnd -eq [IntPtr]::Zero) { Write-Output 'FAIL: test page not open'; exit 1 }
[void][DG2]::MoveWindow($hwnd, 0, 0, 1400, 800, $true)
Start-Sleep -Milliseconds 500
Write-Output ("page hwnd = {0}" -f $hwnd)

$cases = @(
  @{ id='A'; keys=@('1');         probe='esc';    desc='1digit' }
  @{ id='B'; keys=@('1','3');     probe='esc';    desc='2digits13' }
  @{ id='C'; keys=@('1','3','1'); probe='enter';  desc='131+ENTER' }
  @{ id='D'; keys=@('1','3','1'); probe='space';  desc='131+SPACE' }
  @{ id='E'; keys=@('1','3','1'); probe='5';      desc='131+digit5' }
  @{ id='F'; keys=@('1','3','1'); probe='period'; desc='131+period' }
)

# Accept "A,B,C" or "A B C"; empty means all cases.
$want = @()
if ($Filter) {
  $want = @([regex]::Split($Filter, '[,;\s]+') | Where-Object { $_ -ne '' })
}
Write-Output ("selected cases: {0}" -f ($(if ($want.Count -gt 0) { $want -join ',' } else { 'ALL' })))

foreach ($c in $cases) {
  $name = $c.id
  if ($want.Count -gt 0 -and ($want -notcontains $name)) { continue }

  [DG2]::Focus($hwnd)
  Start-Sleep -Milliseconds 300
  $fgTitle = [DG2]::ForegroundTitle()
  if ($fgTitle -notlike '*DIGIT*' -and $fgTitle -notlike '*Google Chrome*') {
    Write-Output ("  WARN focus lost, foreground = {0}" -f $fgTitle)
  }
  # Click inside the textarea (page is 1000x460; textarea sits near the top).
  $rect = [DG2]::RectOf($hwnd) -split ','
  $tx = [int]$rect[0] + 200
  $ty = [int]$rect[1] + 105
  [DG2]::ClickAt($tx, $ty)
  [DG2]::TapMod(0x11,0x41); [DG2]::Tap(0x2E); Start-Sleep -Milliseconds 350
  [DG2]::Tap(0x1B); Start-Sleep -Milliseconds 300

  $n0 = 0
  if (Test-Path $LOG) { $n0 = (Get-Content $LOG | Measure-Object -Line).Lines }

  foreach ($k in $c.keys) { [DG2]::Tap([byte]$VK[$k]) }
  Start-Sleep -Milliseconds 500
  Shot "$name-typing"

  $new = @()
  if (Test-Path $LOG) { $new = Get-Content $LOG | Select-Object -Skip $n0 }
  $cand = ($new | Select-String -Pattern '本页 page' | Select-Object -Last 1)
  $favLines = @($new | Select-String -Pattern 'fav_hit|vfav')

  [DG2]::Tap([byte]$VK[$c.probe])
  Start-Sleep -Milliseconds 700
  Shot "$name-after"

  Write-Output ("=== {0} [{1}] ===" -f $name, $c.desc)
  if ($cand) { Write-Output ("  cand: " + $cand.Line.Trim()) } else { Write-Output "  cand: (none logged)" }
  if ($favLines.Count -gt 0) { $favLines | ForEach-Object { Write-Output ("  fav: " + $_.Line.Trim()) } }
}
