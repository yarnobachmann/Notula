@echo off
setlocal
cd /d "%~dp0"
where cargo >nul 2>nul || (echo Rust is niet gevonden. Installeer het via https://rustup.rs of gebruik dist\Notula.exe. & pause & exit /b 1)
cargo build --release || (echo Bouwen is mislukt. & pause & exit /b 1)
if not exist dist mkdir dist
copy /y target\release\Notula.exe dist\Notula.exe >nul
if "%~1"=="" (start "" dist\Notula.exe) else (dist\Notula.exe %*)
endlocal
