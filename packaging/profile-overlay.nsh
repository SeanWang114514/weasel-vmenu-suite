; profile-overlay.nsh —— 改版配置覆盖写入
; NSIS 的 SetOutPath/File 在编译期决定安装路径，不能用运行时 $R7，
; 故先把配置装到 $INSTDIR\profile，再用 PowerShell 复制到真实用户目录。

!include "FileFunc.nsh"
!include "LogicLib.nsh"

; 用户自己维护、升级时绝不能覆盖的文件（设置值 + 个人词典/短语/剪贴板）
!define PROFILE_KEEP_XF "favorites.dict.yaml mydict.dict.yaml custom_phrase.txt clipboard-cache.txt voice-settings.txt vmenu-settings.txt grid-settings.txt candidate-settings.txt fuzzy-settings.txt smart-punct-settings.txt"

Function InstallProfileOverlay
  ; $R7 = 真实用户 Rime 目录（读注册表，回落到 %APPDATA%\Rime）
  StrCpy $R7 ""
  ReadRegStr $R7 HKCU "Software\Rime\Weasel" "RimeUserDir"
  StrCmp $R7 "" 0 +2
    StrCpy $R7 "$APPDATA\Rime"

  ; 备份旧配置（目录名带版本 + 时间戳，重复升级不会互相覆盖）
  ${GetTime} "" "L" $0 $1 $2 $3 $4 $5 $6
  StrCpy $R3 "$R7\weasel-backup-pre-${PRODUCT_VERSION}-$0$1$2-$3$4$5"
  IfFileExists "$R7\*.yaml" 0 no_backup
    CreateDirectory "$R3"
    CreateDirectory "$R3\lua"
    CopyFiles /SILENT "$R7\*.yaml" $R3
    CopyFiles /SILENT "$R7\*.txt" $R3
    CopyFiles /SILENT "$R7\lua\*.lua" "$R3\lua"
  no_backup:

  ; 配置已更换，旧编译产物必须丢弃
  RMDir /r "$R7\build"

  ; 复制（robocopy /E 含子目录，/IS 覆盖同名，/R:1 /W:1 不无限重试，
  ; /XF 保护用户设置与个人词典；返回码 <8 视为成功）
  ExecWait '"$SYSDIR\robocopy.exe" "$INSTDIR\profile" "$R7" /E /IS /R:1 /W:1 /XF ${PROFILE_KEEP_XF} /NFL /NDL /NJH /NJS /NP' $0
  StrCmp $0 8 0 +3
    MessageBox MB_ICONEXCLAMATION "profile 复制部分失败（robocopy 返回 $0）"
FunctionEnd
