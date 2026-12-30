param(
    [string]$QtPrefix,
    [string]$ToolsDirectory,
    [int]$Jobs = 6,
    [ValidateSet('Preflight', 'SDK', 'Prepare', 'Acceptance')]
    [string]$Stage = 'Acceptance'
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Set-Location $repo
if (!$QtPrefix) { $QtPrefix = Join-Path $repo 'build/toolchain/Qt/6.8.2/msvc2022_x86' }
if (!$ToolsDirectory) { $ToolsDirectory = Join-Path $repo 'build/toolchain/desktop-tools' }
$python = (Get-Command python).Source
$rustup = (Get-Command rustup).Source
$vswhere = "${env:ProgramFiles(x86)}/Microsoft Visual Studio/Installer/vswhere.exe"
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'MSVC 2022 x86 tools are required' }
Import-Module "$vs/Common7/Tools/Microsoft.VisualStudio.DevShell.dll"
Enter-VsDevShell -VsInstallPath $vs -SkipAutomaticLocation -DevCmdArguments '-arch=x86 -host_arch=x64'
$env:VSLANG = '1033'
$env:XDZIP_WINDOWS_X86 = '1'
$env:XDZIP_CLI_RELEASE_BUILD = '1'
$git = (Get-Command git).Source
$gitTools = Join-Path (Split-Path (Split-Path $git)) 'usr/bin'
$env:PATH = "$env:PATH;$gitTools"
New-Item -ItemType Directory -Force build/review | Out-Null
$temp = New-Item -ItemType Directory "build/xt-$([guid]::NewGuid().ToString('N').Substring(0, 8))"
# Archive tests refuse writable inherited grants for other users.
$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
& icacls $temp.FullName /inheritance:r /grant:r "*${sid}:(OI)(CI)F" | Out-Null
$env:TEMP = $temp.FullName
$env:TMP = $env:TEMP
if (!(Test-Path "$ToolsDirectory/Scripts/python.exe")) {
    & $python -m venv $ToolsDirectory
}
$py = Join-Path $ToolsDirectory 'Scripts/python.exe'
if ($Stage -eq 'SDK') {
    & $py -m pip install 'spdx-tools==0.8.3'
    & $py -B scripts/build-qt-windows-x86.py --prefix $QtPrefix --work build/qx --parallel $Jobs
    return
}
$version = & $python -B -c "import sys; sys.path.insert(0,'scripts'); from desktop_environment import locked_rust_version; print(locked_rust_version())"
$toolchain = "$version-i686-pc-windows-msvc"
if ($Stage -eq 'Preflight') {
    & $rustup toolchain install $toolchain --profile minimal --force-non-host --component rustfmt --component clippy
}
$rustc = & $rustup which --toolchain $toolchain rustc
$env:PATH = "$(Split-Path $rustc);$QtPrefix/bin;$env:PATH"
if ($Stage -eq 'Preflight') {
    & cargo test --workspace --locked --no-run
    return
}
$desktop = @('--qt-prefix', $QtPrefix, '--tools-dir', $ToolsDirectory, '--build-dir', 'build/desktop', '--output-dir', 'build/review', '--jobs', $Jobs)
if ($Stage -eq 'Prepare') {
    & $py -B scripts/preflight-qt-licenses.py
    & $py -B scripts/desktop.py prepare @desktop --packaging
    & $py -B -c "import sys; from pathlib import Path; sys.path.insert(0,'scripts'); from qt_image_bundle import check_decode; work=Path('build/qx-decode').resolve(); work.mkdir(exist_ok=True); print(check_decode(Path(sys.argv[1]).resolve(), work))" $QtPrefix
    return
}
& $py -B scripts/desktop.py build @desktop
& $py -B scripts/desktop.py test @desktop
& $py -B scripts/desktop.py package @desktop
& $py -B scripts/desktop.py verify @desktop
& $py -B scripts/check-native-sessions.py --tests build/desktop/apps/desktop/xdzip-browser-tests.exe --shell-tests build/desktop/apps/desktop/xdzip-shell-tests.exe --output build/review/x86-native-sessions.json
& $py -B scripts/cli.py package --build-dir build/desktop/cli --output build/x86-cli --runtime build/windows-runtime-x86/runtime
Copy-Item build/x86-cli/cli-package.json,build/x86-cli/xdzip-cli-*-windows-x86.zip build/review
& $py -B scripts/check-windows-update.py --x86 --offline --output build/review/x86-update
& $py -B scripts/check-windows-x86-install.py --package build/review/xdzip-windows-x86-setup.exe --runtime build/review/windows --output build/review/x86-install.json
& $py -B scripts/prepare-release.py --packages build/review --output build/staged-x86 --platform windows-x86
& $py -B scripts/windows_x86_release.py seal
