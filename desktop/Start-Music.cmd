@echo off
setlocal
set "APP=%~dp0dist\rust\MyMusic.exe"
if not exist "%APP%" (
    if exist "%~dp0rust\target\release\my-music.exe" (
        set "APP=%~dp0rust\target\release\my-music.exe"
    ) else (
        echo Run build-rust.ps1 first. The previous version is available via Start-Legacy.cmd.
        pause
        exit /b 1
    )
)
start "" "%APP%"
