@echo off
setlocal
cd /d "%~dp0"
set "CSC=%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
if not exist "%CSC%" set "CSC=%WINDIR%\Microsoft.NET\Framework\v4.0.30319\csc.exe"
if not exist "%CSC%" (
  echo .NET Framework C# compiler niet gevonden.
  pause
  exit /b 1
)
if not exist bin mkdir bin
"%CSC%" /nologo /target:winexe /win32icon:app\Notula.ico /r:System.Windows.Forms.dll /r:System.Drawing.dll /r:System.Web.Extensions.dll /out:bin\Notula.exe app\*.cs
if errorlevel 1 (
  echo Bouwen is mislukt.
  pause
  exit /b 1
)
bin\Notula.exe %*
endlocal
