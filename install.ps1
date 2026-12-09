$ErrorActionPreference = "Stop"

$installDir = Join-Path $env:LOCALAPPDATA "Programs\RustDir"
New-Item -ItemType Directory -Force -Path $installDir | Out-Null

$exeSrc = Join-Path $PSScriptRoot "rustdir.exe"
$exeDst = Join-Path $installDir "rustdir.exe"
Copy-Item -Path $exeSrc -Destination $exeDst -Force

$startMenu = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
$shortcutPath = Join-Path $startMenu "RustDir.lnk"
$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut($shortcutPath)
$shortcut.TargetPath = $exeDst
$shortcut.WorkingDirectory = $installDir
$shortcut.Save()

Write-Host "Installed RustDir to $exeDst"
Write-Host "Start Menu shortcut created at $shortcutPath"
