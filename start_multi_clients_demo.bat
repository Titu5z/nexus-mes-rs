@echo off
cd /d "%~dp0"
call start_client_terminal_1.bat
timeout /t 1 /nobreak >nul
call start_client_terminal_2.bat
