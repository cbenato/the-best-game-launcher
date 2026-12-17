# Builds the installer and the portable .zip without recording this computer's paths in them.
# With -Test, first runs the Rust tests with the same options, which reuses the compiled dependencies.
param([switch]$Test)
$ErrorActionPreference = 'Stop'
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
Set-Location $PSScriptRoot
# The separator allows paths with spaces.
$sep = [char]0x1f
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$rustup = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { "$env:USERPROFILE\.rustup" }
# The last matching rule wins: from the most general to the most specific.
$env:CARGO_ENCODED_RUSTFLAGS = @(
  "--remap-path-prefix=$env:USERPROFILE=/user"
  "--remap-path-prefix=$rustup=/rustup"
  "--remap-path-prefix=$cargo=/cargo"
  "--remap-path-prefix=$PSScriptRoot=/project"
) -join $sep
# Video player for live TV, bundled with the installer and the portable version.
& .\scripts\libmpv.ps1
if ($LASTEXITCODE) { throw 'Could not get libmpv' }
if ($Test) {
  cargo test --workspace --release --locked
  if ($LASTEXITCODE) { throw 'The tests failed' }
}
node scripts\notices.mjs
if ($LASTEXITCODE) { throw 'Could not generate the license notices' }
& .\ui\node_modules\.bin\tauri.cmd build
if ($LASTEXITCODE) { throw 'The build failed' }
$exe = "$PSScriptRoot\target\release\clauncher.exe"
$bytes = [IO.File]::ReadAllBytes($exe)
foreach ($encoding in [Text.Encoding]::GetEncoding(28591), [Text.Encoding]::Unicode) {
  $text = $encoding.GetString($bytes)
  foreach ($private in $env:USERPROFILE, $PSScriptRoot, $cargo, $rustup) {
    foreach ($form in $private, $private.Replace('\', '/')) {
      if ($text.IndexOf($form, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "The program still contains the path $form" }
    }
  }
}
$version = (Get-Content src-tauri\tauri.conf.json -Raw | ConvertFrom-Json).version
$bundle = "$PSScriptRoot\target\release\bundle"
$portable = "$bundle\portable\The Best Game Launcher"
if (Test-Path "$bundle\portable") { Remove-Item "$bundle\portable" -Recurse -Force }
New-Item -ItemType Directory $portable | Out-Null
Copy-Item $exe "$portable\The Best Game Launcher.exe"
Copy-Item LICENSE, THIRD-PARTY-NOTICES.md $portable
New-Item -ItemType Directory "$portable\lib" | Out-Null
Copy-Item src-tauri\lib\libmpv-2.dll "$portable\lib\"

New-Item -ItemType File "$portable\portable.txt" | Out-Null
Compress-Archive $portable "$bundle\portable\The Best Game Launcher_${version}_x64-portable.zip"
"Version $version ready in target\release\bundle (nsis and portable), without this computer's paths."
