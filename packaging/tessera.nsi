; Tessera 0.1 installer (NSIS, per-user).
; Packages the sandbox bundle produced by scripts/bundle-sandbox.ps1
; (CEF bootstrap exe + client DLL + runtime + bundled uBO Lite +
; Prism sidecar). Build with scripts/build-installer.ps1.

Unicode True
!include "MUI2.nsh"
!include "LogicLib.nsh"

!define APPNAME "Tessera"
!define APPVERSION "0.1.0"
!define PUBLISHER "Tessera contributors"
!define BUNDLE_DIR "..\prototype\tessera-gpui\target\bundled-release"
!define ICON_FILE "..\assets\app.ico"

Name "${APPNAME} ${APPVERSION}"
OutFile "..\dist\Tessera-0.1.0-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Tessera"
InstallDirRegKey HKCU "Software\Tessera" "InstallDir"
RequestExecutionLevel user
ShowInstDetails show
ShowUninstDetails show

!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\tessera_gpui.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Launch Tessera"
!define MUI_ICON "${ICON_FILE}"
!define MUI_UNICON "${ICON_FILE}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

VIProductVersion "0.1.0.0"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "ProductVersion" "${APPVERSION}"
VIAddVersionKey "FileVersion" "${APPVERSION}"
VIAddVersionKey "CompanyName" "${PUBLISHER}"
VIAddVersionKey "FileDescription" "Tessera installer"

Section "Tessera" SecMain
  SetOutPath "$INSTDIR"

  ; Stop a running copy first (single-instance mutex would block
  ; overwriting the exe/DLL); release its profile lock gracefully.
  DetailPrint "Stopping any running Tessera..."
  nsExec::ExecToLog 'taskkill /IM tessera_gpui.exe /F'
  Sleep 600

  DetailPrint "Installing ${APPNAME} ${APPVERSION} to $INSTDIR"
  File /r "${BUNDLE_DIR}\*.*"
  ; Never ship logs or debug symbols.
  Delete "$INSTDIR\debug.log"
  Delete "$INSTDIR\tessera_gpui.pdb"
  Delete "$INSTDIR\crashpad_handler.exe"

  WriteRegStr HKCU "Software\Tessera" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Tessera" "Version" "${APPVERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Tessera" \
    "DisplayName" "${APPNAME} ${APPVERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Tessera" \
    "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Tessera" \
    "DisplayIcon" "$INSTDIR\tessera_gpui.exe"
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Tessera" \
    "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Tessera" \
    "NoRepair" 1

  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateDirectory "$SMPROGRAMS\Tessera"
  ; Icon source is the installed EXE (compile-time ${ICON_FILE} would
  ; store a broken relative path that Explorer cannot resolve). The
  ; bundle EXE carries the Tessera icon resources (group 32512).
  CreateShortcut "$SMPROGRAMS\Tessera\Tessera.lnk" "$INSTDIR\tessera_gpui.exe" "" "$INSTDIR\tessera_gpui.exe" 0
  CreateShortcut "$DESKTOP\Tessera.lnk" "$INSTDIR\tessera_gpui.exe" "" "$INSTDIR\tessera_gpui.exe" 0

  ; Invalidate Explorer icon/thumbnail caches so the new icon shows
  ; immediately (SHCNE_ASSOCCHANGED = 0x08000000, SHCNF_IDLIST = 0).
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

Section "Uninstall"
  DetailPrint "Removing Tessera from $INSTDIR (profile data in %APPDATA%\Tessera is kept)"
  nsExec::ExecToLog 'taskkill /IM tessera_gpui.exe /F'
  Sleep 600
  RMDir /r "$INSTDIR"
  Delete "$SMPROGRAMS\Tessera\Tessera.lnk"
  RMDir "$SMPROGRAMS\Tessera"
  Delete "$DESKTOP\Tessera.lnk"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Tessera"
  ; Keep Software\Tessera\InstallDir only if the same dir is reused;
  ; removing it is harmless for per-user installs.
  DeleteRegKey HKCU "Software\Tessera"
SectionEnd
