; WandWerk – Windows-Installer (NSIS 3, Unicode)
;
; Bauen: installer/build.sh  (oder von Hand:)
;   makensis -DVERSION=1.0.0 -DEXE=<Pfad>/WandWerk.exe -DLIZENZEN=<Pfad>/LIZENZEN.txt -DOUT=<Ziel>/WandWerk-Setup-1.0.0.exe installer/wandwerk.nsi
;
; Installiert pro Benutzer (ohne Administratorrechte) nach %LOCALAPPDATA%\Programs\WandWerk.
; Fehlen die Microsoft PowerToys, werden sie auf Wunsch (vorausgewählt) mitinstalliert – geladen wird
; dabei immer die aktuelle Version von Microsoft (siehe powertoys.ps1).
;
; Schalter:
;   /S               still
;   /UPDATE=tray     automatisches Update: danach unsichtbar im Infobereich starten
;   /UPDATE=show     automatisches Update: danach mit Fenster starten
;   /POWERTOYS=0|1   PowerToys nicht / auf jeden Fall mitinstallieren (für die stille Installation)

Unicode true
SetCompressor /SOLID lzma
RequestExecutionLevel user
ManifestDPIAware true

!ifndef VERSION
  !error "VERSION fehlt (-DVERSION=x.y.z)"
!endif
!ifndef EXE
  !error "EXE fehlt (-DEXE=Pfad zur WandWerk.exe)"
!endif
!ifndef OUT
  !define OUT "WandWerk-Setup-${VERSION}.exe"
!endif

!define APP    "WandWerk"
!define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\WandWerk"
!define RUNKEY "Software\Microsoft\Windows\CurrentVersion\Run"

Name "${APP}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\${APP}"
InstallDirRegKey HKCU "${UNINST}" "InstallLocation"
BrandingText "${APP} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=0 "ProductName" "${APP}"
VIAddVersionKey /LANG=0 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=0 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=0 "FileDescription" "${APP} Setup"
VIAddVersionKey /LANG=0 "LegalCopyright" ""

!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!include "Sections.nsh"
!include "x64.nsh"

!define MUI_ICON   "..\res\wandwerk.ico"
!define MUI_UNICON "..\res\wandwerk.ico"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\WandWerk.exe"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_COMPONENTS
!insertmacro MUI_UNPAGE_INSTFILES

; Englisch zuerst: gilt, wenn Windows weder Deutsch noch Englisch spricht
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "German"

LangString TxtProgram    ${LANG_GERMAN}  "WandWerk"
LangString TxtProgram    ${LANG_ENGLISH} "WandWerk"
LangString TxtPT         ${LANG_GERMAN}  "Microsoft PowerToys"
LangString TxtPT         ${LANG_ENGLISH} "Microsoft PowerToys"
LangString TxtStartMenu  ${LANG_GERMAN}  "Verknüpfung im Startmenü"
LangString TxtStartMenu  ${LANG_ENGLISH} "Start menu shortcut"
LangString TxtDesktop    ${LANG_GERMAN}  "Verknüpfung auf dem Desktop"
LangString TxtDesktop    ${LANG_ENGLISH} "Desktop shortcut"
LangString TxtAuto       ${LANG_GERMAN}  "Mit Windows starten"
LangString TxtAuto       ${LANG_ENGLISH} "Start with Windows"
LangString TxtPTDesc     ${LANG_GERMAN}  "Kostenlose Windows-Werkzeuge von Microsoft (FancyZones, PowerToys Run, Light Switch …), mit denen WandWerk zusammenarbeitet. Wird aus dem Internet geladen (mehrere hundert MB) und dauert einige Minuten."
LangString TxtPTDesc     ${LANG_ENGLISH} "Free Windows utilities by Microsoft (FancyZones, PowerToys Run, Light Switch …) that WandWerk works with. Downloaded from the internet (several hundred MB), takes a few minutes."
LangString TxtPTHave     ${LANG_GERMAN}  "Microsoft PowerToys (bereits installiert)"
LangString TxtPTHave     ${LANG_ENGLISH} "Microsoft PowerToys (already installed)"
LangString TxtPTRun      ${LANG_GERMAN}  "PowerToys werden geladen und installiert – das dauert einige Minuten …"
LangString TxtPTRun      ${LANG_ENGLISH} "Downloading and installing PowerToys – this takes a few minutes …"
LangString TxtPTFail     ${LANG_GERMAN}  "Die PowerToys konnten nicht installiert werden (keine Internetverbindung oder von der IT gesperrt?).$\r$\n$\r$\nWandWerk ist trotzdem vollständig installiert. Download-Seite der PowerToys jetzt öffnen?"
LangString TxtPTFail     ${LANG_ENGLISH} "PowerToys could not be installed (no internet connection or blocked by IT?).$\r$\n$\r$\nWandWerk itself is fully installed. Open the PowerToys download page now?"
LangString TxtAutoDesc   ${LANG_GERMAN}  "Unsichtbar im Infobereich – nötig, damit Diashow und Monitorwechsel nach der Anmeldung funktionieren."
LangString TxtAutoDesc   ${LANG_ENGLISH} "Hidden in the notification area – needed for slideshows and monitor changes after sign-in."
LangString TxtRunning    ${LANG_GERMAN}  "WandWerk läuft noch.$\r$\n$\r$\nBitte WandWerk beenden (Infobereich neben der Uhr: Rechtsklick → Beenden) und dann „Wiederholen“ wählen."
LangString TxtRunning    ${LANG_ENGLISH} "WandWerk is still running.$\r$\n$\r$\nPlease quit WandWerk (notification area next to the clock: right-click → Quit) and then choose “Retry”."
LangString TxtOld        ${LANG_GERMAN}  "WandWerk benötigt ein 64-Bit-Windows 10 oder neuer."
LangString TxtOld        ${LANG_ENGLISH} "WandWerk needs 64-bit Windows 10 or later."
LangString TxtProgramUn  ${LANG_GERMAN}  "WandWerk entfernen"
LangString TxtProgramUn  ${LANG_ENGLISH} "Remove WandWerk"
LangString TxtRemoveData ${LANG_GERMAN}  "Auch Profile und Einstellungen löschen"
LangString TxtRemoveData ${LANG_ENGLISH} "Also delete profiles and settings"

