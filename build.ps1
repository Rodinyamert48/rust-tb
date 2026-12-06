# RustTB'yi Windows'ta derler: once XAML DLL'i, sonra DLL'i gomulu tek exe.
# Kullanim:  powershell -ExecutionPolicy Bypass -File build.ps1
$ErrorActionPreference = "Stop"
$target = "x86_64-pc-windows-msvc"
if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { $target = "aarch64-pc-windows-msvc" }

cargo build -p rusttb-xaml --release --target $target
$env:RUSTTB_XAML_DLL = "$PSScriptRoot\target\$target\release\rusttb_xaml.dll"
cargo build -p rusttb --release --target $target
Remove-Item Env:\RUSTTB_XAML_DLL

New-Item -ItemType Directory -Force "$PSScriptRoot\dist" | Out-Null
Copy-Item "$PSScriptRoot\target\$target\release\rusttb.exe" "$PSScriptRoot\dist\RustTB.exe" -Force
Write-Host "Hazir: dist\RustTB.exe" -ForegroundColor Green
