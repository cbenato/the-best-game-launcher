# Opens the app in development mode.
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
Set-Location $PSScriptRoot
& .\ui\node_modules\.bin\tauri.cmd dev
