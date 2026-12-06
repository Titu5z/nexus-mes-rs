@echo off
cd /d "%~dp0"
set SERVER_URL=http://127.0.0.1:8080
if exist "target\release\nexus-client.exe" (
    start "MES Terminal 1 (IDM-ZI)" target\release\nexus-client.exe --server %SERVER_URL% --workstation IDM-ZI --instance TERM-IDOM-01
) else (
    start "MES Terminal 1 (IDM-ZI)" target\debug\nexus-client.exe --server %SERVER_URL% --workstation IDM-ZI --instance TERM-IDOM-01
)
