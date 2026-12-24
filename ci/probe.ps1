. "$PSScriptRoot/lib.ps1"
$v = Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion"
"OS: $($v.ProductName) $($v.CurrentBuildNumber).$($v.UBR)"
"Session: $((Get-Process -Id $PID).SessionId) explorer: $((Get-Process explorer -ea 0 | % { "$($_.Id)/$($_.SessionId)" }) -join ',')"
if (-not (Get-Process explorer -ea 0)) { Start-Process explorer; Start-Sleep 8 }
"Tray: $(Get-Tray)"; Get-Rect (Get-Tray)
Shot-Full "before"
$arch = $env:PROCESSOR_ARCHITECTURE
$a = if ($arch -eq "ARM64") { "arm64" } else { "x64" }
gh release download v1.0.0 -R $env:GITHUB_REPOSITORY -p "RustTB-$a.exe" -D old
$p = Start-Process "old/RustTB-$a.exe" -PassThru
Start-Sleep 12
"alive: $(-not $p.HasExited) exit: $($p.ExitCode)"
Shot-Full "old"
"bridge: $([W]::FindWindowExW([IntPtr](-3), 0, 'RustTB_XamlBridge', $null))"
"dll in explorer: $((Get-Process explorer | % Modules | ? ModuleName -like '*rusttb*').FileName)"
"explorer pids: $((Get-Process explorer).Id)"
$s = [W]::FindWindowW("RustTB_Settings", $null); "settings: $s"
if ($s -ne 0) { "status: "; Get-Rect $s }
"WS MB: $((Get-Process -Id $p.Id -ea 0).WorkingSet64/1MB)"
Get-WinEvent -FilterHashtable @{LogName='Application';ProviderName='Application Error'} -MaxEvents 3 -ea 0 | % Message
