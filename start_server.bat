@echo off
title MES Kozponti Szerver (Keszitette: Titusz&AG)
cd /d "%~dp0"
if exist "target\release\nexus-server.exe" (
    target\release\nexus-server.exe
) else (
    target\debug\nexus-server.exe
)
pause
