# Builds Domino, Modaros (from ..\modaros), then the setup program that holds both, into .\dist
#   pwsh -File build-installer.ps1
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$cargo = Join-Path $HOME '.cargo\bin\cargo.exe'
if (-not (Test-Path $cargo)) { $cargo = 'cargo' }

& $cargo build --release -p domino
if ($LASTEXITCODE) { throw 'Domino build failed' }
$modaros = Join-Path $PSScriptRoot '..\modaros'
if (-not (Test-Path $modaros)) { throw "Modaros is missing: $modaros" }
& $cargo build --release --manifest-path (Join-Path $modaros 'Cargo.toml')
if ($LASTEXITCODE) { throw 'Modaros build failed' }
& $cargo build --release -p domino-setup
if ($LASTEXITCODE) { throw 'Installer build failed' }

$version = (Select-String -Path installer\Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
New-Item -ItemType Directory -Force -Path dist | Out-Null
$setup = "dist\Domino-Modaros-Setup-$version.exe"
Copy-Item target\release\domino-setup.exe $setup -Force

$portable = "dist\Domino-Modaros-$version-portable.zip"
$stage = Join-Path ([IO.Path]::GetTempPath()) "domino-portable-$version"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Path $stage | Out-Null
Copy-Item target\release\domino.exe, README.md $stage
Copy-Item samples\demo-shirt-aama.dxf, (Join-Path $modaros 'target\release\modaros.exe') $stage
Copy-Item (Join-Path $modaros 'README.md') (Join-Path $stage 'README - Modaros.md')
Compress-Archive -Path "$stage\*" -DestinationPath $portable -Force
Remove-Item $stage -Recurse -Force

Get-Item $setup, $portable | Select-Object Name, @{ n = 'MB'; e = { [math]::Round($_.Length / 1MB, 2) } }
