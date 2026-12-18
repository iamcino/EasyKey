@echo off
python -B "%~dp0tools\release\release_tool.py" %*
exit /b %errorlevel%
