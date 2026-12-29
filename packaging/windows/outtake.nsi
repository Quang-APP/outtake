; Makes Outtake-Setup.exe: installs for one person, without administrator rights.
; /S is silent, as every NSIS installer; /again opens the app afterwards, which is how the app updates itself.
Target amd64-unicode
ManifestDPIAware true
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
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
!insertmacro MUI_LANGUAGE "Vietnamese"
!insertmacro MUI_LANGUAGE "English"
LangString Open ${LANG_VIETNAMESE} "Outtake hoặc MCP đang chạy. Hãy đóng app và AI agent rồi thử lại."
LangString Open ${LANG_ENGLISH} "Outtake or its MCP server is running. Close the app and MCP host, then retry."

Var Again
!define UN "Software\Microsoft\Windows\CurrentVersion\Uninstall\Outtake"

 ; Wait until all three executables can be replaced, before copying any file.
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
!macro WaitForEnd un
Function ${un}WaitForEnd
  StrCpy $1 0
  ${Do}
    StrCpy $2 0
    !insertmacro CheckWritable "outtake.exe"
    !insertmacro CheckWritable "outtake-mcp.exe"
    !insertmacro CheckWritable "outtake-mcp-media.exe"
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
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/again" $1
  ${If} ${Errors}
    StrCpy $Again 0
  ${Else}
    StrCpy $Again 1
  ${EndIf}
FunctionEnd

Section
  SetOutPath "$INSTDIR"
  Call WaitForEnd
  File "/oname=outtake.exe" "${EXE}"
  File "/oname=outtake-mcp.exe" "${MCP}"
  File "/oname=outtake-mcp-media.exe" "${MCPMEDIA}"
  File "/oname=MCP.md" "${MCPDOC}"
  File "${DLLS}\*.dll"
  File "/oname=licenses.txt" "${LICENSES}"
!ifdef HEAR
  RMDir /r "$INSTDIR\hear"
  SetOutPath "$INSTDIR\hear"
  File "${HEAR}\*.*"
  SetOutPath "$INSTDIR"
!endif
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Outtake.lnk" "$INSTDIR\outtake.exe"
  CreateShortcut "$SMPROGRAMS\Outtake Recorder.lnk" "$INSTDIR\outtake.exe" "--record"
  WriteRegStr HKCU "Software\Outtake" "Dir" "$INSTDIR"
  WriteRegStr HKCU "Software\Classes\.outtake" "" "Outtake.Project"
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
  Delete "$INSTDIR\outtake.exe"
  Delete "$INSTDIR\outtake-mcp.exe"
  Delete "$INSTDIR\outtake-mcp-media.exe"
  Delete "$INSTDIR\MCP.md"
  Delete "$INSTDIR\licenses.txt"
  Delete "$INSTDIR\avcodec-62.dll"
  Delete "$INSTDIR\avfilter-11.dll"
  Delete "$INSTDIR\avformat-62.dll"
  Delete "$INSTDIR\avutil-60.dll"
  Delete "$INSTDIR\swresample-6.dll"
  Delete "$INSTDIR\swscale-9.dll"
  Delete "$INSTDIR\uninstall.exe"
  RMDir /r "$INSTDIR\hear"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Outtake.lnk"
  Delete "$SMPROGRAMS\Outtake Recorder.lnk"
  DeleteRegKey HKCU "Software\Classes\Outtake.Project"
  DeleteRegKey HKCU "Software\Classes\.outtake"
  DeleteRegKey HKCU "Software\Outtake"
  DeleteRegKey HKCU "${UN}"
SectionEnd
