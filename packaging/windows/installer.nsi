; Установщик Void Launcher (NSIS). Параметры: /DVERSION=, /DDISTDIR=, /DOUTFILE=
Unicode true
!include "MUI2.nsh"

!ifndef VERSION
  !define VERSION "0.1.10"
!endif
!ifndef OUTFILE
  !define OUTFILE "VoidLauncher-setup.exe"
!endif

Name "Void Launcher"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\Void Launcher"
InstallDirRegKey HKCU "Software\VoidLauncher" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ICON "void-launcher.ico"
!define MUI_UNICON "void-launcher.ico"
!define MUI_ABORTWARNING

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\void-launcher.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "Russian"
!insertmacro MUI_LANGUAGE "English"

Section "Install"
  SetOutPath "$INSTDIR"
  File /r "${DISTDIR}\*"
  File "void-launcher.ico"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateDirectory "$SMPROGRAMS\Void Launcher"
  CreateShortcut "$SMPROGRAMS\Void Launcher\Void Launcher.lnk" "$INSTDIR\void-launcher.exe" "" "$INSTDIR\void-launcher.ico"
  CreateShortcut "$DESKTOP\Void Launcher.lnk" "$INSTDIR\void-launcher.exe" "" "$INSTDIR\void-launcher.ico"
  WriteRegStr HKCU "Software\VoidLauncher" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VoidLauncher" "DisplayName" "Void Launcher"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VoidLauncher" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VoidLauncher" "Publisher" "Void Servers"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VoidLauncher" "DisplayIcon" "$INSTDIR\void-launcher.ico"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VoidLauncher" "UninstallString" "$INSTDIR\uninstall.exe"
SectionEnd

Section "Uninstall"
  ; Данные игры и настройки (в %APPDATA%\vrpg-launcher) не удаляются
  Delete "$SMPROGRAMS\Void Launcher\Void Launcher.lnk"
  RMDir "$SMPROGRAMS\Void Launcher"
  Delete "$DESKTOP\Void Launcher.lnk"
  RMDir /r "$INSTDIR"
  DeleteRegKey HKCU "Software\VoidLauncher"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\VoidLauncher"
SectionEnd
