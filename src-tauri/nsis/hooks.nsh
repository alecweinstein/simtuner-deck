; Always create the desktop shortcut. The finish page checkbox is optional and unchecked by default.
!macro NSIS_HOOK_POSTINSTALL
  Call CreateOrUpdateDesktopShortcut

  ; Sim Deck Device Test (2.15.3): Start menu entry that opens the pre-ship deck check.
  CreateShortcut "$SMPROGRAMS\Sim Deck Device Test.lnk" "$INSTDIR\${MAINBINARYNAME}.exe" "--device-test"

  ; Sim Deck Sensors (2.14.7+): temperature service for the strip tiles.
  ; "check" runs unelevated and exits 0 when the installed service already matches
  ; this build (and PawnIO 2.0+ is present), so updates without sensor changes do not
  ; prompt. Otherwise one UAC prompt runs "install" (copies the service to
  ; Program Files, installs PawnIO if missing, creates and starts the service).
  ${If} ${FileExists} "$INSTDIR\sensors\SimDeckSensors.exe"
    StrCpy $0 1
    ClearErrors
    ExecWait '"$INSTDIR\sensors\SimDeckSensors.exe" check' $0
    ${If} $0 <> 0
      DetailPrint "Installing Sim Deck Sensors service (administrator approval needed)"
      ExecShellWait "runas" "$INSTDIR\sensors\SimDeckSensors.exe" "install" SW_HIDE
      StrCpy $0 1
      ExecWait '"$INSTDIR\sensors\SimDeckSensors.exe" check' $0
      DetailPrint "Sim Deck Sensors check after install: $0"
    ${Else}
      DetailPrint "Sim Deck Sensors service is up to date"
    ${EndIf}
  ${EndIf}
!macroend

; Remove the Sim Deck Sensors service on a real uninstall (not during an update,
; where the new installer replaces it). PawnIO stays installed: it is a shared driver.
!macro NSIS_HOOK_PREUNINSTALL
  Delete "$SMPROGRAMS\Sim Deck Device Test.lnk"
  ${If} $UpdateMode <> 1
  ${AndIf} ${FileExists} "$INSTDIR\sensors\SimDeckSensors.exe"
    StrCpy $0 1
    ExecWait '"$SYSDIR\sc.exe" query SimDeckSensors' $0
    ${If} $0 = 0
      ExecShellWait "runas" "$INSTDIR\sensors\SimDeckSensors.exe" "uninstall" SW_HIDE
    ${EndIf}
  ${EndIf}
!macroend

; 2.14.2 used product name "Sim Tuner Deck", binary simtuner-deck.exe, and uninstall key
; "Sim Tuner Deck". 2.14.3 is "Sim Deck" / sim-deck.exe, so the keys differ.
; Remove the previous install, its shortcuts, and its autostart entry before installing.
!macro NSIS_HOOK_PREINSTALL
  ExecWait 'taskkill /F /IM simtuner-deck.exe' $0
  ExecWait 'taskkill /F /IM sim-deck.exe' $0

  ReadRegStr $R0 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sim Tuner Deck" "UninstallString"
  ReadRegStr $R1 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sim Tuner Deck" "InstallLocation"
  ${If} $R0 != ""
  ${AndIf} $R1 != ""
    StrCpy $R2 $R1
    StrCpy $R3 $R2 1
    ${If} $R3 == "$\""
      StrCpy $R2 $R2 "" 1
      StrCpy $R2 $R2 -1
    ${EndIf}
    ExecWait '$R0 /S _?=$R2' $0
  ${EndIf}

  Delete "$DESKTOP\Sim Tuner Deck.lnk"
  Delete "$SMPROGRAMS\Sim Tuner Deck.lnk"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Sim Tuner Deck"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Sim Tuner Deck"
  DeleteRegKey HKCU "Software\Sim Tuner\Sim Tuner Deck"
  RMDir /r "$LOCALAPPDATA\Sim Tuner Deck"
!macroend
