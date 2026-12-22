# Installiert die Microsoft PowerToys (aufgerufen vom WandWerk-Setup, wenn sie noch fehlen).
# 1. Weg: winget (prüft die Prüfsumme selbst). 2. Weg: Setup vom GitHub-Projekt der PowerToys,
# ausgeführt nur mit gültiger Signatur von Microsoft.
# Rückgabe: 0 = installiert, 1 = nicht möglich
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

function Test-PowerToys {
    foreach ($k in 'HKCU:\Software\Classes\powertoys', 'HKLM:\Software\Classes\powertoys') {
        if ((Get-ItemProperty -Path $k -Name InstallScope -ErrorAction SilentlyContinue).InstallScope) { return $true }
    }
    return $false
}

if (Test-PowerToys) { exit 0 }

try {
    if (Get-Command winget.exe -ErrorAction SilentlyContinue) {
        Write-Output 'PowerToys: winget ...'
        & winget.exe install --id Microsoft.PowerToys --exact --source winget --scope user --silent --disable-interactivity --accept-package-agreements --accept-source-agreements | Out-Null
        if (Test-PowerToys) { exit 0 }
    }
} catch { Write-Output "winget: $_" }

$file = $null
try {
    Write-Output 'PowerToys: github.com/microsoft/PowerToys ...'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor 3072
    # Architektur des Systems, auch wenn dieses Skript in einer 32-Bit-PowerShell läuft
    $cpu = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
    $arch = if ($cpu -eq 'ARM64') { 'arm64' } else { 'x64' }
    $rel = Invoke-RestMethod -UseBasicParsing -Uri 'https://api.github.com/repos/microsoft/PowerToys/releases/latest' -Headers @{ 'User-Agent' = 'WandWerk-Setup' }
    $asset = $rel.assets | Where-Object { $_.name -match "^PowerToysUserSetup-[\d.]+-$arch\.exe$" } | Select-Object -First 1
    if (-not $asset) { throw 'Setup nicht gefunden / setup not found' }
    $file = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName() + '.exe')
    Invoke-WebRequest -UseBasicParsing -Uri $asset.browser_download_url -OutFile $file
    $sig = Get-AuthenticodeSignature $file
    if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation(,|$)') { throw 'Signatur ungueltig / invalid signature' }
    Start-Process -FilePath $file -ArgumentList '/install', '/quiet', '/norestart' -Wait
} catch {
    Write-Output "Fehler / error: $_"
} finally {
    if ($file) { Remove-Item $file -Force -ErrorAction SilentlyContinue }
}
if (Test-PowerToys) { exit 0 } else { exit 1 }
