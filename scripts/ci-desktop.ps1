# CI extension: shared local stages plus historical, visual and installer gates.
param([string]$QtRoot, [string]$ToolsDirectory, [switch]$BrowserStability, [switch]$ReleaseBuild,
    [ValidateSet('auto', 'cold')][string]$QtNetworkMode = 'cold', [switch]$QtNetworkOnly,
    [string]$QtNetworkToken, [ValidateSet('auto', 'cold')][string]$ReleaseDependencies,
    [switch]$DependenciesOnly, [switch]$PublishDependencies, [switch]$SeparateNativeSessions)
$ErrorActionPreference = 'Stop'
if ($BrowserStability -and $ReleaseBuild) { throw 'Select one validation entry point' }
if ($SeparateNativeSessions -and !$ReleaseBuild) { throw 'Separate sessions require a release build' }
if (($QtNetworkOnly -or $QtNetworkMode -eq 'auto') -and (!$ReleaseBuild -or !($IsWindows -or $IsMacOS))) {
    throw 'Candidate Qt Network preparation requires the Windows or macOS release build entry point'
}
if (($ReleaseDependencies -or $DependenciesOnly -or $PublishDependencies -or $QtNetworkToken) -and !$ReleaseBuild) {
    throw 'Dependency reuse requires the release build entry point'
}
. "$PSScriptRoot/ci-observability.ps1"
Initialize-CiTiming -Scope qt -OutputPath 'build/review/ci-timings.json'
function Invoke-Checked {
    param([string]$Program, [string[]]$Arguments)
    Invoke-CiCommand -Program $Program -Arguments $Arguments -AfterSuccess { Assert-CleanSources }
}
function Assert-CleanSources {
    $changes = & git status --porcelain --untracked-files=normal
    if ($LASTEXITCODE -ne 0) { throw 'Cannot inspect build source identity' }
    if ($changes) {
        $changes | Write-Host
        throw 'Installer build requires clean source; relative changed paths shown above'
    }
}
function Save-ComponentLogs {
    param([string]$Label)
    New-Item -ItemType Directory -Force 'build/review/diagnostics' | Out-Null
    if (Test-Path 'build/desktop/apps/desktop/image-preview-tests.log') {
        Copy-Item 'build/desktop/apps/desktop/image-preview-tests.log' "build/review/diagnostics/image-preview-$Label.log"
    }
    if (Test-Path 'build/desktop/apps/desktop/qml-tests.log') {
        Copy-Item 'build/desktop/apps/desktop/qml-tests.log' "build/review/diagnostics/qml-$Label.log"
    }
    if (Test-Path 'build/desktop/Testing/Temporary/LastTest.log') {
        Copy-Item 'build/desktop/Testing/Temporary/LastTest.log' "build/review/diagnostics/ctest-$Label.log"
    }
}
function Invoke-ReleaseComponentTests {
    param([string[]]$Arguments)
    # Preserve the native Rust coverage of the former second build.
    Invoke-Checked python @('scripts/prepare-rar-rust-fixtures.py', '--output', 'build/release-rar-fixtures')
    $fixtures = Get-Content -Raw -LiteralPath 'build/release-rar-fixtures/sources.json' | ConvertFrom-Json
    $fixtureEnvironment = @{ XDZIP_RAR_FIXTURE_PASSWORD = 'password' }
    foreach ($item in $fixtures.environment.PSObject.Properties) {
        $fixtureEnvironment[$item.Name] = Join-Path (Get-Location) $item.Value
    }
    $previous = @{}
    try {
        foreach ($name in $fixtureEnvironment.Keys) {
            $previous[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
            [Environment]::SetEnvironmentVariable($name, $fixtureEnvironment[$name], 'Process')
        }
        Invoke-Checked python (@('scripts/desktop.py', 'test') + $Arguments)
    } finally {
        foreach ($name in $previous.Keys) {
            if ($null -eq $previous[$name]) {
                Remove-Item "Env:$name" -ErrorAction SilentlyContinue
            } else {
                [Environment]::SetEnvironmentVariable($name, $previous[$name], 'Process')
            }
        }
    }
}
# RUNNER_TEMP is an optional CI cache location. Local fallback uses the same
# build/toolchain layout as desktop.py instead of creating a second tool cache.
$cacheRoot = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { Join-Path (Get-Location) 'build/toolchain' }
$qtRoot = if ($QtRoot) { $QtRoot } else { Join-Path $cacheRoot 'Qt' }
$qtEnvironment = if ($ToolsDirectory) { $ToolsDirectory } else { Join-Path $cacheRoot 'desktop-tools' }
$qtHost = if ($IsMacOS) { 'mac' } elseif ($IsWindows) { 'windows' } else { 'linux' }
$qtFolder = if ($IsMacOS) { 'macos' } elseif ($IsWindows) { 'msvc2022_64' } else { 'gcc_64' }
if ($IsWindows) {
    $vswhere = "${env:ProgramFiles(x86)}/Microsoft Visual Studio/Installer/vswhere.exe"
    $installation = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (!$installation) { throw 'MSVC installation not found' }
    Import-Module "$installation/Common7/Tools/Microsoft.VisualStudio.DevShell.dll"
    Enter-VsDevShell -VsInstallPath $installation -SkipAutomaticLocation -DevCmdArguments '-arch=x64 -host_arch=x64'
    $vsInstances = (& $vswhere -all -products '*' -format json | ConvertFrom-Json)
    $selected = $vsInstances | Where-Object { $_.installationPath -eq $installation } | Select-Object -First 1
    $compiler = (Get-Command cl.exe -ErrorAction Stop).Source
    $relativeCompiler = [IO.Path]::GetRelativePath($installation, $compiler).Replace('\', '/')
    if (!$selected -or $relativeCompiler.StartsWith('../') -or [IO.Path]::IsPathRooted($relativeCompiler)) {
        throw 'Active compiler does not belong to the selected Visual Studio instance'
    }
    New-Item -ItemType Directory -Force 'build/review' | Out-Null
    [ordered]@{
        schema_version = 1
        revision = (& git rev-parse HEAD).Trim()
        product_id = $selected.productId
        installation_version = $selected.installationVersion
        prerelease = $selected.isPrerelease
        compiler_relative_path = $relativeCompiler
        compiler_version = (Get-Item $compiler).VersionInfo.ProductVersion
        vc_tools_version = $env:VCToolsVersion
        windows_sdk_version = $env:WindowsSDKVersion.Trim('\/')
        runner_environment = $(if ($env:GITHUB_ACTIONS -eq 'true') { $env:RUNNER_ENVIRONMENT } else { 'local' })
        runner_image = $env:ImageVersion
        hosted_license_reference = $(if ($env:RUNNER_ENVIRONMENT -eq 'github-hosted') { 'https://github.com/actions/runner-images/issues/12945#issuecomment-3348002951' } else { $null })
        limits = @('Tool identity is recorded; this is not automatic certification of license eligibility.')
    } | ConvertTo-Json -Depth 4 | Set-Content 'build/review/windows-toolchain.json' -Encoding utf8
}
$qtPrefix = Join-Path $qtRoot "6.8.2/$qtFolder"
$shared = @('--qt-prefix', $qtPrefix, '--qt-root', $qtRoot,
    '--build-dir', 'build/desktop', '--output-dir', 'build/review', '--tools-dir', $qtEnvironment)
if ($ReleaseBuild -and $IsMacOS) {
    $shared += @('--macos-handler-rank', 'Alternate', '--release-distribution')
}
# Fail on PATH/compiler/SDK issues before downloads, compilation or license collection.
Set-CiPhase 'prepare'
$prepareArguments = @('scripts/desktop.py', 'prepare', '--install-qt', '--install-rust', '--packaging') + $shared
if ($QtNetworkMode -eq 'auto') { $prepareArguments += @('--qt-network-mode', 'auto') }
if ($QtNetworkOnly) { $prepareArguments += '--qt-network-only' }
if ($ReleaseDependencies) { $prepareArguments += @('--release-dependencies', $ReleaseDependencies) }
if ($DependenciesOnly) { $prepareArguments += '--dependencies-only' }
if ($PublishDependencies) { $prepareArguments += '--publish-dependencies' }
try {
    if ($QtNetworkToken) { $env:XDZIP_RELEASE_QT_NETWORK_TOKEN = $QtNetworkToken }
    Invoke-CiCommand -Program python -Arguments $prepareArguments
} finally {
    if ($QtNetworkToken) { Remove-Item Env:XDZIP_RELEASE_QT_NETWORK_TOKEN }
}
Assert-CleanSources
if ($QtNetworkOnly -or $DependenciesOnly) { return }
$aqtPython = if ($IsWindows) { Join-Path $qtEnvironment 'Scripts/python.exe' } else { Join-Path $qtEnvironment 'bin/python' }
if ($env:XDZIP_INTEL_CHECKPOINT -eq 'compile') {
    if (!$ReleaseBuild -or !$IsMacOS -or $env:XDZIP_MACOS_INTEL_CI -ne '1') { throw 'Wrong checkpoint host' }
    $env:PATH = "$(Join-Path $qtPrefix 'bin')$([IO.Path]::PathSeparator)$env:PATH"
    $env:QT_QPA_PLATFORM = 'offscreen'
    $env:QT_QUICK_BACKEND = 'software'
    $env:XDZIP_CI_POWERSHELL = (Get-Process -Id $PID).Path
    Set-CiPhase 'native-build'
    Invoke-Checked python (@('scripts/desktop.py', 'build') + $shared)
    Invoke-Checked python @('scripts/intel_checkpoint.py', 'pack')
    return
}
Set-CiPhase 'source-contracts'
Invoke-Checked python @('scripts/sync-version.py', '--check')
Invoke-Checked python @('scripts/check-ui-i18n.py')
Invoke-Checked python @('scripts/check-window-contracts.py','--self-test','--output','build/review/window-contract-audit.json')
Invoke-Checked python @('scripts/check-operation-components.py')
Assert-CleanSources
Invoke-Checked python @('scripts/test-installers.py')
Invoke-Checked python @('scripts/test-cli-bundle.py')
Invoke-Checked python @('scripts/test-source-delivery.py')
Invoke-Checked python @('scripts/test-qt-sdk-correspondence.py')
Invoke-Checked python @('scripts/test-qt-network-security.py')
Invoke-Checked python @('scripts/test-deployment-audit.py')
Invoke-Checked python @('scripts/test-linux-deployment.py')
Invoke-Checked python @('scripts/test-windows-deployment.py')
Invoke-Checked python @('scripts/test-runtime-attribution.py')
Invoke-Checked python @('scripts/test-macos-attribution.py')
Invoke-Checked python @('scripts/test-qt-macos-sdk-signatures.py')
Invoke-Checked python @('scripts/test-sparkle-bundle.py')
Invoke-Checked python @('scripts/test-native-runtime-materials.py')
Invoke-Checked python @('scripts/test-native-menus.py')
Invoke-Checked python @('scripts/test-browser-suite.py')
Invoke-Checked python @('scripts/test-native-session-handoff.py')
if ($IsWindows) {
    Invoke-Checked python @('scripts/test-windows-msix.py')
    Invoke-Checked python @('scripts/test-windows-installer-native.py')
    Invoke-Checked python @('scripts/test-windows-ninja-safety.py')
    Invoke-Checked python @('scripts/test-windows-detached-console.py')
}
# Source bytes and installed configuration are evidence, not a Qt rebuild claim.
Set-CiPhase 'sdk-correspondence'
Invoke-Checked python @('scripts/qt_sdk_correspondence.py', '--qt-prefix', $qtPrefix, '--fetch', '--output', 'build/review/qt-sdk-correspondence.json')
$qtBin = Join-Path $qtPrefix 'bin'
$env:PATH = "$qtBin$([IO.Path]::PathSeparator)$env:PATH"
if ($IsLinux) { $env:LD_LIBRARY_PATH = Join-Path $qtPrefix 'lib' }
$env:QT_QPA_PLATFORM = 'offscreen'
$env:QT_QUICK_BACKEND = 'software'
$env:XDZIP_CI_POWERSHELL = (Get-Process -Id $PID).Path
if ($IsLinux) {
    Invoke-Checked python @('scripts/test-x11-startup-supervision.py')
}
Set-CiPhase 'settings-compat'
Invoke-Checked python @('scripts/check-settings-compat.py', '--qt-prefix', $qtPrefix, '--output', 'build/settings-compat')
New-Item -ItemType Directory -Force 'build/review' | Out-Null
Copy-Item 'build/settings-compat/settings-compat.json' 'build/review/settings-compat.json'
if ($env:XDZIP_INTEL_CHECKPOINT -eq 'restore') {
    if (!$ReleaseBuild -or !$SeparateNativeSessions -or !$IsMacOS -or $env:XDZIP_MACOS_INTEL_CI -ne '1') {
        throw 'Wrong checkpoint consumer'
    }
    Set-CiPhase 'desktop-restore'
    Invoke-Checked python @('scripts/intel_checkpoint.py', 'restore')
    if ($env:CHECKPOINT_KIND -eq 'candidate' -and $env:GITHUB_RUN_ATTEMPT -eq '1') {
        throw 'Intel checkpoint retry probe before component tests'
    }
} else {
    Set-CiPhase 'native-build'
    Invoke-Checked python (@('scripts/desktop.py', 'build') + $shared)
}
if ($BrowserStability) {
    $env:XDZIP_BROWSER_TIMING_DIR = Join-Path (Get-Location) 'build/review/browser-timings'
    Set-CiPhase 'browser-repeat'
    try {
        Invoke-Checked ctest @('--test-dir', 'build/desktop', '-R', '^qt_zip_browser$', '--no-tests=error', '--repeat', 'until-fail:10', '--output-on-failure')
    } finally {
        Remove-Item Env:XDZIP_BROWSER_TIMING_DIR
        Save-ComponentLogs 'stability'
    }
    return
}
if ($IsWindows) {
    # Exercise the real desktop entry incrementally through the isolated console.
    $env:XDZIP_DETACHED_DESKTOP_ARGUMENTS = ConvertTo-Json -InputObject $shared -Compress
    try {
        Invoke-Checked python @('scripts/test-windows-detached-console.py', 'IsolatedConsoleTests.test_ci_desktop_build')
    } finally {
        Remove-Item Env:XDZIP_DETACHED_DESKTOP_ARGUMENTS -ErrorAction SilentlyContinue
    }
}
$productExe = if ($IsWindows) { 'build/desktop/apps/desktop/xdzip.exe' } elseif ($IsMacOS) { 'build/desktop/apps/desktop/xdzip.app/Contents/MacOS/xdzip' } else { 'build/desktop/apps/desktop/xdzip' }
if ($IsWindows) {
    Invoke-Checked python @('scripts/check-windows-subsystem.py', '--gui', $productExe, '--console', 'build/desktop/apps/desktop/xdzip-browser-tests.exe')
    Invoke-Checked python @('scripts/check-windows-subsystem.py', '--gui', 'build/desktop/apps/desktop/xdzip-association.exe', '--console', 'build/desktop/apps/desktop/xdzip-browser-tests.exe')
    Invoke-Checked python @('scripts/test-association-launcher.py', '--exe', 'build/desktop/apps/desktop/xdzip-association.exe')
}
if ($IsMacOS) {
    Invoke-Checked python @('scripts/check-macos-localization.py', 'build/desktop/apps/desktop/xdzip.app/Contents/Info.plist')
    Invoke-Checked python @('scripts/prepare-association-fixtures.py','--zip','tests/fixtures/zip/normal.zip','--output','build/installer-tests/association-fixtures')
    $registration = @('scripts/check-macos-registration.py', '--app', 'build/desktop/apps/desktop/xdzip.app', '--fixture', 'tests/fixtures/zip/normal.zip', '--formats', 'build/installer-tests/association-fixtures', '--output', 'build/review/macos-registration.json')
    if ($ReleaseBuild) { $registration += '--developer-rank-fixture' }
    Invoke-Checked python $registration
    if ($env:GITHUB_ACTIONS -eq 'true' -and $env:RUNNER_ENVIRONMENT -eq 'github-hosted') {
        Invoke-Checked python @('scripts/check-macos-udf-compatibility.py', '--app', 'build/desktop/apps/desktop/xdzip.app', '--fixture', 'build/installer-tests/association-fixtures/sample.udf', '--candidate-probe', 'build/review/xdzip-launch-services-probe', '--settings-probe', 'build/desktop/apps/desktop/xdzip-macos-association-probe', '--output', 'build/review/macos-udf-compatibility.json')
    }
}
# Foundation independently executes locked workspace Rust tests.
$browserTests = if ($IsWindows) { 'build/desktop/apps/desktop/xdzip-browser-tests.exe' } else { 'build/desktop/apps/desktop/xdzip-browser-tests' }
Set-CiPhase 'native-integration'
if ($IsWindows) {
    Invoke-Checked pwsh @('-NoProfile', '-File', 'scripts/check-windows-menu-launcher.ps1', '-Tests', $browserTests, '-OutputDirectory', 'build/review/native-menu-launcher-selftest')
}
if ($IsLinux) {
    Invoke-Checked python @('scripts/check-x11-startup.py', '--tests', $browserTests, '--output', 'build/review/x11-startup.json')
}
$nativeSessionChecks = @('scripts/check-native-sessions.py', '--tests', $browserTests, '--shell-tests', $(if ($IsWindows) { 'build/desktop/apps/desktop/xdzip-shell-tests.exe' } else { 'build/desktop/apps/desktop/xdzip-shell-tests' }), '--output', 'build/review/native-sessions.json')
if ($IsMacOS) {
    $nativeSessionChecks += '--macos-conflicts'
}
if ($SeparateNativeSessions) {
    Invoke-Checked python @('scripts/native_session_handoff.py', 'pack', '--qt-prefix', $qtPrefix)
} else {
    Invoke-Checked python $nativeSessionChecks
}
# Keep per-case timings and each invocation's raw log, including a partial log
# when CTest kills a timed-out suite. Repeats must not overwrite prior evidence.
$env:XDZIP_BROWSER_TIMING_DIR = Join-Path (Get-Location) 'build/review/browser-timings'
Set-CiPhase 'component-tests'
try {
    if ($ReleaseBuild -and $IsMacOS) {
        Invoke-ReleaseComponentTests -Arguments $shared
    } else {
        Invoke-Checked python (@('scripts/desktop.py', 'test', '--skip-rust') + $shared)
    }
} finally {
    Save-ComponentLogs 'initial'
    Remove-Item Env:XDZIP_BROWSER_TIMING_DIR
}
New-Item -ItemType Directory -Force 'build/review' | Out-Null
Set-CiPhase 'resource-metrics'
Invoke-Checked python @('scripts/check-build-version.py', '--app', $productExe, '--output', 'build/review/build-version.json')
$metricsExe = if ($IsWindows) { 'build/desktop/tools/process-metrics/xdzip-process-metrics.exe' } else { 'build/desktop/tools/process-metrics/xdzip-process-metrics' }
Invoke-Checked python @('scripts/test-performance.py','--metrics',$metricsExe)
$env:XDZIP_PROBE_RESOURCE_MANIFEST = '1'
# One offscreen run checks the measurement protocol; this is not a desktop performance budget.
Invoke-Checked python @('scripts/measure-desktop.py', '--app', $productExe, '--fixture', 'build/desktop/apps/desktop/m2-flat.zip', '--output', 'build/review/desktop-performance.json', '--metrics', $(if ($IsWindows) { 'build/desktop/tools/process-metrics/xdzip-process-metrics.exe' } else { 'build/desktop/tools/process-metrics/xdzip-process-metrics' }), '--runs', '1')

Remove-Item Env:XDZIP_PROBE_RESOURCE_MANIFEST
Invoke-Checked python @('scripts/check-runtime-resources.py','--probe','build/review/desktop-performance.json','--output','build/review/runtime-resources.json')
$rustStatic = (Get-ChildItem 'build/desktop/apps/desktop/rust' -Recurse -File | Where-Object { $_.Name -in @('libxdzip_qt_bridge.a','xdzip_qt_bridge.lib') } | Select-Object -First 1).FullName
Invoke-Checked python @('scripts/linkage-evidence.py','--app',$productExe,'--map','build/desktop/apps/desktop/xdzip-link.map','--rust-library',$rustStatic,'--output','build/review/linkage-evidence.json')
# Record synthetic IME/accessibility coverage; offscreen does not imply native desktop approval.
Set-CiPhase 'visual-default'
$env:XDZIP_PRIVATE_TEST_AUDIT = Join-Path (Get-Location) 'build/review'
$desktopProbe = if ($IsWindows) { 'build/desktop/apps/desktop/xdzip-browser-tests.exe' } else { 'build/desktop/apps/desktop/xdzip-browser-tests' }
Invoke-Checked $desktopProbe @('privateTestDesktopInputAndAccessibility')
Remove-Item Env:XDZIP_PRIVATE_TEST_AUDIT
$tabLanguage = $env:XDZIP_UI_TEST_LANGUAGE
$env:XDZIP_TABS_VISUAL_AUDIT = Join-Path (Get-Location) 'build/review/tab-strip-native'
foreach ($language in @('zh-CN','en-US')) {
    $env:XDZIP_UI_TEST_LANGUAGE = $language
    Invoke-Checked $browserTests @('sessionTabReorderingPreservesControllers')
}
if ($tabLanguage) { $env:XDZIP_UI_TEST_LANGUAGE = $tabLanguage } else { Remove-Item Env:XDZIP_UI_TEST_LANGUAGE }
Remove-Item Env:XDZIP_TABS_VISUAL_AUDIT
# Gate the repaired geometry and palette contracts on each native host.
# Unresolved font evidence remains explicitly unverified; this is not golden-image approval.
$env:XDZIP_VISUAL_AUDIT = Join-Path (Get-Location) 'build/desktop/visual-audit'
Invoke-Checked $browserTests @('treeExpansionAndColumnInteraction', 'realContextMenusAndGrid', 'mainWindowFidelityAndSessionClose', 'reviewedMainControlsAndMenus', 'rootListingAndReviewedInteractions', 'm2LargeArchiveLatestQueryAndSourceChange', 'renderRealArchive')
Remove-Item Env:XDZIP_VISUAL_AUDIT
$env:XDZIP_WELCOME_VISUAL_AUDIT = Join-Path (Get-Location) 'build/desktop/welcome'
Invoke-Checked $browserTests @('welcomeOpensRealArchivesAndReturns')
Invoke-Checked python @('scripts/check-qt-welcome.py', '--input', 'build/desktop/welcome', '--output', 'build/review/welcome.json')
Remove-Item Env:XDZIP_WELCOME_VISUAL_AUDIT
if (!$IsMacOS) { Copy-Item -Recurse 'build/desktop/welcome' 'build/review/welcome' }
$env:XDZIP_M3_VISUAL_AUDIT = Join-Path (Get-Location) 'build/desktop/m3-operations'
Invoke-Checked $browserTests @('m3ExtractionWindowsAndRealOutput', 'm3IntegrityFailurePreservesDestinationAndCancelEndsWaiting')
Remove-Item Env:XDZIP_M3_VISUAL_AUDIT
Copy-Item -Recurse 'build/desktop/m3-operations' 'build/review/m3-operations'
Invoke-Checked python @('scripts/check-m3-operation-windows.py', '--input', 'build/desktop/m3-operations', '--output', 'build/review/m3-operation-ui.json')
$env:XDZIP_RESULT_AUDIT = Join-Path (Get-Location) 'build/desktop/result-ui'
Invoke-Checked $browserTests @('partialResultUsesActualOutcomes')
Remove-Item Env:XDZIP_RESULT_AUDIT
Invoke-Checked python @('scripts/check-result-ui.py', '--input', 'build/desktop/result-ui', '--output', 'build/review/result-ui.json')
if (!$IsMacOS) { Copy-Item -Recurse 'build/desktop/result-ui' 'build/review/result-ui' }
Set-CiPhase 'codec-interop'
Invoke-Checked cargo @('build', '--release', '--locked', '-p', 'xdzip-m3-probe')
$m3Probe = if ($IsWindows) { 'target/release/xdzip-m3-probe.exe' } else { 'target/release/xdzip-m3-probe' }
Invoke-Checked python @('scripts/check-filename-encoding.py', '--probe', $m3Probe, '--output', 'build/review/filename-encoding-service.json')
Invoke-Checked python @('scripts/measure-m3-core.py', '--binary', $m3Probe, '--output', 'build/review/m3-core-performance.json')
$env:XDZIP_M4_VISUAL_AUDIT = Join-Path (Get-Location) 'build/desktop/m4-operations'
Invoke-Checked $browserTests @('m4CreationWindowAndRoundTrip', 'tarCreationBrowseAndSafeExtraction')
Remove-Item Env:XDZIP_M4_VISUAL_AUDIT
$env:XDZIP_CREATE_CONTROLS_AUDIT = Join-Path (Get-Location) 'build/desktop/create-controls'
Invoke-Checked $browserTests @('creationControlsMatchReviewedSource')
Invoke-Checked python @('scripts/check-create-controls.py', '--input', 'build/desktop/create-controls', '--output', 'build/review/create-controls.json')
Copy-Item -Recurse 'build/desktop/create-controls' 'build/review/create-controls'
Remove-Item Env:XDZIP_CREATE_CONTROLS_AUDIT
$env:XDZIP_TRANSFER_VISUAL_AUDIT = Join-Path (Get-Location) 'build/desktop/add-dialog'
$env:XDZIP_ADD_DIALOG_AUDIT = $env:XDZIP_TRANSFER_VISUAL_AUDIT
New-Item -ItemType Directory -Force $env:XDZIP_TRANSFER_VISUAL_AUDIT | Out-Null
Invoke-Checked $browserTests @('rightClickOpenAndDropAddition', 'additionDraftSelectionAndMetadata')
Invoke-Checked python @('scripts/check-add-dialog.py', '--qt-input', 'build/desktop/add-dialog', '--output', 'build/review/add-dialog')
if (!$IsMacOS) { Copy-Item -Recurse 'build/desktop/add-dialog' 'build/review/add-dialog/qt' }
else { Get-ChildItem -LiteralPath 'build/desktop/add-dialog' -Filter '*.json' | Copy-Item -Destination 'build/review/add-dialog' }
Remove-Item Env:XDZIP_TRANSFER_VISUAL_AUDIT, Env:XDZIP_ADD_DIALOG_AUDIT

$env:XDZIP_OPENING_VISUAL_AUDIT = Join-Path (Get-Location) 'build/desktop/temporary-opening'
Invoke-Checked $browserTests @('temporaryFileOpeningUsesAssociationAndHidesOnlyAfterAcceptance', 'terminalTemporaryOpenBeforeAcceptanceDoesNotReopenProgress')
Copy-Item -Recurse 'build/desktop/temporary-opening' 'build/review/temporary-opening'
Remove-Item Env:XDZIP_OPENING_VISUAL_AUDIT
Copy-Item -Recurse 'build/desktop/m4-operations' 'build/review/m4-operations'
Invoke-Checked python @('scripts/check-m4-operation-windows.py', '--input', 'build/desktop/m4-operations', '--output', 'build/review/m4-operation-ui.json')
Invoke-Checked cargo @('build', '--release', '--locked', '-p', 'xdzip-m4-probe')
$m4Probe = if ($IsWindows) { 'target/release/xdzip-m4-probe.exe' } else { 'target/release/xdzip-m4-probe' }
if ($IsLinux) {
    Invoke-Checked python @('scripts/check-advanced-creation.py', '--binary', $m4Probe, '--extract-binary', $m3Probe, '--output', 'build/review/advanced-creation.json')
}
Invoke-Checked python @('scripts/check-tar-interop.py', '--create-binary', $m4Probe, '--extract-binary', $m3Probe, '--output', 'build/review/tar-interop.json')
Invoke-Checked python @('scripts/measure-m4-core.py', '--binary', $m4Probe, '--output', 'build/review/m4-core-performance.json')
Invoke-Checked python @('scripts/measure-m2-qt.py', '--binary', $browserTests, '--output', 'build/review/m2-qt-performance.json')
Invoke-Checked python @('scripts/generate-m2-fixture.py', '--output', 'build/desktop/m2-shuffled.zip', '--shuffle')
Invoke-Checked cargo @('build', '--release', '-p', 'xdzip-m2-probe')
$m2Probe = if ($IsWindows) { 'target/release/xdzip-m2-probe.exe' } else { 'target/release/xdzip-m2-probe' }
$m2Report = & $m2Probe 'build/desktop/m2-shuffled.zip'
if ($LASTEXITCODE -ne 0) { throw 'M2 core benchmark failed' }
$m2Report | Set-Content 'build/review/m2-core-performance.json'
Invoke-Checked python @('scripts/build-visual-audit.py', '--input', 'build/desktop/visual-audit', '--output', 'build/review/visual-audit', '--print-checks', '--fail-on-differences', '--require-navigation')
Invoke-Checked python @('scripts/check-qt-fidelity.py', '--input', 'build/desktop/visual-audit', '--output', 'build/review/visual-audit/fidelity.json')
# Fractional and Retina DPR change capture pixels, never the 1024-wide logical UI.
Set-CiPhase 'visual-density'
foreach ($density in @('1.25', '2')) {
    $env:QT_SCALE_FACTOR = $density
    $welcomePath = "build/desktop/welcome-dpr$density"
    $env:XDZIP_WELCOME_VISUAL_AUDIT = Join-Path (Get-Location) $welcomePath
    Invoke-Checked $browserTests @('welcomeOpensRealArchivesAndReturns')
    Invoke-Checked python @('scripts/check-qt-welcome.py', '--input', $welcomePath, '--output', "build/review/welcome-dpr$density.json")
    Remove-Item Env:XDZIP_WELCOME_VISUAL_AUDIT
    if (!$IsMacOS) { Copy-Item -Recurse $welcomePath "build/review/welcome-dpr$density" }
    Remove-Item 'build/desktop/apps/desktop/qml-tests.log' -ErrorAction SilentlyContinue
    try {
        Invoke-Checked ctest @('--test-dir', 'build/desktop', '-R', 'qt_task_components', '--output-on-failure')
    } finally {
        # Keep each requested scale's raw output even when its component run fails.
        Save-ComponentLogs "requested-scale-$density"
    }
    $capturePath = "build/desktop/visual-audit-dpr$density"
    $env:XDZIP_VISUAL_AUDIT = Join-Path (Get-Location) $capturePath
    Invoke-Checked $browserTests @('mainWindowFidelityAndSessionClose', 'rootListingAndReviewedInteractions', 'reviewedMainControlsAndMenus')
    Invoke-Checked python @('scripts/check-qt-fidelity.py', '--input', $capturePath, '--output', "build/review/fidelity-dpr$density.json")
    Copy-Item -Recurse $capturePath "build/review/visual-audit-dpr$density"
    $operationPath = "build/desktop/m3-operations-dpr$density"
    $env:XDZIP_M3_VISUAL_AUDIT = Join-Path (Get-Location) $operationPath
    Invoke-Checked $browserTests @('m3ExtractionWindowsAndRealOutput', 'm3IntegrityFailurePreservesDestinationAndCancelEndsWaiting')
    Invoke-Checked python @('scripts/check-m3-operation-windows.py', '--input', $operationPath, '--output', "build/review/m3-operation-ui-dpr$density.json")
    Remove-Item Env:XDZIP_M3_VISUAL_AUDIT
    $creationPath = "build/desktop/m4-operations-dpr$density"
    $env:XDZIP_M4_VISUAL_AUDIT = Join-Path (Get-Location) $creationPath
    Invoke-Checked $browserTests @('m4CreationWindowAndRoundTrip', 'tarCreationBrowseAndSafeExtraction')
    Invoke-Checked python @('scripts/check-m4-operation-windows.py', '--input', $creationPath, '--output', "build/review/m4-operation-ui-dpr$density.json")
    Remove-Item Env:XDZIP_M4_VISUAL_AUDIT
    $stylePath = "build/desktop/create-controls-dpr$density"
    $env:XDZIP_CREATE_CONTROLS_AUDIT = Join-Path (Get-Location) $stylePath
    Invoke-Checked $browserTests @('creationControlsMatchReviewedSource')
    Invoke-Checked python @('scripts/check-create-controls.py', '--input', $stylePath, '--output', "build/review/create-controls-dpr$density.json")
    Remove-Item Env:XDZIP_CREATE_CONTROLS_AUDIT
    $addPath = "build/desktop/add-dialog-dpr$density"
    $env:XDZIP_TRANSFER_VISUAL_AUDIT = Join-Path (Get-Location) $addPath
    New-Item -ItemType Directory -Force $env:XDZIP_TRANSFER_VISUAL_AUDIT | Out-Null
    Invoke-Checked $browserTests @('rightClickOpenAndDropAddition')
    Invoke-Checked python @('scripts/check-add-dialog.py', '--qt-input', $addPath, '--output', "build/review/add-dialog-dpr$density")
    if (!$IsMacOS) { Copy-Item -Recurse $addPath "build/review/add-dialog-dpr$density/qt" }
    else { Get-ChildItem -LiteralPath $addPath -Filter '*.json' | Copy-Item -Destination "build/review/add-dialog-dpr$density" }
    Remove-Item Env:XDZIP_TRANSFER_VISUAL_AUDIT
}
Remove-Item Env:QT_SCALE_FACTOR
Remove-Item Env:XDZIP_VISUAL_AUDIT
Copy-Item 'build/desktop/apps/desktop/*.png' 'build/review'
Copy-Item 'build/desktop/Testing/Temporary/LastTest.log' 'build/review'
Set-CiPhase 'runtime-package'
if ($IsMacOS) {
    if ($ReleaseBuild) {
        Invoke-Checked python (@('scripts/desktop.py', 'package') + $shared + @('--output-dir', 'build/release-package'))
    } else {
        Invoke-Checked python @('scripts/collect-notices.py', 'build/review/notices', '--qt-prefix', $qtPrefix)
        Invoke-Checked python @('scripts/prepare-runtime-notices.py', '--qt-prefix', $qtPrefix, '--output', 'build/review/notices/Qt-runtime')
        Copy-Item 'build/review/notices/source-build.cdx.json' 'build/review/source-build.cdx.json'
    }
} else {
    Invoke-Checked python (@('scripts/desktop.py', 'package', '--kind', 'runtime') + $shared)
    Copy-Item 'docs/engineering/developer-build.md' 'build/review/README.md'
    Set-CiPhase 'historical-fixture'
    Invoke-Checked python @('scripts/prepare-previous-product.py', '--qt-prefix', $qtPrefix, '--output', 'build/previous-product', '--notices', 'build/review/notices')
    Copy-Item 'build/previous-product/previous-product.json' 'build/review/previous-product.json'
}
Set-CiPhase 'deployed-runtime'
if ($IsMacOS) {
    # Exercise actual file-open activation with the same native build.
    $env:QT_PLUGIN_PATH = Join-Path $qtPrefix 'plugins'
    $env:QML_IMPORT_PATH = Join-Path $qtPrefix 'qml'
    $env:QT_QPA_PLATFORM = 'cocoa'
    $nativeLanguage = $env:XDZIP_LANGUAGE
    try {
        foreach ($language in @('zh-CN', 'en-US')) {
            $env:XDZIP_LANGUAGE = $language
            Invoke-Checked 'build/desktop/apps/desktop/xdzip.app/Contents/MacOS/xdzip' @('--smoke-test')
        }
    } finally { $env:XDZIP_LANGUAGE = $nativeLanguage }
    Invoke-Checked python @('scripts/check-macos-open.py', '--app', 'build/desktop/apps/desktop/xdzip.app', '--fixture', 'build/desktop/apps/desktop/m2-flat.zip', '--formats', 'build/installer-tests/association-fixtures', '--output', 'build/review/macos-association.json')
} elseif ($IsWindows) {
    $env:QT_QPA_PLATFORM = 'windows'
    Invoke-Checked $browserTests @('windowsCaptionControlsAndWindowState')
    if (!$ReleaseBuild) {
        Invoke-Checked python (@('scripts/desktop.py', 'verify', '--kind', 'runtime') + $shared)
    }
} elseif (!$ReleaseBuild) {
    Invoke-Checked python (@('scripts/desktop.py', 'verify', '--kind', 'runtime') + $shared)
}
$auditRoot = if ($IsMacOS) { 'build/desktop/apps/desktop/xdzip.app' } elseif ($IsWindows) { 'build/review/windows' } else { 'build/review/linux' }
$auditExe = if ($IsMacOS) { $productExe } elseif ($IsWindows) { 'build/review/windows/xdzip.exe' } else { 'build/review/linux/bin/xdzip' }
$auditMode = if ($IsMacOS) { 'sdk' } else { 'deployed' }
Set-CiPhase 'attribution'
if ($IsMacOS -and !$ReleaseBuild) {
    Invoke-Checked python @('scripts/deployment_audit.py', '--root', $auditRoot, '--app', $auditExe, '--qt-prefix', $qtPrefix, '--mode', $auditMode, '--output', 'build/review/deployment-audit.json')
    Invoke-Checked python @('scripts/native-redistribution.py','--root',$auditRoot,'--audit','build/review/deployment-audit.json','--output','build/review/native-redistribution.json')
    $attributionArgs = @('scripts/runtime_attribution.py', '--audit', 'build/review/deployment-audit.json', '--root', $auditRoot, '--qt-prefix', $qtPrefix, '--output', 'build/review/runtime-attribution.json')
    if ($IsLinux) { $attributionArgs += @('--deployment', 'build/review/linux-deployment.json') }
    Invoke-Checked python $attributionArgs
    Invoke-Checked python @('scripts/classify-qt-binary-differences.py','--attribution','build/review/runtime-attribution.json','--qt-prefix',$qtPrefix,'--output','build/review/qt-binary-differences.json')
    Invoke-Checked python @('scripts/sbom.py', '--audit', 'build/review/deployment-audit.json', '--source', 'build/review/source-build.cdx.json', '--output', 'build/review/artifact-files.cdx.json', '--attribution', 'build/review/runtime-attribution.json')
    Invoke-Checked $aqtPython @('scripts/validate-sbom.py', 'build/review/source-build.cdx.json', 'build/review/artifact-files.cdx.json')
} elseif (!$IsMacOS) {
    Set-CiPhase 'installer-package'
    Invoke-Checked python (@('scripts/desktop.py', 'package', '--kind', 'installer') + $shared)
}
Set-CiPhase 'installer-fixtures'
if ($IsLinux) {
    New-Item -ItemType Directory -Force 'build/installer-tests/linux-packages' | Out-Null
    Copy-Item 'build/review/xdzip-ubuntu24.04-amd64.deb' 'build/installer-tests/linux-packages/product.deb'
    Copy-Item 'build/previous-product/previous.deb' 'build/installer-tests/linux-packages/previous.deb'
    foreach ($variant in @('1','2')) {
        Invoke-Checked python @('scripts/build-linux-installer.py', '--root', $auditRoot, '--audit', 'build/review/deployment-audit.json', '--output', "build/installer-tests/linux-packages/qa$variant.deb", '--report', "build/installer-tests/linux-packages/qa$variant.json", '--qa-variant', $variant)
    }
    Invoke-Checked python @('scripts/build-linux-installer.py', '--root', $auditRoot, '--audit', 'build/review/deployment-audit.json', '--output', 'build/installer-tests/linux-packages/qa-failure.deb', '--report', 'build/installer-tests/linux-packages/qa-failure.json', '--qa-variant', '2', '--qa-failure', 'postinst-once')
    Invoke-Checked python @('scripts/prepare-association-fixtures.py','--zip','tests/fixtures/zip/normal.zip','--output','build/installer-tests/association-fixtures')
}
if ($IsWindows) {
    New-Item -ItemType Directory -Force 'build/installer-tests/windows-packages' | Out-Null
    $installerBase = @('scripts/build-windows-installer.py','--root',$auditRoot,'--audit','build/review/deployment-audit.json','--iscc','build/installer-toolchain/compiler/ISCC.exe','--chinese','build/installer-toolchain/ChineseSimplified.isl')
    Copy-Item 'build/review/xdzip-windows-x64-setup.exe' 'build/installer-tests/windows-packages/product.exe'
    Copy-Item 'build/previous-product/previous.exe' 'build/installer-tests/windows-packages/previous.exe'
    foreach ($variant in @('1','2')) {
        Invoke-Checked python ($installerBase + @('--output',"build/installer-tests/windows-packages/qa$variant.exe",'--report',"build/installer-tests/windows-packages/qa$variant.json",'--qa-variant',$variant))
    }
    Invoke-Checked python @('scripts/prepare-association-fixtures.py','--zip','build/desktop/apps/desktop/m2-flat.zip','--output','build/installer-tests/association-fixtures')
}
if (!$IsMacOS -and !$ReleaseBuild) {
    Set-CiPhase 'installer-lifecycle'
    Invoke-Checked pwsh @('-NoProfile', '-File', 'scripts/ci-installer-lifecycle.ps1')
}
$commit = & git rev-parse HEAD
$distribution = if ($ReleaseBuild) {
    'Formal configuration candidate; package verification follows in a separate job'
} elseif ($IsMacOS) {
    'Native macOS SDK validation only; no Apple Silicon developer package'
} else {
    'Experimental developer build; native validation and package identity recorded for this commit'
}
@{ commit = $commit; platform = $qtHost; dependencyAuditMode = $auditMode; architecture = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString(); qt = '6.8.2'; rust = '1.99.0'; packaged = !$IsMacOS -or $ReleaseBuild; distribution = $distribution } |
    ConvertTo-Json | Set-Content 'build/review/build.json'
