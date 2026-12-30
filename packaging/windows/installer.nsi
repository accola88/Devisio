; Makes one file that installs Devisio for the current user, without administrator rights.
Unicode true
SetCompressor /SOLID lzma
!include MUI2.nsh

Name "Devisio"
OutFile "${OUT}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Devisio"
ManifestDPIAware true
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Devisio"
VIAddVersionKey "FileDescription" "Devisio Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "AGPL-3.0"

!define MUI_ICON "crates/app/icons/devisio.ico"
!define MUI_UNICON "crates/app/icons/devisio.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\devisio.exe"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "German"
!insertmacro MUI_LANGUAGE "French"
!insertmacro MUI_LANGUAGE "Spanish"
!insertmacro MUI_LANGUAGE "PortugueseBR"
!insertmacro MUI_LANGUAGE "Russian"
!insertmacro MUI_LANGUAGE "Japanese"
!insertmacro MUI_LANGUAGE "Korean"
!insertmacro MUI_LANGUAGE "TradChinese"

!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\Devisio"

; Both delete the whole folder, so no other one may be given in the command line
Function .onInit
  StrCpy $INSTDIR "$LOCALAPPDATA\Programs\Devisio"
FunctionEnd
Function un.onInit
  StrCpy $INSTDIR "$LOCALAPPDATA\Programs\Devisio"
FunctionEnd

; A running Devisio keeps its files, so it ends first
!macro END_DEVISIO
  IfFileExists "$INSTDIR\devisio.exe" 0 +3
    ExecWait '"$INSTDIR\devisio.exe" quit'
    Sleep 1500
!macroend

Section
  !insertmacro END_DEVISIO
  ; Files that a newer version no longer has must not stay
  RMDir /r "$INSTDIR"
  SetOutPath "$INSTDIR"
  File /r "${FOLDER}/*"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Devisio.lnk" "$INSTDIR\devisio.exe"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "Devisio"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\devisio.exe"
  WriteRegStr HKCU "${UNINSTALL}" "Publisher" "accola88"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
SectionEnd

; The settings and the notes of the user stay
Section "Uninstall"
  !insertmacro END_DEVISIO
  Delete "$SMPROGRAMS\Devisio.lnk"
  DeleteRegKey HKCU "${UNINSTALL}"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Devisio"
  RMDir /r "$INSTDIR"
SectionEnd
