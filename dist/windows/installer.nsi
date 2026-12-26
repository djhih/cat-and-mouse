; SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
; SPDX-License-Identifier: GPL-2.0-or-later
; For the user who starts it, so nobody needs to be administrator. Started by build.sh:
;   makensis -DVERSION=1.0.0 -DFILES=folder -DOUT=setup.exe installer.nsi
; "/S" installs or removes without any question.
Unicode true
!include MUI2.nsh
!include LogicLib.nsh
!include WinVer.nsh
!include x64.nsh

!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\CatAndMouse"
!define RUN "Software\Microsoft\Windows\CurrentVersion\Run"
!define MENU "$SMPROGRAMS\Cat and Mouse"   ; in every language, or it could not be found again after a change

Name "$(product)"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\CatAndMouse"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ManifestDPIAware true
ManifestSupportedOS Win10
BrandingText "Cat and Mouse ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "Cat and Mouse"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey FileDescription "Cat and Mouse Setup"
VIAddVersionKey LegalCopyright "Copyright 2026 Cat and Mouse contributors, GPL-2.0-or-later"

!define MUI_ICON "${FILES}\setup.ico"
!define MUI_UNICON "${FILES}\setup.ico"
!define MUI_WELCOMEPAGE_TEXT "$(welcome)"
!define MUI_FINISHPAGE_TEXT "$(finish)"
!define MUI_FINISHPAGE_RUN "$INSTDIR\catandmouse.exe"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE English
!insertmacro MUI_LANGUAGE TradChinese

LangString product ${LANG_ENGLISH} "Cat and Mouse"
LangString product ${LANG_TRADCHINESE} "貓與滑鼠"
LangString welcome ${LANG_ENGLISH} "Turns the mouse pointer into a cat that reacts to what you do. It is installed for you only and needs no administrator rights.$\r$\n$\r$\nIf the pointer should ever be missing: press the Windows key, type $\"$(rescue)$\" and press Enter."
LangString welcome ${LANG_TRADCHINESE} "把滑鼠游標換成一隻對操作有反應的貓。只安裝給你自己使用，不需要系統管理員權限。$\r$\n$\r$\n萬一游標不見了：按 Windows 鍵，輸入「$(rescue)」，再按 Enter。"
LangString finish ${LANG_ENGLISH} "The cat has an icon in the notification area, next to the clock, perhaps behind the small arrow. There you find the settings, pause and quit."
LangString finish ${LANG_TRADCHINESE} "貓咪的圖示在時鐘旁的通知區域，可能收在小箭頭後面。設定、暫停和結束都在那裡。"
LangString rescue ${LANG_ENGLISH} "Bring back the pointer"
LangString rescue ${LANG_TRADCHINESE} "還原游標"
LangString too_old ${LANG_ENGLISH} "Cat and Mouse needs a 64-bit version of Windows 10 or 11."
LangString too_old ${LANG_TRADCHINESE} "貓與滑鼠需要 64 位元的 Windows 10 或 11。"
LangString settings ${LANG_ENGLISH} "Delete your settings of the cat as well?"
LangString settings ${LANG_TRADCHINESE} "要連貓咪的設定一起刪除嗎？"

; The same choice as in the program: these texts for Chinese of any kind, English for everything else.
!macro Language
    IntOp $0 $LANGUAGE & 0x3ff
    ${If} $0 = 4
        StrCpy $LANGUAGE ${LANG_TRADCHINESE}
    ${EndIf}
!macroend

Function .onInit
    !insertmacro Language
    ${IfNot} ${AtLeastWin10}
    ${OrIfNot} ${RunningX64}
        MessageBox MB_ICONSTOP "$(too_old)" /SD IDOK
        Abort
    ${EndIf}
FunctionEnd

Function un.onInit
    !insertmacro Language
FunctionEnd

Section
    FindWindow $2 "CatAndMouse"
    ; The new program does it, because the old one could be any version, or one that was never installed.
    InitPluginsDir
    File "/oname=$PLUGINSDIR\catandmouse.exe" "${FILES}\catandmouse.exe"
    ExecWait '"$PLUGINSDIR\catandmouse.exe" --quit'   ; ends the cat, waits for that and brings the pointer back
    Delete "$PLUGINSDIR\catandmouse.exe"

    SetOutPath $INSTDIR
    File "${FILES}\catandmouse.exe"
    File "${FILES}\LICENSE.txt"
    File "${FILES}\THIRD-PARTY.txt"
    WriteUninstaller "$INSTDIR\uninstall.exe"
    RMDir /r "${MENU}"   ; an earlier version may have been installed in another language
    CreateDirectory "${MENU}"
    CreateShortcut "${MENU}\$(product).lnk" "$INSTDIR\catandmouse.exe"
    CreateShortcut "${MENU}\$(rescue).lnk" "$INSTDIR\catandmouse.exe" "--quit"

    WriteRegStr HKCU "${UNINSTALL}" DisplayName "$(product)"
    WriteRegStr HKCU "${UNINSTALL}" DisplayVersion "${VERSION}"
    WriteRegStr HKCU "${UNINSTALL}" DisplayIcon "$INSTDIR\catandmouse.exe"
    WriteRegStr HKCU "${UNINSTALL}" Publisher "Cat and Mouse contributors"
    WriteRegStr HKCU "${UNINSTALL}" InstallLocation "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL}" UninstallString '"$INSTDIR\uninstall.exe"'
    WriteRegStr HKCU "${UNINSTALL}" QuietUninstallString '"$INSTDIR\uninstall.exe" /S'
    WriteRegDWORD HKCU "${UNINSTALL}" NoModify 1
    WriteRegDWORD HKCU "${UNINSTALL}" NoRepair 1
    SectionGetSize 0 $0
    WriteRegDWORD HKCU "${UNINSTALL}" EstimatedSize $0

    ${If} ${Silent}
    ${AndIf} $2 <> 0   ; it was running before the update
        Exec '"$INSTDIR\catandmouse.exe"'
    ${EndIf}
SectionEnd

Section Uninstall
    ExecWait '"$INSTDIR\catandmouse.exe" --quit'
    ReadRegStr $0 HKCU "${RUN}" CatAndMouse
    ${If} $0 == '"$INSTDIR\catandmouse.exe"'   ; not that of a copy somewhere else
        DeleteRegValue HKCU "${RUN}" CatAndMouse
        DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" CatAndMouse
    ${EndIf}
    DeleteRegKey HKCU "${UNINSTALL}"
    RMDir /r "${MENU}"
    Delete "$INSTDIR\catandmouse.exe"
    Delete "$INSTDIR\LICENSE.txt"
    Delete "$INSTDIR\THIRD-PARTY.txt"
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"

    MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "$(settings)" /SD IDNO IDNO done
    Delete "$APPDATA\catandmouse\settings.txt"
    Delete "$APPDATA\catandmouse\settings-page.lock"
    Delete "$APPDATA\catandmouse\settings-page.txt"
    RMDir "$APPDATA\catandmouse"
    done:
SectionEnd
