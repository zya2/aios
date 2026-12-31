@echo off
setlocal EnableDelayedExpansion
cd /d "%~dp0"
title AiOS v0.3.1 - QEMU starter
set LOG=qemu-log.txt
set IMG=aios-v0.3.1.img

echo ============================================================
echo  AiOS v0.3.1 - QEMU starter
echo  Log file: %CD%\%LOG%
echo ============================================================
echo [%DATE% %TIME%] starter begin > "%LOG%"

rem ---- locate QEMU ----
set QEMU=
for /f "delims=" %%P in ('where qemu-system-x86_64 2^>nul') do if not defined QEMU set QEMU=%%P
if not defined QEMU if exist "C:\Program Files\qemu\qemu-system-x86_64.exe" set QEMU=C:\Program Files\qemu\qemu-system-x86_64.exe
if not defined QEMU if exist "C:\qemu\qemu-system-x86_64.exe" set QEMU=C:\qemu\qemu-system-x86_64.exe
if not defined QEMU (
  echo [ERROR] qemu-system-x86_64 was not found.
  echo Install QEMU for Windows and add its folder to PATH,
  echo or edit this file and set QEMU to the full path.
  echo See README_JA.md, troubleshooting section.
  echo QEMU not found >> "%LOG%"
  pause
  exit /b 1
)
echo QEMU: %QEMU%
echo QEMU: %QEMU% >> "%LOG%"
"%QEMU%" --version >> "%LOG%" 2>&1

rem ---- check files ----
for %%F in ("%IMG%" OVMF_CODE.fd OVMF_VARS.fd) do (
  if not exist %%F (
    echo [ERROR] Missing file: %%~F
    echo Extract the whole zip first, then run this bat inside that folder.
    echo Missing file: %%~F >> "%LOG%"
    pause
    exit /b 1
  )
)

rem ---- probe audio backends this QEMU build actually has ----
set AUDIO=none
"%QEMU%" -audiodev help > "%TEMP%\aios-audiodev.txt" 2>&1
findstr /i /r /c:"^dsound" "%TEMP%\aios-audiodev.txt" >nul 2>&1
if not errorlevel 1 set AUDIO=dsound
findstr /i /r /c:"^wasapi" "%TEMP%\aios-audiodev.txt" >nul 2>&1
if not errorlevel 1 set AUDIO=wasapi
echo Audio backend selected: %AUDIO%
echo Audio backend selected: %AUDIO% >> "%LOG%"

rem ---- manual mode argument: gl / safe / tcg / std ----
if /i "%~1"=="gl"   goto mode_gl
if /i "%~1"=="safe" goto mode_safe
if /i "%~1"=="tcg"  goto mode_tcg
if /i "%~1"=="std"  goto mode_std
if not "%~1"=="" (
  echo Unknown option: %~1
  echo Usage: run-qemu-windows.bat [gl^|safe^|tcg^|std]
  pause
  exit /b 1
)

rem ---- auto fallback chain ----
rem A mode that fails to start exits with an error and the next
rem mode is tried. A mode that starts and is shut down normally
rem ends this script. If a window opens but stays black, close
rem it and run:  run-qemu-windows.bat safe
call :try "1/7 WHPX + OpenGL + audio" whpx gl audio gtk
if !RC!==0 goto done
call :try "2/7 WHPX + no GL + audio" whpx virtio audio gtk
if !RC!==0 goto done
call :try "3/7 WHPX + no GL + no audio" whpx virtio none gtk
if !RC!==0 goto done
call :try "4/7 TCG + no GL + audio" tcg virtio audio gtk
if !RC!==0 goto done
call :try "5/7 TCG + no GL + no audio" tcg virtio none gtk
if !RC!==0 goto done
call :try "6/7 TCG + standard VGA + no audio device" tcg std off gtk
if !RC!==0 goto done
call :try "7/7 TCG + standard VGA + SDL display + no audio device" tcg std off sdl
if !RC!==0 goto done
goto failed

:mode_gl
call :try "manual GL mode: WHPX + OpenGL + audio" whpx gl audio gtk
if !RC!==0 goto done
goto failed

:mode_safe
call :try "manual safe mode: WHPX + no GL + audio" whpx virtio audio gtk
if !RC!==0 goto done
call :try "manual safe mode fallback: TCG + no GL + no audio" tcg virtio none gtk
if !RC!==0 goto done
goto failed

:mode_tcg
call :try "manual TCG mode: no GL + no audio" tcg virtio none gtk
if !RC!==0 goto done
goto failed

:mode_std
call :try "manual std mode: TCG + standard VGA + SDL + no audio device" tcg std off sdl
if !RC!==0 goto done
goto failed

:done
echo.
echo QEMU exited normally. See %LOG% if anything looked wrong.
exit /b 0

:failed
echo.
echo ============================================================
echo  [ERROR] Every QEMU mode failed to start.
echo  Please send a photo of this window and the log file:
echo    %CD%\%LOG%
echo  See README_JA.md, troubleshooting section.
echo ============================================================
pause
exit /b 1

rem ============================================================
rem :try "label" accel gpu audio display
rem   accel: whpx | tcg
rem   gpu:   gl | virtio | std
rem   audio: audio | none | off   (off = no sound device at all)
rem   display: gtk | sdl
rem Sets RC to the QEMU exit code.
rem ============================================================
:try
set LABEL=%~1
set ACCEL=%~2
set GPU=%~3
set AUD=%~4
set DISP=%~5

if "%ACCEL%"=="whpx" (
  set ACCELARG=-accel whpx,kernel-irqchip=off
  set SMP=4
) else (
  set ACCELARG=-accel tcg
  set SMP=2
)
if "%GPU%"=="gl" (
  set GPUARG=-device virtio-vga-gl
  set DISPARG=-display %DISP%,gl=on
) else if "%GPU%"=="std" (
  set GPUARG=-vga std
  set DISPARG=-display %DISP%
) else (
  set GPUARG=-device virtio-vga
  set DISPARG=-display %DISP%
)
if "%AUD%"=="audio" (
  set AUDARG=-audiodev %AUDIO%,id=snd0 -device intel-hda -device hda-output,audiodev=snd0
) else if "%AUD%"=="none" (
  set AUDARG=-audiodev none,id=snd0 -device intel-hda -device hda-output,audiodev=snd0
) else (
  set AUDARG=
)

echo.
echo ------------------------------------------------------------
echo  Starting mode %LABEL%
echo  accel=%ACCEL% gpu=%GPU% audio=%AUD% display=%DISP%
echo  If the window stays black, close it and run:
echo    run-qemu-windows.bat safe
echo ------------------------------------------------------------
echo [%DATE% %TIME%] try %LABEL% accel=%ACCEL% gpu=%GPU% audio=%AUD% display=%DISP% >> "%LOG%"

"%QEMU%" -machine q35 -m 4096 -smp %SMP% -cpu max %ACCELARG% -drive if=pflash,format=raw,readonly=on,file=OVMF_CODE.fd -drive if=pflash,format=raw,file=OVMF_VARS.fd -drive file=%IMG%,format=raw,if=virtio %GPUARG% %DISPARG% -device qemu-xhci -device usb-tablet -device usb-kbd -netdev user,id=net0 -device virtio-net-pci,netdev=net0 %AUDARG% >> "%LOG%" 2>&1
set RC=%ERRORLEVEL%
echo Mode %LABEL% exited with code %RC%.
echo [%DATE% %TIME%] mode %LABEL% exit code %RC% >> "%LOG%"
goto :eof