Var Update    ; "", "tray" oder "show"
Var HavePT    ; 1 = PowerToys sind installiert

; Eine laufende EXE lässt sich nicht zum Schreiben öffnen – daran wird erkannt, ob WandWerk noch läuft.
; Still (Update): bis zu 60 s warten, sonst nachfragen.
!macro WaitForClose un
Function ${un}WaitForClose
  ${IfNot} ${FileExists} "$INSTDIR\WandWerk.exe"
    Return
  ${EndIf}
  StrCpy $8 0
  retry:
  ClearErrors
  FileOpen $9 "$INSTDIR\WandWerk.exe" a
  ${If} ${Errors}
    ${If} ${Silent}
      IntOp $8 $8 + 1
      ${If} $8 > 120
        SetErrorLevel 2
        Abort
      ${EndIf}
      Sleep 500
      Goto retry
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(TxtRunning)" IDRETRY retry
    Abort
  ${EndIf}
  FileClose $9
FunctionEnd
!macroend
!insertmacro WaitForClose ""
!insertmacro WaitForClose "un."

Section "!$(TxtProgram)" SecProgram
  SectionIn RO
  Call WaitForClose
  SetOutPath "$INSTDIR"
  File "/oname=WandWerk.exe" "${EXE}"
  File "/oname=LIZENZEN.txt" "${LIZENZEN}"
  WriteUninstaller "$INSTDIR\Deinstallieren.exe"

  WriteRegStr   HKCU "${UNINST}" "DisplayName"     "${APP}"
  WriteRegStr   HKCU "${UNINST}" "DisplayVersion"  "${VERSION}"
  WriteRegStr   HKCU "${UNINST}" "DisplayIcon"     "$INSTDIR\WandWerk.exe"
  WriteRegStr   HKCU "${UNINST}" "Publisher"       "Sven Kaester"
  WriteRegStr   HKCU "${UNINST}" "InstallLocation" "$INSTDIR"
  WriteRegStr   HKCU "${UNINST}" "UninstallString" '"$INSTDIR\Deinstallieren.exe"'
  WriteRegStr   HKCU "${UNINST}" "QuietUninstallString" '"$INSTDIR\Deinstallieren.exe" /S'
  WriteRegDWORD HKCU "${UNINST}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINST}" "EstimatedSize" "$0"

  ; Adressen „wandwerk:…“ (Keyboard Manager, Skripte)
  WriteRegStr HKCU "Software\Classes\wandwerk" "" "URL:WandWerk"
  WriteRegStr HKCU "Software\Classes\wandwerk" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\wandwerk\shell\open\command" "" '"$INSTDIR\WandWerk.exe" "%1"'
SectionEnd

Section "$(TxtStartMenu)" SecStartMenu
  CreateShortCut "$SMPROGRAMS\WandWerk.lnk" "$INSTDIR\WandWerk.exe"
SectionEnd

Section /o "$(TxtDesktop)" SecDesktop
  CreateShortCut "$DESKTOP\WandWerk.lnk" "$INSTDIR\WandWerk.exe"
SectionEnd

Section "$(TxtAuto)" SecAuto
  WriteRegStr HKCU "${RUNKEY}" "WandWerk" '"$INSTDIR\WandWerk.exe" --tray'
SectionEnd

