@echo off
rem Builds the app (cargo build in src-tauri). With the CUDA toolkit installed, Whisper is
rem built for the GPU (feature whisper-cuda): that needs the MSVC environment, Ninja and CUDA
rem on PATH, which this sets up. Without CUDA it's a plain build and Whisper runs on the CPU.
setlocal
cd /d "%~dp0..\src-tauri"

if not defined CUDA_PATH (
  for /d %%d in ("%ProgramFiles%\NVIDIA GPU Computing Toolkit\CUDA\v*") do set "CUDA_PATH=%%d"
)
if not defined CUDA_PATH goto cpu
if not exist "%CUDA_PATH%\bin\nvcc.exe" goto cpu

set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
if not exist "%VSWHERE%" goto cpu
for /f "usebackq delims=" %%i in (`"%VSWHERE%" -latest -products * -property installationPath`) do set "VSDIR=%%i"
if not exist "%VSDIR%\VC\Auxiliary\Build\vcvars64.bat" goto cpu
set "PATH=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer;%PATH%"
call "%VSDIR%\VC\Auxiliary\Build\vcvars64.bat" >nul

where ninja >nul 2>&1 || set "PATH=%LOCALAPPDATA%\Microsoft\WinGet\Links;%LOCALAPPDATA%\Microsoft\WinGet\Packages\Ninja-build.Ninja_Microsoft.Winget.Source_8wekyb3d8bbwe;%PATH%"
where ninja >nul 2>&1 || goto cpu

set "PATH=%CUDA_PATH%\bin;%ProgramFiles%\CMake\bin;%ProgramFiles%\LLVM\bin;%PATH%"
if not defined LIBCLANG_PATH set "LIBCLANG_PATH=%ProgramFiles%\LLVM\bin"
set "CMAKE_GENERATOR=Ninja"
rem always the same value: a different one makes CMake recompile every CUDA object (minutes)
set "CMAKE_CUDA_ARCHITECTURES=native"
echo Building with Whisper on the GPU (CUDA at %CUDA_PATH%)
cargo build --features whisper-cuda %*
exit /b %errorlevel%

:cpu
set "PATH=%ProgramFiles%\CMake\bin;%ProgramFiles%\LLVM\bin;%PATH%"
if not defined LIBCLANG_PATH set "LIBCLANG_PATH=%ProgramFiles%\LLVM\bin"
echo Building with Whisper on the CPU
cargo build %*
exit /b %errorlevel%
