. "$PSScriptRoot/lib.ps1"; Prep
Set-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize EnableTransparency 1
"saydamlik: $((gp HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize).EnableTransparency)"
Start-Process $Exe "--tray"; Wait-Link | Out-Null; App "--close-settings"; Set-Theme "scene=9"; Start-Sleep 14
$sb = "SearchUx.SearchUI.SearchBoxButton"; $bf = "Taskbar.TaskbarBackground > Rectangle#BackgroundFill|Fill"
function Try($n, $r) { Set-Content r.txt (@($r) -replace '\|', "`t") -Encoding utf8; App "--rules", "r.txt"; Start-Sleep -m 1200; Shot-Bar $n; App "--dump", "$n.txt"; Write-Host "@@LOG $n $((gi "$n.txt" -ea 0).Length)"; Get-Content "$n.txt" -ea 0 | Select-String "make |create |^set |^revert|hr=" | select -Last 14 | % { Write-Host $_.Line } }
$b = "$bf|#00000000"
Try "s0" @($b)
Try "s1-opak" @($b, "$sb > Border#BackgroundElement|Opacity|0.15")
Try "s2-dark" @($b, "$sb|RequestedTheme|Dark")
Try "s3-2" @($b, "$sb|RequestedTheme|2")
Try "s4-grid" @($b, "SearchUx.SearchUI.SearchButtonRootGrid|RequestedTheme|Dark")
Try "s5-frame" @($b, "Taskbar.TaskbarFrame|RequestedTheme|Dark", "SystemTray.SystemTrayFrame|RequestedTheme|Dark")
Try "s6-renk" @($b, "$sb > Border#BackgroundElement|Background|#30000000", "$sb > TextBlock#SearchBoxTextBlock|Foreground|#FFFF0000")
Try "s7-btn" @($b, "$sb|Foreground|#FFFF0000", "$sb|Background|#30000000")
$a = "@Windows.UI.Xaml.Media.AcrylicBrush"
Try "a1" @("$bf|$a;BackgroundSource=HostBackdrop;TintColor=#FF000000;TintOpacity=0.3;FallbackColor=#80FF0000")
Try "a2" @("$bf|$a;TintColor=#FF000000;TintOpacity=0.3;TintLuminosityOpacity=0.2;FallbackColor=#80FF0000;BackgroundSource=HostBackdrop")
Try "a3" @("$bf|$a;BackgroundSource=0;AlwaysUseFallback=False")
App "--dump", "$PWD\full.txt"; "satir: $((Get-Content full.txt).Count)"; Get-Content full.txt -Tail 30
App "--exit"
