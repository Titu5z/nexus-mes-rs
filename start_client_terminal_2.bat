@echo off
cd /d "%~dp0"
set SERVER_URL=http://127.0.0.1:8080
if exist "target\release\nexus-client.exe" (
    start "MES Terminal 2 (AE)" target\release\nexus-client.exe --server %SERVER_URL% --workstation AE --instance TERM-AE-02
) else (
    start "MES Terminal 2 (AE)" target\debug\nexus-client.exe --server %SERVER_URL% --workstation AE --instance TERM-AE-02
)
