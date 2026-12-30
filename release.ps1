# Tests, builds, signs and publishes a release. Users are offered it the next time they start a program.
#   pwsh -File release.ps1 -Notes notes.md            everything except publishing
#   pwsh -File release.ps1 -Notes notes.md -Publish   and publish it
# First raise the version in domino/installer/Cargo.toml, then commit and push.
param(
    [Parameter(Mandatory)][string]$Notes,
    [switch]$Publish,
    [string]$Account = 'mrtnbdnt',
    # The signing key. It must never be put on GitHub. Without it no update can be signed.
    [string]$Key = (Join-Path $HOME '.domino-modaros\update-key.pem')
)
$ErrorActionPreference = 'Stop'
$repo = "$Account/domino-modaros"
$Notes = (Resolve-Path $Notes).Path
Set-Location $PSScriptRoot
function Assert-Ok($what) { if ($LASTEXITCODE) { throw "$what failed" } }

$cargo = Join-Path $HOME '.cargo\bin\cargo.exe'
if (-not (Test-Path $cargo)) { $cargo = 'cargo' }
$openssl = Join-Path (Split-Path (Split-Path (Get-Command git).Source)) 'mingw64\bin\openssl.exe'
if (-not (Test-Path $openssl)) { $openssl = 'openssl' }
if (-not (Test-Path $Key)) { throw "The signing key is missing: $Key" }

$version = (Select-String -Path domino\installer\Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$env:GH_TOKEN = gh auth token --user $Account
Assert-Ok 'Signing in to GitHub'
$last = (gh release view -R $repo --json tagName -q .tagName) -replace '^v'
if ([version]$version -le [version]$last) { throw "Version $version is not newer than the published $last" }
if ($Publish) {
    if (git status --porcelain) { throw 'There are changes that are not committed' }
    if ((git rev-parse HEAD) -ne (gh api "repos/$repo/commits/main" -q .sha)) { throw 'This is not what is on GitHub. Push first' }
}

# Keeps the folder names of this computer out of the programs.
$env:RUSTFLAGS = "--remap-path-prefix=$HOME\.cargo=cargo --remap-path-prefix=$PSScriptRoot=src"
& $cargo test --release --manifest-path updater\Cargo.toml; Assert-Ok 'Updater tests'
& $cargo test --release --manifest-path modaros\Cargo.toml; Assert-Ok 'Modaros tests'
& $cargo test --release --manifest-path domino\Cargo.toml; Assert-Ok 'Domino tests'
& domino\build-installer.ps1
Set-Location $PSScriptRoot
& $cargo test --release --manifest-path domino\Cargo.toml -p domino-setup; Assert-Ok 'Setup tests'

$out = Join-Path $PSScriptRoot 'domino\dist\release'
if (Test-Path $out) { Remove-Item $out -Recurse -Force }
New-Item -ItemType Directory $out | Out-Null
$setup = Join-Path $out 'Domino-Modaros-Setup.exe'
$portable = Join-Path $out 'Domino-Modaros-portable.zip'
Copy-Item "domino\dist\Domino-Modaros-Setup-$version.exe" $setup
Copy-Item "domino\dist\Domino-Modaros-$version-portable.zip" $portable

foreach ($exe in $setup, 'domino\target\release\domino.exe', 'modaros\target\release\modaros.exe') {
    $text = [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes((Resolve-Path $exe)))
    if ($text.Contains($HOME, 'OrdinalIgnoreCase')) { throw "$exe holds a folder name of this computer" }
}

# update.txt: the signature, then what is signed. The programs check it before they run a new setup.
$sha = (Get-FileHash $setup -Algorithm SHA256).Hash.ToLower()
$signed = "domino-modaros update 1`nversion $version`nsize $((Get-Item $setup).Length)`nsha256 $sha`n"
$tmp = Join-Path ([IO.Path]::GetTempPath()) "sign-$PID"
[IO.File]::WriteAllText($tmp, $signed)
try {
    & $openssl pkeyutl -sign -rawin -inkey $Key -in $tmp -out "$tmp.sig"; Assert-Ok 'Signing'
    $sig = [Convert]::ToHexString([IO.File]::ReadAllBytes("$tmp.sig")).ToLower()
}
finally { Remove-Item $tmp, "$tmp.sig" -ErrorAction Ignore }
$update = Join-Path $out 'update.txt'
[IO.File]::WriteAllText($update, "$sig`n$signed")
& $cargo run -q --release --manifest-path updater\Cargo.toml --example check -- $update $setup; Assert-Ok 'Checking the signature'

$sums = Join-Path $out 'SHA256SUMS.txt'
$lines = $setup, $portable | ForEach-Object { "$((Get-FileHash $_ -Algorithm SHA256).Hash.ToLower())  $(Split-Path $_ -Leaf)" }
[IO.File]::WriteAllText($sums, ($lines -join "`n") + "`n")
Get-ChildItem $out | Select-Object Name, Length

if (-not $Publish) { "Version $version is ready in $out. Nothing was published."; return }
# A draft first, so nobody is offered a release whose files are still being uploaded.
gh release create "v$version" $setup $portable $update $sums -R $repo --target (git rev-parse HEAD) --draft --title "Domino & Modaros $version" --notes-file $Notes
Assert-Ok 'Uploading'
gh release edit "v$version" -R $repo --draft=false --latest; Assert-Ok 'Publishing'
& $cargo run -q --release --manifest-path updater\Cargo.toml --example look; Assert-Ok 'Trying the published update'
"Version $version is published."
