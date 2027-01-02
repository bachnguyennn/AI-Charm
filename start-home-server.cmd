@echo off
rem Double-click to let this computer answer BMO. See "Real answers" in backend\README.md.
setlocal
title BMO home server
cd /d "%~dp0backend" || (set "WHY=The folder backend cannot be opened." & goto failed)
set "MODELS=%~dp0..\bmo-models"
set "OLLAMA_HOST=127.0.0.1:11434"
set "ASK=curl.exe -s -o nul --noproxy * --max-time 3"

%ASK% -k https://127.0.0.1:8443/health
if not errorlevel 1 set "WHY=BMO's home server is already running in another window." & goto failed
where /q uv || (set "WHY=The program uv is missing." & goto failed)
for %%F in (kokoro parakeet) do if not exist "%MODELS%\%%F\" set "WHY=The speech models are missing. They belong in bmo-models, next to this repository." & goto failed
if not exist .local\device.env set "WHY=The keys are missing. Run dev_setup.py first." & goto failed

%ASK% http://%OLLAMA_HOST%/
if not errorlevel 1 goto serve
where /q ollama || (set "WHY=Ollama is missing." & goto failed)
echo Starting Ollama...
start "Ollama for BMO" /min ollama serve
for /l %%N in (1,1,30) do (
    %ASK% http://%OLLAMA_HOST%/ && goto serve
    ping -n 2 127.0.0.1 >nul
)
set "WHY=Ollama did not start."
goto failed

:serve
echo Loading BMO's voice and thoughts. This takes a moment.
echo When it says "Uvicorn running", BMO can talk. Close this window to stop.
echo.
uv run --no-project --python 3.12 --with-requirements requirements.txt --with-requirements requirements-ai.txt python serve_local.py --ai "%MODELS%"
set "WHY=The server stopped. The lines above say why."

:failed
echo.
echo %WHY%
pause
