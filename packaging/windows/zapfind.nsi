; ZapFind installer for Windows (NSIS).
; Built in CI on windows-latest, where the release workflow installs
; NSIS with Chocolatey first (choco install nsis).
; If makensis is not available, the release workflow ships the
; portable .zip only - no installer is faked.
; SPDX-License-Identifier: Apache-2.0
!define APPNAME "ZapFind"
!ifndef VERSION
!define VERSION "0.2.0"
!endif
; makensis resolves relative paths from this script's directory, not
; from the repository root, so the workflow passes absolute paths
; with /DEXE and /DOUTFILE. The relative defaults below only work
; with /NOCD run from the repository root; always prefer the
; absolute /D form above.
!ifndef EXE
!define EXE "target\release\zapfind.exe"
!endif
!ifndef OUTFILE
!define OUTFILE "dist\ZapFind-${VERSION}-windows-x86_64-setup.exe"
!endif

Name "${APPNAME} ${VERSION}"
OutFile "${OUTFILE}"
InstallDir "$PROGRAMFILES64\${APPNAME}"
RequestExecutionLevel admin
SetCompressor /SOLID lzma

Page directory
Page instfiles

UninstPage uninstConfirm
UninstPage instfiles

Section "Install"
  SetOutPath "$INSTDIR"
  File "${EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateDirectory "$SMPROGRAMS\${APPNAME}"
  CreateShortcut "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk" "$INSTDIR\zapfind.exe"
  CreateShortcut "$SMPROGRAMS\${APPNAME}\Uninstall ${APPNAME}.lnk" "$INSTDIR\uninstall.exe"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "DisplayName" "${APPNAME} ${VERSION}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "UninstallString" "$INSTDIR\uninstall.exe"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "Publisher" "ZapFind Contributors"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "URLInfoAbout" "https://github.com/ZapHive/zapfind-desktop"
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\zapfind.exe"
  Delete "$INSTDIR\uninstall.exe"
  Delete "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk"
  Delete "$SMPROGRAMS\${APPNAME}\Uninstall ${APPNAME}.lnk"
  RMDir "$SMPROGRAMS\${APPNAME}"
  RMDir "$INSTDIR"
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}"
SectionEnd
