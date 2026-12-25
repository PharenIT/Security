Unicode true
Name "Pharen Security"
OutFile "..\bundles\Pharen-Security-Windows-x64-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Pharen Security"
InstallDirRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Pruefwerk" "InstallLocation"
RequestExecutionLevel user
Icon "..\desktop\icons\icon.ico"
Page directory
Page instfiles
Function .onInit
 StrCmp $INSTDIR "$LOCALAPPDATA\Programs\Pharen Security" 0 done
 IfFileExists "$INSTDIR\Uninstall.exe" done
 IfFileExists "$LOCALAPPDATA\Programs\Pruefwerk\pruefwerk.exe" 0 done
 StrCpy $INSTDIR "$LOCALAPPDATA\Programs\Pruefwerk"
 done:
FunctionEnd
Section
 SetOutPath "$INSTDIR"
 File "..\bundles\windows\pharen-security.exe"
 File "..\bundles\windows\pharen.exe"
 File "..\bundles\windows\WebView2Loader.dll"
 File "..\bundles\windows\libunwind.dll"
 SetOutPath "$INSTDIR\scanners"
 File "..\tools\scanners\windows\*"
 IfFileExists "$WINDIR\Sysnative\vcruntime140.dll" runtime_done
 File "..\tools\scanners\VC_redist.x64.exe"
 MessageBox MB_YESNO "ast-grep benötigt die Microsoft Visual C++ x64-Laufzeit. Das mitgelieferte Microsoft-Setup jetzt öffnen?" /SD IDNO IDNO runtime_done
 ExecShellWait "open" "$INSTDIR\scanners\VC_redist.x64.exe" "/install /norestart"
 runtime_done:

 SetOutPath "$INSTDIR"
 WriteUninstaller "$INSTDIR\Uninstall.exe"
 Delete "$SMPROGRAMS\Prüfwerk.lnk"
 Delete "$SMPROGRAMS\Fair and Security.lnk"
 Delete "$INSTDIR\pruefwerk.exe"
 CreateShortCut "$SMPROGRAMS\Pharen Security.lnk" "$INSTDIR\pharen-security.exe"
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Pruefwerk" "DisplayName" "Pharen Security"
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Pruefwerk" "InstallLocation" "$INSTDIR"
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Pruefwerk" "DisplayVersion" "0.1.0"
 WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Pruefwerk" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd
Section "Uninstall"
 Delete "$SMPROGRAMS\Pharen Security.lnk"
 Delete "$INSTDIR\pharen-security.exe"
 Delete "$INSTDIR\pharen.exe"
 Delete "$INSTDIR\WebView2Loader.dll"
 Delete "$INSTDIR\libunwind.dll"
 Delete "$INSTDIR\Uninstall.exe"
 Delete "$INSTDIR\scanners\gitleaks.exe"
 Delete "$INSTDIR\scanners\ruff.exe"
 Delete "$INSTDIR\scanners\ruff-LICENSE.txt"
 Delete "$INSTDIR\scanners\gitleaks-LICENSE.txt"
 Delete "$INSTDIR\scanners\iconv.dll"
 Delete "$INSTDIR\scanners\libcrypto-3.dll"
 Delete "$INSTDIR\scanners\libcurl-4.dll"
 Delete "$INSTDIR\scanners\libgcc_s_seh-1.dll"
 Delete "$INSTDIR\scanners\libgmp-10.dll"
 Delete "$INSTDIR\scanners\libidn2-0.dll"
 Delete "$INSTDIR\scanners\libintl-8.dll"
 Delete "$INSTDIR\scanners\libnghttp2-14.dll"
 Delete "$INSTDIR\scanners\libpcre2-8-0.dll"
 Delete "$INSTDIR\scanners\libssh2-1.dll"
 Delete "$INSTDIR\scanners\libssl-3.dll"
 Delete "$INSTDIR\scanners\libstdc++-6.dll"
 Delete "$INSTDIR\scanners\libtree-sitter.dll"
 Delete "$INSTDIR\scanners\libwinpthread-1.dll"
 Delete "$INSTDIR\scanners\libzstd-1.dll"
 Delete "$INSTDIR\scanners\osemgrep.exe"
 Delete "$INSTDIR\scanners\semgrep-core-LICENSE.txt"
 Delete "$INSTDIR\scanners\zizmor-LICENSE.txt"
 Delete "$INSTDIR\scanners\zizmor.exe"
 Delete "$INSTDIR\scanners\zlib1.dll"
 Delete "$INSTDIR\scanners\hadolint.exe"
 Delete "$INSTDIR\scanners\hadolint-LICENSE.txt"
 Delete "$INSTDIR\scanners\VC_redist.x64.exe"
 Delete "$INSTDIR\scanners\ast-grep.exe"
 Delete "$INSTDIR\scanners\ast-grep-LICENSE.txt"
 Delete "$INSTDIR\scanners\actionlint.exe"
 Delete "$INSTDIR\scanners\actionlint-LICENSE.txt"
 Delete "$INSTDIR\scanners\kube-linter.exe"
 Delete "$INSTDIR\scanners\kube-linter-LICENSE.txt"
 RMDir "$INSTDIR\scanners"
 RMDir "$INSTDIR"
 DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Pruefwerk"
SectionEnd