; Zuletzt: Scheitert der Download, ist WandWerk schon vollständig installiert
Section "$(TxtPT)" SecPowerToys
  DetailPrint "$(TxtPTRun)"
  InitPluginsDir
  File "/oname=$PLUGINSDIR\powertoys.ps1" "powertoys.ps1"
  ; 64-Bit-PowerShell verwenden (dieses Setup ist ein 32-Bit-Programm)
  ${DisableX64FSRedirection}
  nsExec::ExecToLog '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$PLUGINSDIR\powertoys.ps1"'
  Pop $0
  ${EnableX64FSRedirection}
  ${If} $0 != "0"
    MessageBox MB_YESNO|MB_ICONINFORMATION "$(TxtPTFail)" /SD IDNO IDNO pt_done
    ExecShell "open" "https://github.com/microsoft/PowerToys/releases/latest"
    pt_done:
  ${EndIf}
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecPowerToys} "$(TxtPTDesc)"
  !insertmacro MUI_DESCRIPTION_TEXT ${SecAuto} "$(TxtAutoDesc)"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; PowerToys hinterlegen ihren Installationsumfang unter Software\Classes\powertoys (Benutzer oder Computer)
Function DetectPowerToys
  StrCpy $HavePT 0
  SetRegView 64
  ReadRegStr $0 HKCU "Software\Classes\powertoys" "InstallScope"
  ReadRegStr $1 HKLM "Software\Classes\powertoys" "InstallScope"
  SetRegView lastused
  ${If} "$0$1" != ""
    StrCpy $HavePT 1
  ${EndIf}
FunctionEnd

Function .onInit
  System::Call 'kernel32::CreateMutex(p 0, i 0, t "WandWerkSetup") p .r1 ?e'
  Pop $R0
  ${If} $R0 == 183
    Abort
  ${EndIf}
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "$(TxtOld)" /SD IDOK
    Abort
  ${EndIf}

  ${GetParameters} $R1
  ClearErrors
  ${GetOptions} $R1 "/UPDATE=" $Update

  ; Bei einer erneuten Installation die bisherige Wahl übernehmen
  ReadRegStr $0 HKCU "${UNINST}" "InstallLocation"
  ${If} $0 != ""
    ReadRegStr $1 HKCU "${RUNKEY}" "WandWerk"
    ${If} $1 == ""
      !insertmacro UnselectSection ${SecAuto}
    ${EndIf}
    ${IfNot} ${FileExists} "$SMPROGRAMS\WandWerk.lnk"
      !insertmacro UnselectSection ${SecStartMenu}
    ${EndIf}
  ${EndIf}

  Call DetectPowerToys
  ${If} $HavePT == 1
    !insertmacro UnselectSection ${SecPowerToys}
    !insertmacro SetSectionFlag ${SecPowerToys} ${SF_RO}
    SectionSetText ${SecPowerToys} "$(TxtPTHave)"
  ${ElseIf} $Update != ""
    ; Automatische Updates laden nie ungefragt etwas nach
    !insertmacro UnselectSection ${SecPowerToys}
  ${EndIf}
  ClearErrors
  ${GetOptions} $R1 "/POWERTOYS=" $0
  ${IfNot} ${Errors}
    ${If} $0 == "0"
      !insertmacro UnselectSection ${SecPowerToys}
    ${ElseIf} $HavePT == 0
      !insertmacro SelectSection ${SecPowerToys}
    ${EndIf}
  ${EndIf}
FunctionEnd

Function .onInstSuccess
  ${If} $Update == "show"
    Exec '"$INSTDIR\WandWerk.exe"'
  ${ElseIf} $Update != ""
    Exec '"$INSTDIR\WandWerk.exe" --tray'
  ${EndIf}
FunctionEnd

; ---------- Deinstallation ----------

Function un.onInit
  ReadRegStr $0 HKCU "${UNINST}" "InstallLocation"
  ${If} $0 != ""
    StrCpy $INSTDIR $0
  ${EndIf}
FunctionEnd

; PowerToys bleiben installiert – sie sind ein eigenständiges Programm.
Section "un.$(TxtProgramUn)" UnSecProgram
  SectionIn RO
  Call un.WaitForClose
  Delete "$INSTDIR\WandWerk.exe"
  Delete "$INSTDIR\LIZENZEN.txt"
  Delete "$INSTDIR\Deinstallieren.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\WandWerk.lnk"
  Delete "$DESKTOP\WandWerk.lnk"
  Delete "$SMPROGRAMS\WandWerk Profile\*.lnk"
  RMDir "$SMPROGRAMS\WandWerk Profile"
  DeleteRegValue HKCU "${RUNKEY}" "WandWerk"
  DeleteRegKey HKCU "Software\Classes\wandwerk"
  DeleteRegKey HKCU "${UNINST}"
SectionEnd

Section /o "un.$(TxtRemoveData)" UnSecData
  ; Fertige Bilder (…\Local\WandWerk) bleiben, solange Windows sie als Hintergrund zeigt
  RMDir /r "$APPDATA\WandWerk"
SectionEnd
