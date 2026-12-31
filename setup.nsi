Unicode true
Name "Gator Lock"
OutFile "GatorLock-Setup.exe"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\GatorLock"
SetCompressor /SOLID lzma
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\GatorLock"
Section
 SetOutPath "$INSTDIR"
 File /oname=GatorLock.exe "target\x86_64-pc-windows-gnu\release\gator-lock.exe"
 File "NOTICE.txt"
 File "README.txt"
 WriteUninstaller "$INSTDIR\Uninstall.exe"
 CreateShortCut "$SMPROGRAMS\Gator Lock.lnk" "$INSTDIR\GatorLock.exe"
 WriteRegStr HKCU "${KEY}" "DisplayName" "Gator Lock"
 WriteRegStr HKCU "${KEY}" "DisplayVersion" "0.12.0"
 WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\GatorLock.exe"
 WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
 ReadRegStr $0 HKCU "${RUN}" "GatorLock"
 StrCmp $0 "" +2
 WriteRegStr HKCU "${RUN}" "GatorLock" '"$INSTDIR\GatorLock.exe" /start'
 IfSilent +2
 Exec '"$INSTDIR\GatorLock.exe"'
SectionEnd
Section "Uninstall"
 ClearErrors
 Delete "$INSTDIR\GatorLock.exe"
 IfErrors 0 +3
 MessageBox MB_OK "Exit Gator Lock from its tray icon before uninstalling."
 Abort
 ReadRegStr $0 HKCU "${RUN}" "GatorLock"
 StrCmp $0 '"$INSTDIR\GatorLock.exe" /start' 0 +2
 DeleteRegValue HKCU "${RUN}" "GatorLock"
 DeleteRegKey HKCU "${KEY}"
 Delete "$SMPROGRAMS\Gator Lock.lnk"
 Delete "$INSTDIR\NOTICE.txt"
 Delete "$INSTDIR\README.txt"
 Delete "$INSTDIR\Uninstall.exe"
 RMDir "$INSTDIR"
SectionEnd
