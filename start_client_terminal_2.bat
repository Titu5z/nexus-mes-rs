@echo off
cd /d "%~dp0"
set SERVER_URL=http://127.0.0.1:8080
if exist "target\release\nexus-client.exe" (
    start "MES Terminal 2 (BEFUVO)" target\release\nexus-client.exe --server %SERVER_URL% --workstation BEFUVO --instance TERM-BEFUVO-02
) else (
    start "MES Terminal 2 (BEFUVO)" target\debug\nexus-client.exe --server %SERVER_URL% --workstation BEFUVO --instance TERM-BEFUVO-02
)
