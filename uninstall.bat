@echo off
setlocal

echo ============================================
echo   ProClip Windows Uninstaller
echo ============================================
echo.

:: Kill running instances
echo [1/4] Stopping ProClip processes...
taskkill /F /IM proclip-win.exe >nul 2>&1
taskkill /F /IM proclip.exe >nul 2>&1
echo       Done.

:: Remove startup shortcut & HKCU Run registry entry
echo [2/4] Removing auto-start entries...
set "STARTUP=%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup"
if exist "%STARTUP%\ProClip.lnk" (
    del "%STARTUP%\ProClip.lnk"
    echo       Removed startup shortcut.
) else (
    echo       No startup shortcut found.
)
reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v ProClip /f >nul 2>&1 && (
    echo       Removed HKCU Run registry autostart.
)

:: Remove binaries from common install locations
echo [3/4] Removing binaries...
set "REMOVED=0"
for %%F in (proclip-win.exe proclip.exe) do (
    if exist "%~dp0%%F" (
        del "%~dp0%%F"
        set "REMOVED=1"
    )
    if exist "%LOCALAPPDATA%\proclip\%%F" (
        del "%LOCALAPPDATA%\proclip\%%F"
        set "REMOVED=1"
    )
    if exist "%USERPROFILE%\.local\bin\%%F" (
        del "%USERPROFILE%\.local\bin\%%F"
        set "REMOVED=1"
    )
)
echo       Done.

:: Ask about data deletion
echo [4/4] Data cleanup...
echo.
set /p DELDATA="Delete ProClip data (clipboard history, config)? [y/N]: "
if /i "%DELDATA%"=="y" (
    if exist "%LOCALAPPDATA%\proclip" (
        rmdir /S /Q "%LOCALAPPDATA%\proclip"
        echo       Removed %LOCALAPPDATA%\proclip
    )
    if exist "%APPDATA%\proclip" (
        rmdir /S /Q "%APPDATA%\proclip"
        echo       Removed %APPDATA%\proclip
    )
    if exist "%USERPROFILE%\.config\proclip" (
        rmdir /S /Q "%USERPROFILE%\.config\proclip"
        echo       Removed %USERPROFILE%\.config\proclip
    )
    if exist "%USERPROFILE%\.local\share\proclip" (
        rmdir /S /Q "%USERPROFILE%\.local\share\proclip"
        echo       Removed %USERPROFILE%\.local\share\proclip
    )
    echo       All ProClip data removed.
) else (
    echo       Keeping data. You can delete manually later:
    echo         %LOCALAPPDATA%\proclip
    echo         %APPDATA%\proclip
)

echo.
echo ============================================
echo   ProClip has been uninstalled.
echo ============================================
echo.
pause
