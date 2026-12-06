@echo off
cd /d "%~dp0"
set SERVER_URL=http://127.0.0.1:8080
if exist "target\release\nexus-client.exe" (
    start "MES Terminal 1 (IDOM)" target\release\nexus-client.exe --server %SERVER_URL% --workstation IDOM --instance TERM-IDOM-01
) else (
    start "MES Terminal 1 (IDOM)" target\debug\nexus-client.exe --server %SERVER_URL% --workstation IDOM --instance TERM-IDOM-01
)
