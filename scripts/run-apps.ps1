[CmdletBinding()]
param(
    [ValidateSet('all', 'desktop', 'tablet')]
    [string]$Target = 'all',

    [switch]$SkipBuild,

    [string]$Avd = 'Pixel_API36'
)

$ErrorActionPreference = 'Stop'

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$tabletDir = Join-Path $repoRoot 'tablet'
$desktopDir = Join-Path $repoRoot 'desktop'
$apkPath = Join-Path $tabletDir 'build\app\outputs\flutter-apk\app-release.apk'
$exePath = Join-Path $desktopDir 'src-tauri\target\release\oplatek-desktop.exe'

function Resolve-Flutter {
    $cmd = Get-Command flutter -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }

    $candidates = @(
        (Join-Path $env:USERPROFILE 'flutter\bin\flutter.bat'),
        'C:\flutter\bin\flutter.bat',
        'C:\src\flutter\bin\flutter.bat'
    )
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path $candidate)) { return $candidate }
    }

    throw "Nie znaleziono Flutter SDK (sprawdzono PATH, $env:USERPROFILE\flutter, C:\flutter, C:\src\flutter)."
}

function Resolve-Adb {
    $cmd = Get-Command adb -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }

    $fallback = Join-Path $env:LOCALAPPDATA 'Android\Sdk\platform-tools\adb.exe'
    if (Test-Path $fallback) { return $fallback }

    throw "Nie znaleziono adb (sprawdzono PATH oraz $fallback)."
}

if ($Target -in @('all', 'tablet')) {
    if (-not $SkipBuild -or -not (Test-Path $apkPath)) {
        $flutter = Resolve-Flutter
        Write-Host "Budowanie APK Flutter ($tabletDir)..."
        Push-Location $tabletDir
        try {
            & $flutter build apk --release
            if ($LASTEXITCODE -ne 0) {
                throw "flutter build apk --release zakończył się błędem (exit $LASTEXITCODE)"
            }
        }
        finally {
            Pop-Location
        }
    }

    $adb = Resolve-Adb
    $onlineDevice = & $adb devices | Select-String -Pattern '^\S+\s+device$'
    if (-not $onlineDevice) {
        $emulator = Join-Path $env:LOCALAPPDATA 'Android\Sdk\emulator\emulator.exe'
        if (-not (Test-Path $emulator)) {
            throw "Brak uruchomionego urządzenia Android i nie znaleziono emulatora: $emulator"
        }
        Write-Host "Uruchamianie emulatora AVD $Avd..."
        Start-Process -FilePath $emulator -ArgumentList "-avd $Avd"
        & $adb wait-for-device
        $deadline = (Get-Date).AddSeconds(180)
        $booted = ''
        while ($booted -ne '1' -and (Get-Date) -lt $deadline) {
            Start-Sleep -Seconds 2
            $booted = (& $adb shell getprop sys.boot_completed | Out-String).Trim()
        }
        if ($booted -ne '1') {
            throw "Emulator AVD $Avd nie uruchomił się w ciągu 180 s."
        }
    }

    Write-Host "Instalowanie i uruchamianie APK na emulatorze..."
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
    if (-not $SkipBuild -or -not (Test-Path $exePath)) {
        Write-Host "Budowanie binarki desktopowej Tauri ($desktopDir)..."
        Push-Location $desktopDir
        try {
            & npm run tauri build -- --no-bundle
            if ($LASTEXITCODE -ne 0) {
                throw "npm run tauri build -- --no-bundle zakończył się błędem (exit $LASTEXITCODE)"
            }
        }
        finally {
            Pop-Location
        }
    }

    Write-Host "Uruchamianie aplikacji desktopowej: $exePath"
    Start-Process -FilePath $exePath -WorkingDirectory (Split-Path -Parent $exePath)
}
