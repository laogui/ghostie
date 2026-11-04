# Builds dist/Ghostie-windows-x64.msix for Microsoft Store submission.
# The Store re-signs the package, so it is left unsigned here.
#
# Identity values come from Partner Center > your app > Product identity:
#   MSIX_IDENTITY_NAME          e.g. 12345YourName.Ghostie
#   MSIX_PUBLISHER              e.g. CN=ABCDEF12-3456-7890-ABCD-EF1234567890
#   MSIX_PUBLISHER_DISPLAY_NAME e.g. Your Name
# Without them the script still builds a package with placeholder identity,
# which is fine for checking the build but will be rejected by the Store.
param(
    [ValidateSet('x86_64-pc-windows-msvc')]
    [string]$Target = 'x86_64-pc-windows-msvc'
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
Set-Location (Split-Path $PSScriptRoot -Parent)

$binary = Join-Path (Get-Location) "target/$Target/release/ghostie.exe"
if (!(Test-Path $binary)) { throw "Build the release binary first: $binary" }

$metadataJson = & cargo metadata --no-deps --format-version 1 --locked
if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
$metadata = $metadataJson | ConvertFrom-Json
$version = ($metadata.packages | Where-Object name -eq 'ghostie').version
# The Store needs four numeric parts and the last one must be 0.
$core = ($version -split '[-+]')[0]
$msixVersion = "$core.0"

function Get-Setting([string]$name, [string]$fallback) {
    $value = [Environment]::GetEnvironmentVariable($name)
    if ([string]::IsNullOrWhiteSpace($value)) {
        Write-Warning "$name is not set; using placeholder '$fallback'. The Store will reject this package."
        return $fallback
    }
    return $value.Trim()
}
$identityName = Get-Setting 'MSIX_IDENTITY_NAME' 'Ghostie.Dev'
$publisher = Get-Setting 'MSIX_PUBLISHER' 'CN=Ghostie Dev'
$publisherDisplayName = Get-Setting 'MSIX_PUBLISHER_DISPLAY_NAME' 'Ghostie'
$displayName = [Environment]::GetEnvironmentVariable('MSIX_DISPLAY_NAME')
if ([string]::IsNullOrWhiteSpace($displayName)) { $displayName = 'Ghostie' }

$layout = Join-Path (Get-Location) 'target/package-msix/layout'
$dist = Join-Path (Get-Location) 'dist'
if (Test-Path $layout) { Remove-Item -Recurse -Force $layout }
New-Item -ItemType Directory -Force $layout, $dist | Out-Null

Copy-Item $binary (Join-Path $layout 'Ghostie.exe')
Copy-Item -Recurse 'packaging/msix/Assets' (Join-Path $layout 'Assets')
Copy-Item LICENSE (Join-Path $layout 'LICENSE.txt')

function Escape-Xml([string]$s) { [System.Security.SecurityElement]::Escape($s) }
$manifest = Get-Content -Raw -Encoding UTF8 'packaging/msix/AppxManifest.xml'
$manifest = $manifest.Replace('{{IDENTITY_NAME}}', (Escape-Xml $identityName)).
    Replace('{{PUBLISHER}}', (Escape-Xml $publisher)).
    Replace('{{PUBLISHER_DISPLAY_NAME}}', (Escape-Xml $publisherDisplayName)).
    Replace('{{DISPLAY_NAME}}', (Escape-Xml $displayName)).
    Replace('{{VERSION}}', $msixVersion)
if ($manifest -match '\{\{[A-Z_]+\}\}') { throw "Unfilled manifest placeholder: $($Matches[0])" }
[System.IO.File]::WriteAllText((Join-Path $layout 'AppxManifest.xml'), $manifest, (New-Object System.Text.UTF8Encoding $false))

# Index the scaled logos so Windows picks the right size.
$kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits/10/bin'
$sdkBin = Get-ChildItem $kits -Directory -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -match '^10\.' -and (Test-Path (Join-Path $_.FullName 'x64/makeappx.exe')) } |
    Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1
if (!$sdkBin) { throw 'makeappx.exe not found; install the Windows 10/11 SDK' }
$makeappx = Join-Path $sdkBin.FullName 'x64/makeappx.exe'
$makepri = Join-Path $sdkBin.FullName 'x64/makepri.exe'

Push-Location $layout
try {
    & $makepri createconfig /cf priconfig.xml /dq zh-CN /o | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'makepri createconfig failed' }
    & $makepri new /pr . /cf priconfig.xml /of resources.pri /o
    if ($LASTEXITCODE -ne 0) { throw 'makepri new failed' }
    Remove-Item priconfig.xml
} finally { Pop-Location }

$msix = Join-Path $dist 'Ghostie-windows-x64.msix'
& $makeappx pack /d $layout /p $msix /o
if ($LASTEXITCODE -ne 0) { throw 'makeappx pack failed' }
Write-Host "Created $msix (identity $identityName, version $msixVersion)"
