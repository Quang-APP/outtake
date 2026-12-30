; Makes Outtake-Setup.exe: installs for one person, without administrator rights.
; /S is silent, as every NSIS installer; /again opens the app afterwards, which is how the app updates itself.
; A Unicode installer stub can install native x64 executables on 64-bit Windows.
Unicode true
ManifestDPIAware true
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
Name "Outtake"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\Outtake"
InstallDirRegKey HKCU "Software\Outtake" "Dir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
BrandingText " "
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Outtake"
VIAddVersionKey "FileDescription" "Outtake"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "MIT"

!define MUI_ICON "outtake.ico"
!define MUI_UNICON "outtake.ico"
!define MUI_ABORTWARNING
!define MUI_WELCOMEFINISHPAGE_BITMAP "side.bmp"
!define MUI_FINISHPAGE_RUN "$INSTDIR\outtake.exe"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Vietnamese"
LangString Open ${LANG_VIETNAMESE} "Outtake hoặc MCP đang chạy. Hãy đóng app và AI agent rồi thử lại."
LangString Open ${LANG_ENGLISH} "Outtake or its MCP server is running. Close the app and MCP host, then retry."

Var Again
!define UN "Software\Microsoft\Windows\CurrentVersion\Uninstall\Outtake"

 ; Wait until all managed payload files can be replaced before copying any file.
!macro CheckWritable file
  ${If} ${FileExists} "$INSTDIR\${file}"
    ClearErrors
    FileOpen $0 "$INSTDIR\${file}" a
    ${If} ${Errors}
      StrCpy $2 1
    ${Else}
      FileClose $0
    ${EndIf}
  ${EndIf}
!macroend
!include "${PAYLOAD_FILES}"
!macro WaitForEnd un
Function ${un}WaitForEnd
  StrCpy $1 0
  ${Do}
    StrCpy $2 0
    !insertmacro OuttakeCheckPayload
    ${If} $2 == 0
      ${ExitDo}
    ${EndIf}
    IntOp $1 $1 + 1
    ${If} $1 > 60
      ${If} ${Silent}
        SetErrorLevel 2
        Quit
      ${EndIf}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(Open)" IDRETRY more
      Quit
      more:
      StrCpy $1 0
    ${EndIf}
    Sleep 250
  ${Loop}
FunctionEnd
!macroend
!insertmacro WaitForEnd ""
!insertmacro WaitForEnd "un."

Function .onInit
  ${IfNot} ${RunningX64}
    ${IfNot} ${Silent}
      MessageBox MB_ICONSTOP "Outtake requires 64-bit Windows 10 or 11."
    ${EndIf}
    SetErrorLevel 2
    Quit
  ${EndIf}
  SetShellVarContext current
  SetRegView 64
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/again" $1
  ${If} ${Errors}
    StrCpy $Again 0
  ${Else}
    StrCpy $Again 1
  ${EndIf}
FunctionEnd

Function un.onInit
  SetShellVarContext current
  SetRegView 64
FunctionEnd

Section
  SetOutPath "$INSTDIR"
  Call WaitForEnd
  ClearErrors
  SetOverwrite on
  File /r "${PAYLOAD}/*"
  ${If} ${Errors}
    SetErrorLevel 2
    Abort
  ${EndIf}
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Outtake.lnk" "$INSTDIR\outtake.exe"
  CreateShortcut "$SMPROGRAMS\Outtake Recorder.lnk" "$INSTDIR\outtake.exe" "--record"
  WriteRegStr HKCU "Software\Outtake" "Dir" "$INSTDIR"
  ReadRegStr $0 HKCU "Software\Classes\.outtake" ""
  ${If} $0 == ""
  ${OrIf} $0 == "Outtake.Project"
    WriteRegStr HKCU "Software\Classes\.outtake" "" "Outtake.Project"
  ${EndIf}
  WriteRegStr HKCU "Software\Classes\Outtake.Project" "" "Outtake project"
  WriteRegStr HKCU "Software\Classes\Outtake.Project\DefaultIcon" "" "$INSTDIR\outtake.exe,0"
  WriteRegStr HKCU "Software\Classes\Outtake.Project\shell\open\command" "" '"$INSTDIR\outtake.exe" "%1"'
  WriteRegStr HKCU "${UN}" "DisplayName" "Outtake"
  WriteRegStr HKCU "${UN}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UN}" "DisplayIcon" "$INSTDIR\outtake.exe"
  WriteRegStr HKCU "${UN}" "Publisher" "Outtake"
  WriteRegStr HKCU "${UN}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UN}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UN}" "NoModify" 1
  WriteRegDWORD HKCU "${UN}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${UN}" "EstimatedSize" $0
  ${If} $Again == 1
    Exec '"$INSTDIR\outtake.exe"'
  ${EndIf}
SectionEnd

Section "Uninstall"
  Call un.WaitForEnd
  !insertmacro OuttakeRemovePayload
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Outtake.lnk"
  Delete "$SMPROGRAMS\Outtake Recorder.lnk"
  ReadRegStr $0 HKCU "Software\Classes\Outtake.Project\shell\open\command" ""
  ${If} $0 == '"$INSTDIR\outtake.exe" "%1"'
    DeleteRegKey HKCU "Software\Classes\Outtake.Project"
  ${EndIf}
  ReadRegStr $0 HKCU "Software\Classes\.outtake" ""
  ${If} $0 == "Outtake.Project"
    DeleteRegValue HKCU "Software\Classes\.outtake" ""
    DeleteRegKey /ifempty HKCU "Software\Classes\.outtake"
  ${EndIf}
  DeleteRegValue HKCU "Software\Outtake" "Dir"
  DeleteRegKey /ifempty HKCU "Software\Outtake"
  DeleteRegKey HKCU "${UN}"
SectionEnd
