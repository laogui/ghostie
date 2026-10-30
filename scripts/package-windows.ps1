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
$dist = Join-Path (Get-Location) 'dist'
$portable = Join-Path (Get-Location) 'target/package-windows/Ghostie'
if (Test-Path $portable) { Remove-Item -Recurse -Force $portable }
New-Item -ItemType Directory -Force $dist, $portable | Out-Null
Copy-Item $binary (Join-Path $portable 'Ghostie.exe')
Copy-Item LICENSE (Join-Path $portable 'LICENSE.txt')
Compress-Archive -Path $portable -DestinationPath (Join-Path $dist 'Ghostie-windows-x64-portable.zip') -Force

$iscc = Get-Command ISCC.exe -ErrorAction SilentlyContinue
if ($iscc) {
    $compiler = $iscc.Source
} else {
    $compiler = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6/ISCC.exe'
}
if (!(Test-Path $compiler)) { throw 'Install Inno Setup 6 or add ISCC.exe to PATH' }
& $compiler "/DAppVersion=$version" "/DSourceDir=$portable" "/DOutputDir=$dist" "$PSScriptRoot/windows-installer.iss"
if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed' }
if (!(Test-Path (Join-Path $dist 'Ghostie-windows-x64-setup.exe'))) { throw 'Installer was not created' }
Get-ChildItem $dist
