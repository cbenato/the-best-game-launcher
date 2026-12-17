# Downloads libmpv-2.dll, the video player for live TV, into src-tauri\lib.
# It is the LGPL build of mpv (no GPL parts), so the launcher can stay under the MIT license.
# Usage: .\scripts\libmpv.ps1   (-Force downloads again even if the file is there)
param([switch]$Force)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$lib = Join-Path $PSScriptRoot '..\src-tauri\lib'
$dll = Join-Path $lib 'libmpv-2.dll'
if ((Test-Path $dll) -and -not $Force) {
  'libmpv-2.dll is already in src-tauri\lib'
  exit 0
}
New-Item -ItemType Directory -Force $lib | Out-Null
$headers = @{ 'User-Agent' = 'the-best-game-launcher-build' }
if ($env:GITHUB_TOKEN) { $headers.Authorization = "Bearer $env:GITHUB_TOKEN" }
$release = Invoke-RestMethod 'https://api.github.com/repos/zhongfly/mpv-winbuild/releases/latest' -Headers $headers
# The x86_64 build without "v3", which runs on any 64-bit processor.
$asset = $release.assets | Where-Object { $_.name -match '^mpv-dev-lgpl-x86_64-\d.*\.7z$' } | Select-Object -First 1
if (-not $asset) { throw 'The latest mpv-winbuild release has no LGPL libmpv for x86_64' }
$temp = Join-Path ([IO.Path]::GetTempPath()) ('libmpv-' + [guid]::NewGuid())
New-Item -ItemType Directory $temp | Out-Null
try {
  $archive = Join-Path $temp $asset.name
  Invoke-WebRequest $asset.browser_download_url -OutFile $archive -Headers @{ 'User-Agent' = 'the-best-game-launcher-build' }
  $sevenZip = (Get-Command 7z -ErrorAction SilentlyContinue).Source
  if (-not $sevenZip -and (Test-Path "$env:ProgramFiles\7-Zip\7z.exe")) { $sevenZip = "$env:ProgramFiles\7-Zip\7z.exe" }
  if ($sevenZip) {
    & $sevenZip e $archive libmpv-2.dll "-o$temp" -y | Out-Null
  } else {
    # The tar that comes with Windows 10 and 11 also reads .7z files.
    tar -xf $archive -C $temp libmpv-2.dll
  }
  if ($LASTEXITCODE -or -not (Test-Path "$temp\libmpv-2.dll")) { throw 'Could not extract libmpv-2.dll. Install 7-Zip and try again' }
  Copy-Item "$temp\libmpv-2.dll" $dll -Force
  "libmpv-2.dll ($($asset.name)) saved in src-tauri\lib"
} finally {
  Remove-Item $temp -Recurse -Force -ErrorAction SilentlyContinue
}
