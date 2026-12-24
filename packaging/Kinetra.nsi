Unicode True
RequestExecutionLevel user
!include "MUI2.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!define APPKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Kinetra"
!define APPICON "..\assets\ui\kinetra.ico"
Name "Кинетра"
OutFile "..\output\Kinetra-Setup-${VERSION}-win64.exe"
InstallDir "$LOCALAPPDATA\Programs\Kinetra"
InstallDirRegKey HKCU "${APPKEY}" "InstallLocation"
SetCompressor /SOLID lzma
SetCompressorDictSize 16
SetDatablockOptimize on
CRCCheck force
ManifestDPIAware true
VIProductVersion "${NUMERIC}"
VIAddVersionKey "ProductName" "Кинетра"
VIAddVersionKey "FileDescription" "Установщик Кинетры"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Kinetra"
BrandingText "Кинетра  ${VERSION}    •    Windows x64"
!define MUI_ICON "${APPICON}"
!define MUI_UNICON "${APPICON}"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "Установка Кинетры"
!define MUI_WELCOMEPAGE_TEXT "Версия ${VERSION} для Windows x64.$\r$\n$\r$\nПрограмма установится для текущего пользователя. Если Кинетра уже установлена, её можно обновить в той же папке.$\r$\n$\r$\nСохраните открытые проекты и закройте Кинетру перед продолжением."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\Kinetra.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Запустить Кинетру"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Russian"

Var portable
Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "Нужна 64-разрядная версия Windows." /SD IDOK
    Abort
  ${EndIf}
  SetShellVarContext current
  SetRegView 64
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/PORTABLE" $1
  ${IfNot} ${Errors}
    StrCpy $portable "1"
  ${EndIf}
FunctionEnd

!macro CloseFirst
  check:
  IfFileExists "$INSTDIR\Kinetra.exe" 0 done
  ClearErrors
  FileOpen $0 "$INSTDIR\Kinetra.exe" a
  IfErrors locked
  FileClose $0
  Goto done
  locked:
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Закройте Кинетру и нажмите «Повторить»." /SD IDCANCEL IDRETRY check
  SetErrorLevel 1
  Abort
  done:
!macroend

Section "Кинетра"
  !insertmacro CloseFirst
  SetOutPath "$INSTDIR"
  ; Unpack before replacing the previous executable.
  File /oname=Kinetra.new "${PAYLOAD}\Kinetra.exe"
  File "${APPICON}"
  File /r "${PAYLOAD}\licenses"
  ; Never replace the user's edits to the bundled examples.
  SetOverwrite off
  File "${PAYLOAD}\*.sldrcad"
  File "${PAYLOAD}\step-stl-block.stl"
  File "${PAYLOAD}\step-stl.md"
  ; Keep multi-file projects together. Do not mix samples into an existing project.
  ${IfNot} ${FileExists} "$INSTDIR\Общие параметры\*.*"
    File /r "${PAYLOAD}\Общие параметры"
  ${EndIf}
  ${IfNot} ${FileExists} "$INSTDIR\Сборка\*.*"
    File /r "${PAYLOAD}\Сборка"
  ${EndIf}
  SetOverwrite on
  ClearErrors
  IfFileExists "$INSTDIR\Kinetra.exe" 0 activate
  Rename "$INSTDIR\Kinetra.exe" "$INSTDIR\Kinetra.previous"
  IfErrors failed
  activate:
  Rename "$INSTDIR\Kinetra.new" "$INSTDIR\Kinetra.exe"
  IfErrors rollback
  Delete "$INSTDIR\Kinetra.previous"
  WriteUninstaller "$INSTDIR\Uninstall-Kinetra.exe"
  ${If} $portable != "1"
    CreateShortcut "$SMPROGRAMS\Кинетра.lnk" "$INSTDIR\Kinetra.exe" "" "$INSTDIR\kinetra.ico"
    CreateShortcut "$DESKTOP\Кинетра.lnk" "$INSTDIR\Kinetra.exe" "" "$INSTDIR\kinetra.ico"
    WriteRegStr HKCU "${APPKEY}" "DisplayName" "Кинетра"
    WriteRegStr HKCU "${APPKEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${APPKEY}" "DisplayIcon" "$INSTDIR\kinetra.ico"
    WriteRegStr HKCU "${APPKEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${APPKEY}" "UninstallString" '$\"$INSTDIR\Uninstall-Kinetra.exe$\"'
    WriteRegStr HKCU "${APPKEY}" "URLInfoAbout" "https://github.com/roboticsRays/kinetra"
    WriteRegDWORD HKCU "${APPKEY}" "NoModify" 1
    WriteRegDWORD HKCU "${APPKEY}" "NoRepair" 1
  ${EndIf}
  Goto installed
  rollback:
  Rename "$INSTDIR\Kinetra.previous" "$INSTDIR\Kinetra.exe"
  failed:
  Delete "$INSTDIR\Kinetra.new"
  MessageBox MB_ICONSTOP "Не удалось заменить Kinetra.exe. Закройте программу и повторите установку." /SD IDOK
  SetErrorLevel 1
  Abort
  installed:
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  SetRegView 64
  !insertmacro CloseFirst
  ReadRegStr $0 HKCU "${APPKEY}" "InstallLocation"
  ${If} $0 == $INSTDIR
    Delete "$SMPROGRAMS\Кинетра.lnk"
    Delete "$DESKTOP\Кинетра.lnk"
    DeleteRegKey HKCU "${APPKEY}"
  ${EndIf}
  Delete "$INSTDIR\Kinetra.exe"
  Delete "$INSTDIR\kinetra.ico"
  !include "${CLEANUP}"
  Delete "$INSTDIR\Uninstall-Kinetra.exe"
  RMDir "$INSTDIR"
SectionEnd
