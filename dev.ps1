# Opens the app in development mode.
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
Set-Location $PSScriptRoot
# Video player for live TV; downloaded only once.
& .\scripts\libmpv.ps1
& .\ui\node_modules\.bin\tauri.cmd dev
