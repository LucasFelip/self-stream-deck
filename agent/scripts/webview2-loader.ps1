# The WebView2Loader.dll the manager needs beside it, when it needs one: a build with MinGW (GNU) loads it at run time, a build with Visual
# Studio (MSVC) carries it inside. Copies it beside -Exe and prints its path; prints nothing when the program does not ask for it.
param(
    [Parameter(Mandatory)][string]$Exe,        # ssd-manager.exe
    [Parameter(Mandatory)][string]$TargetDir   # the cargo target folder it was built in
)

$ErrorActionPreference = 'Stop'
$asks = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($Exe)).Contains('WebView2Loader.dll')
if (-not $asks) { return }
# the copy that came with the library this program was built with
$source = Get-ChildItem (Join-Path $TargetDir 'release\build\webview2-com-sys-*\out\x64\WebView2Loader.dll') |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $source) { throw "WebView2Loader.dll not found under $TargetDir (build the manager first)" }
$beside = Join-Path (Split-Path $Exe -Parent) 'WebView2Loader.dll'
Copy-Item $source.FullName $beside -Force
$beside
