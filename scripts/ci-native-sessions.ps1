$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$folder = if ($IsWindows) { 'msvc2022_64' } elseif ($IsMacOS) { 'macos' } else { 'gcc_64' }
$qt = Join-Path $env:RUNNER_TEMP "Qt/6.8.2/$folder"
python scripts/native_session_handoff.py unpack
$env:PATH = "$(Join-Path $qt 'bin')$([IO.Path]::PathSeparator)$env:PATH"
if ($IsLinux) { $env:LD_LIBRARY_PATH = Join-Path $qt 'lib' }
$env:QT_QUICK_BACKEND = 'software'
$env:XDZIP_CI_POWERSHELL = (Get-Process -Id $PID).Path
$suffix = if ($IsWindows) { '.exe' } else { '' }
$arguments = @('scripts/check-native-sessions.py', '--tests', "build/desktop/apps/desktop/xdzip-browser-tests$suffix",
    '--shell-tests', "build/desktop/apps/desktop/xdzip-shell-tests$suffix", '--output', 'build/review/native-sessions.json')
if ($IsMacOS) { $arguments += '--macos-conflicts' }
python @arguments
python scripts/native_session_handoff.py attest
