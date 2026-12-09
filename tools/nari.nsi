; SPDX-License-Identifier: GPL-3.0-or-later
;
; Nari installer. Per-user on purpose: the player keeps its library in
; %APPDATA%\Nari, installs under %LOCALAPPDATA%\Programs, and never needs an
; administrator prompt for either.

Unicode true
SetCompressor /SOLID lzma
CRCCheck on
RequestExecutionLevel user

!include "MUI2.nsh"
!include "FileFunc.nsh"

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef SOURCE
  !define SOURCE "..\dist\Nari-${VERSION}-win64"
!endif
!ifndef OUTFILE
  !define OUTFILE "..\dist\Nari-${VERSION}-setup.exe"
!endif

!define APPNAME "Nari"
!define PUBLISHER "Nari"
!define REGKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Nari"
!define DATAKEY "Software\Nari"
!define UNINST "uninstall.exe"
!define MUI_ICON "${SOURCE}\resources\nari.ico"
!define MUI_UNICON "${SOURCE}\resources\nari.ico"

Name "${APPNAME} ${VERSION}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\Nari"
InstallDirRegKey HKCU "Software\Nari" "InstallDir"
BrandingText "Nari ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${APPNAME} installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "GPL-3.0-or-later"

!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\nari.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Start Nari"
!define MUI_WELCOMEPAGE_TEXT "Nari is a desktop music player.$\r$\n$\r$\nIt installs for the current user only and keeps the music library in %APPDATA%\Nari."

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Section "Nari" SecMain
  SectionIn RO

  ; Close a running copy, otherwise the executable cannot be replaced.
  nsExec::Exec 'taskkill /IM nari.exe /F'
  Pop $0

  SetOutPath "$INSTDIR"
  File /r "${SOURCE}\*.*"

  WriteUninstaller "$INSTDIR\${UNINST}"

  WriteRegStr HKCU "${DATAKEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${REGKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr HKCU "${REGKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${REGKEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${REGKEY}" "DisplayIcon" "$INSTDIR\nari.exe"
  WriteRegStr HKCU "${REGKEY}" "UninstallString" '"$INSTDIR\${UNINST}"'
  WriteRegStr HKCU "${REGKEY}" "QuietUninstallString" '"$INSTDIR\${UNINST}" /S'
  WriteRegDWORD HKCU "${REGKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${REGKEY}" "NoRepair" 1

  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${REGKEY}" "EstimatedSize" "$0"
SectionEnd

Section "Start Menu shortcut" SecSm
  SetShellVarContext current
  CreateDirectory "$SMPROGRAMS\Nari"
  CreateShortcut "$SMPROGRAMS\Nari\Nari.lnk" "$INSTDIR\nari.exe"
  CreateShortcut "$SMPROGRAMS\Nari\Uninstall Nari.lnk" "$INSTDIR\${UNINST}"
SectionEnd

Section "Desktop shortcut" SecDesktop
  SetShellVarContext current
  CreateShortcut "$DESKTOP\Nari.lnk" "$INSTDIR\nari.exe"
SectionEnd

LangString DESC_SecMain ${LANG_ENGLISH} "The player, the mpv library, the fonts and the icon."
LangString DESC_SecSm ${LANG_ENGLISH} "Add Nari to the Start menu."
LangString DESC_SecDesktop ${LANG_ENGLISH} "Add a shortcut on the desktop."

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} $(DESC_SecMain)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecSm} $(DESC_SecSm)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} $(DESC_SecDesktop)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  nsExec::Exec 'taskkill /IM nari.exe /F'
  Pop $0

  Delete "$INSTDIR\nari.exe"
  Delete "$INSTDIR\libmpv-2.dll"
  Delete "$INSTDIR\nari.ico"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\resources\*.*"
  RMDir /r "$INSTDIR\resources\fonts"
  RMDir "$INSTDIR\resources"
  Delete "$INSTDIR\${UNINST}"
  RMDir /r "$SMPROGRAMS\Nari"
  Delete "$DESKTOP\Nari.lnk"
  RMDir "$INSTDIR"

  DeleteRegKey HKCU "${REGKEY}"
  DeleteRegValue HKCU "${DATAKEY}" "InstallDir"

  ; The library and the settings survive by default; a reinstall picks them
  ; up again. Only an explicit answer removes them.
  IfFileExists "$APPDATA\Nari\*.*" 0 done
  MessageBox MB_YESNO|MB_ICONQUESTION "Keep the music library, covers and settings in %APPDATA%\Nari?$\r$\n$\r$\nChoosing No deletes the database; your music files are never touched." \
    /SD IDYES IDYES done
  RMDir /r "$APPDATA\Nari"
  done:
SectionEnd
