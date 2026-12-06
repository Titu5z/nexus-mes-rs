@echo off
cd /d "%~dp0"
set SERVER_URL=http://127.0.0.1:8080
if exist "target\release\nexus-client.exe" (
    start "MES Terminal 2 (BEF-01)" target\release\nexus-client.exe --server %SERVER_URL% --workstation BEF-01 --instance TERM-BEFUVO-02
) else (
    start "MES Terminal 2 (BEF-01)" target\debug\nexus-client.exe --server %SERVER_URL% --workstation BEF-01 --instance TERM-BEFUVO-02
)
