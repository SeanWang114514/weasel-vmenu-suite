# Live end-to-end check against whatever textarea Chrome currently shows.
# Isolates the two things that matter: (1) is the favorite committed, (2) by which key.
# Strategy: type digits, then press ONE probe key, then read the field via Ctrl+A/Ctrl+C.
# ASCII-only (PowerShell 5.1 reads a BOM-less Chinese .ps1 as ANSI).
param([string]$Filter = 'A,B,C,D,E,F')

Add-Type -Path 'D:\VibeCoding\输入法\DigitTest.cs'

$VK = @{ '1'=0x31; '2'=0x32; '3'=0x33; '5'=0x35; 'enter'=0x0D; 'space'=0x20; 'esc'=0x1B; 'period'=0xBE }

function FgTitle { [DG2]::ForegroundTitle() }
function ClipText {
  [DG2]::TapMod(0x11,0x41); [DG2]::TapMod(0x11,0x43); Start-Sleep -Milliseconds 400
  $x = Get-Clipboard -Raw -EA SilentlyContinue
  if ($null -eq $x) { return '<empty>' }
  return ($x -replace "`r?`n", '\n')
}
function ClearField { [DG2]::TapMod(0x11,0x41); [DG2]::Tap(0x2E); Start-Sleep -Milliseconds 300 }

$cases = @(
  @{ id='A'; keys=@('1');         probe='esc';    desc='1digit' }
  @{ id='B'; keys=@('1','3');     probe='esc';    desc='2digits13' }
  @{ id='C'; keys=@('1','3','1'); probe='enter';  desc='131+ENTER' }
  @{ id='D'; keys=@('1','3','1'); probe='space';  desc='131+SPACE' }
  @{ id='E'; keys=@('1','3','1'); probe='5';      desc='131+digit5' }
  @{ id='F'; keys=@('1','3','1'); probe='period'; desc='131+period' }
)

$want = @()
if ($Filter) { $want = @([regex]::Split($Filter, '[,;\s]+') | Where-Object { $_ -ne '' }) }

Write-Output ("foreground at start: {0}" -f (FgTitle))

foreach ($c in $cases) {
  if ($want.Count -gt 0 -and ($want -notcontains $c.id)) { continue }

  # focus + clear the textarea
  [DG2]::Focus([DG2]::FindByTitle('Google Chrome'))
  ClearField
  [DG2]::Tap(0x1B); Start-Sleep -Milliseconds 250

  foreach ($k in $c.keys) { [DG2]::Tap([byte]$VK[$k]) }
  Start-Sleep -Milliseconds 400

  # read what is in the field BEFORE the probe (should be the raw digits or the code)
  $before = ClipText
  ClearField
  [DG2]::Tap(0x1B); Start-Sleep -Milliseconds 250

  # retype and press the probe key
  foreach ($k in $c.keys) { [DG2]::Tap([byte]$VK[$k]) }
  Start-Sleep -Milliseconds 300
  [DG2]::Tap([byte]$VK[$c.probe])
  Start-Sleep -Milliseconds 500
  $after = ClipText

  Write-Output ("{0} [{1}]  typed_state=[{2}]  after_{3}=[{4}]" -f $c.id, $c.desc, $before, $c.probe, $after)
}
