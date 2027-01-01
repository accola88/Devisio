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

LangString IN_USE ${LANG_ENGLISH} "Devisio is still in use, for example by an AI program such as Claude Desktop. Please close that program and try again."
LangString IN_USE ${LANG_GERMAN} "Devisio wird noch benutzt, etwa von einem KI-Programm wie Claude Desktop. Bitte schließe dieses Programm und versuche es noch einmal."
LangString IN_USE ${LANG_FRENCH} "Devisio est encore utilisé, par exemple par un programme d'IA comme Claude Desktop. Fermez ce programme, puis réessayez."
LangString IN_USE ${LANG_SPANISH} "Devisio todavía está en uso, por ejemplo por un programa de IA como Claude Desktop. Cierra ese programa e inténtalo de nuevo."
LangString IN_USE ${LANG_PORTUGUESEBR} "O Devisio ainda está em uso, por exemplo por um programa de IA como o Claude Desktop. Feche esse programa e tente novamente."
LangString IN_USE ${LANG_RUSSIAN} "Devisio ещё используется, например программой ИИ, такой как Claude Desktop. Закройте её и попробуйте снова."
LangString IN_USE ${LANG_JAPANESE} "Devisioは、Claude DesktopなどのAIプログラムでまだ使用中です。そのプログラムを閉じてから、もう一度お試しください。"
LangString IN_USE ${LANG_KOREAN} "Claude Desktop 같은 AI 프로그램이 아직 Devisio를 사용 중입니다. 해당 프로그램을 닫고 다시 시도하세요."
LangString IN_USE ${LANG_TRADCHINESE} "Devisio 仍在使用中，例如被 Claude Desktop 這類 AI 程式使用。請關閉該程式後再試一次。"

; A running Devisio keeps its files, so it ends first. Nothing is deleted while another program still uses it
!macro END_DEVISIO
  IfFileExists "$INSTDIR\devisio.exe" 0 free
  ExecWait '"$INSTDIR\devisio.exe" quit'
  again:
  StrCpy $0 0
  wait:
  ClearErrors
  ; Windows lets no one write to a program that runs
  FileOpen $1 "$INSTDIR\devisio.exe" a
  IfErrors 0 closed
  Sleep 250
  IntOp $0 $0 + 1
  IntCmp $0 20 0 wait 0
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(IN_USE)" /SD IDCANCEL IDRETRY again
  SetErrorLevel 1
  Quit
  closed:
  FileClose $1
  free:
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
  RMDir /r "$INSTDIR"
  Delete "$SMPROGRAMS\Devisio.lnk"
  ; The entry can also be that of a Devisio in another folder
  ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Devisio"
  StrCmp $0 '"$INSTDIR\devisio.exe"' 0 +2
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Devisio"
  ; Last, so that a failed try can be repeated
  DeleteRegKey HKCU "${UNINSTALL}"
SectionEnd
