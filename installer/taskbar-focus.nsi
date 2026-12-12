!include "MUI2.nsh"

Name "Awi Focus Tracker"
OutFile "..\dist\AwiFocusTracker-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\AwiFocusTracker"
InstallDirRegKey HKCU "Software\AwiFocusTracker" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ABORTWARNING
!define MUI_ICON "..\focus-app-icons\icon.ico"
!define MUI_UNICON "..\focus-app-icons\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\taskbar-focus.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Launch Awi Focus Tracker now"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "..\LICENSE"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Section "Awi Focus Tracker (required)" SecMain
    SectionIn RO
    IfFileExists "$INSTDIR\taskbar-focus.exe" 0 +2
        ExecWait '"$INSTDIR\taskbar-focus.exe" --quit'

    SetOutPath "$INSTDIR"
    File "..\dist\taskbar-focus.exe"
    WriteUninstaller "$INSTDIR\Uninstall.exe"

    CreateDirectory "$SMPROGRAMS\Awi Focus Tracker"
    CreateShortcut "$SMPROGRAMS\Awi Focus Tracker\Awi Focus Tracker.lnk" "$INSTDIR\taskbar-focus.exe" "--dashboard"
    CreateShortcut "$SMPROGRAMS\Awi Focus Tracker\Uninstall Awi Focus Tracker.lnk" "$INSTDIR\Uninstall.exe"

    WriteRegStr HKCU "Software\AwiFocusTracker" "InstallDir" "$INSTDIR"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AwiFocusTracker" "DisplayName" "Awi Focus Tracker"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AwiFocusTracker" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AwiFocusTracker" "DisplayIcon" "$INSTDIR\taskbar-focus.exe"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AwiFocusTracker" "DisplayVersion" "0.4.1"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AwiFocusTracker" "Publisher" "Awais Qarni (awi)"
    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AwiFocusTracker" "NoModify" 1
    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AwiFocusTracker" "NoRepair" 1
SectionEnd

Section "Start automatically with Windows" SecStartup
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "TaskbarFocus" '"$INSTDIR\taskbar-focus.exe" --background'
SectionEnd

Section "Desktop shortcut" SecDesktop
    CreateShortcut "$DESKTOP\Awi Focus Tracker.lnk" "$INSTDIR\taskbar-focus.exe" "--dashboard"
SectionEnd

Section "Uninstall"
    IfFileExists "$INSTDIR\taskbar-focus.exe" 0 +2
        ExecWait '"$INSTDIR\taskbar-focus.exe" --quit'

    Delete "$INSTDIR\taskbar-focus.exe"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"

    Delete "$SMPROGRAMS\Awi Focus Tracker\Awi Focus Tracker.lnk"
    Delete "$SMPROGRAMS\Awi Focus Tracker\Uninstall Awi Focus Tracker.lnk"
    RMDir "$SMPROGRAMS\Awi Focus Tracker"
    Delete "$DESKTOP\Awi Focus Tracker.lnk"

    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "TaskbarFocus"
    DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\AwiFocusTracker"
    DeleteRegKey HKCU "Software\AwiFocusTracker"
SectionEnd
