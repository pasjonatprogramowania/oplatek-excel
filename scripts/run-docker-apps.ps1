[CmdletBinding()]
param(
    [ValidateSet('all', 'desktop', 'tablet')]
    [string]$Target = 'all',

    [switch]$Build,

    [string]$Avd = 'Pixel_API36'
)

$ErrorActionPreference = 'Stop'

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$distRoot = Join-Path $repoRoot 'dist-docker'
$apkPath = Join-Path $distRoot 'tablet-android\oplatek-tablet.apk'
$exePath = Join-Path $distRoot 'desktop-windows\oplatek-desktop.exe'

function Invoke-Bake {
    param([string]$BakeTarget)

    Push-Location $repoRoot
    try {
        & docker buildx bake $BakeTarget
        if ($LASTEXITCODE -ne 0) {
            throw "docker buildx bake $BakeTarget failed (exit $LASTEXITCODE)"
        }
    }
    finally {
        Pop-Location
    }
}

function Resolve-Adb {
    $adb = Get-Command adb -ErrorAction SilentlyContinue
    if ($adb) { return $adb.Source }

    $fallback = Join-Path $env:LOCALAPPDATA 'Android\Sdk\platform-tools\adb.exe'
    if (Test-Path $fallback) { return $fallback }

    throw "adb not found on PATH or at $fallback"
}

if ($Target -in @('all', 'tablet')) {
    if ($Build -or -not (Test-Path $apkPath)) {
        Invoke-Bake 'tablet-android'
    }

    $adb = Resolve-Adb
    $onlineDevice = & $adb devices | Select-String -Pattern '^\S+\s+device$'
    if (-not $onlineDevice) {
        $emulator = Join-Path $env:LOCALAPPDATA 'Android\Sdk\emulator\emulator.exe'
        if (-not (Test-Path $emulator)) {
            throw "No online Android device and emulator not found at $emulator"
        }
        Write-Host "Starting AVD $Avd..."
        Start-Process -FilePath $emulator -ArgumentList "-avd $Avd"
        & $adb wait-for-device
        $deadline = (Get-Date).AddSeconds(180)
        $booted = ''
        while ($booted -ne '1' -and (Get-Date) -lt $deadline) {
            Start-Sleep -Seconds 2
            $booted = (& $adb shell getprop sys.boot_completed | Out-String).Trim()
        }
        if ($booted -ne '1') {
            throw "AVD $Avd did not finish booting within 180s"
        }
    }

    & $adb install -r $apkPath
    if ($LASTEXITCODE -ne 0) {
        throw "adb install failed (exit $LASTEXITCODE)"
    }

    & $adb shell am start -n pl.oplatek.oplatek_tablet/.MainActivity
    if ($LASTEXITCODE -ne 0) {
        throw "adb shell am start failed (exit $LASTEXITCODE)"
    }
}

if ($Target -in @('all', 'desktop')) {
    if ($Build -or -not (Test-Path $exePath)) {
        Invoke-Bake 'desktop-windows'
    }

    Start-Process -FilePath $exePath -WorkingDirectory (Split-Path -Parent $exePath)
}
