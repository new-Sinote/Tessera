; R3 installer hooks: uninstall keeps user files by default.
; The uninstaller removes program files only. %APPDATA%\Tessera
; (settings.json, profile.db) and CEF cache are left untouched so a
; reinstall restores the same profile. A future "remove my data"
; checkbox can opt into deleting them explicitly.

!macro customUnInstallSection
  ; Intentionally nothing beyond the default file removal:
  ; user data under %APPDATA%\Tessera is preserved (R3 done-criterion).
!macroend

!macro customUnInstall
  ; No registry or service cleanup needed: Tessera registers no
  ; services, drivers, or shell extensions.
!macroend
