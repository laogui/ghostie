param(
    [ValidateSet('x86_64-pc-windows-msvc')]
    [string]$Target = 'x86_64-pc-windows-msvc'
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
Set-Location (Split-Path $PSScriptRoot -Parent)

$binary = Join-Path (Get-Location) "target/$Target/release/ghostie.exe"
if (!(Test-Path $binary)) { throw "Build the release binary first: $binary" }
$nsh = Get-Command nsh -ErrorAction SilentlyContinue
if (!$nsh) { throw 'Packaging requires NSH CLI 0.4.0 on PATH.' }
$nshVersion = & nsh --version
if ($nshVersion -notlike 'nsh 0.4.0 *') { throw "Packaging requires NSH CLI 0.4.0, found: $nshVersion" }

$metadataJson = & cargo metadata --no-deps --format-version 1 --locked
if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
$metadata = $metadataJson | ConvertFrom-Json
$version = ($metadata.packages | Where-Object name -eq 'ghostie').version

$stage = Join-Path (Get-Location) 'target/nsh-package'
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
& nsh package crates/ghostie --target windows --out $stage --name Ghostie --id com.geekg.ghostie --app-version $version
if ($LASTEXITCODE -ne 0) { throw 'nsh package failed' }

$runner = Get-ChildItem $stage -Recurse -Filter '*.exe' | Where-Object { $_.Directory.Name -ne 'bin' } | Select-Object -First 1
if (!$runner) { throw 'NSH did not produce a Windows executable' }
$portable = $runner.Directory.FullName
$bundle = Join-Path $portable 'nsh'
if (!(Test-Path $bundle)) { throw "NSH resource directory is missing: $bundle" }
Copy-Item $binary $runner.FullName -Force
Copy-Item LICENSE (Join-Path $portable 'LICENSE.txt') -Force
Copy-Item 'crates/ghostie/assets/icons/LICENSE' (Join-Path $portable 'LICENSE-LUCIDE.txt') -Force

$dist = Join-Path (Get-Location) 'dist'
New-Item -ItemType Directory -Force $dist | Out-Null
$zip = Join-Path $dist 'Ghostie-windows-x64-portable.zip'
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path (Join-Path $portable '*') -DestinationPath $zip -Force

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
