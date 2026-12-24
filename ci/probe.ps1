. "$PSScriptRoot/lib.ps1"
$v = Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion"
"OS: $($v.ProductName) $($v.CurrentBuildNumber).$($v.UBR)"
"procs: $((Get-Process | ? { $_.MainWindowHandle -ne 0 -or $_.Name -match 'OOBE|CloudExp|WWAHost|Shell' } | % { $_.Name }) -join ',')"
Get-Process | ? Name -match 'WWAHost|OOBE|CloudExperience|WebExperience' | Stop-Process -Force -ea 0
Get-Process WindowsTerminal, conhost -ea 0 | % { [W]::ShowWindow($_.MainWindowHandle, 6) } | Out-Null
$x = "./target/release/xprobe.exe"; Copy-Item target/release/rusttb_xaml.dll target/release/deps -ea 0
$tmp = "$PWD\tree.txt"
Start-Sleep 3
& $x inject; Start-Sleep 4
& $x dump $tmp
Shot-Full "0"
$t = "`t"
function Rules($name, $arr) { Set-Content "$name.txt" ($arr -replace '\|', $t); & $x rules "$name.txt"; Start-Sleep 1; Shot-Bar $name; & $x dump "$PWD\log.txt" | Out-Null }
$base = @("Taskbar.TaskbarBackground > Rectangle#BackgroundFill|Fill|#00000000","Taskbar.TaskbarBackground > Rectangle#BackgroundStroke|Fill|#00000000","Rectangle#ScreenEdgeStroke|Fill|#00000000")
Rules "a1-fill" $base
$r = Get-Rect (Get-Tray)
$f = New-Object Windows.Forms.Form; $f.FormBorderStyle = 'None'; $f.StartPosition = 'Manual'; $f.ShowInTaskbar = $false
$f.BackColor = 'Magenta'; $f.Bounds = New-Object Drawing.Rectangle $r.L, $r.T, 700, ($r.B - $r.T); $f.TopMost = $true; $f.Show()
Add-Type 'using System;using System.Runtime.InteropServices;public class Z{[DllImport("user32.dll")]public static extern bool SetWindowPos(IntPtr h,IntPtr a,int x,int y,int w,int c,uint f);}'
[Z]::SetWindowPos($f.Handle, (Get-Tray), 0,0,0,0, 0x13) | Out-Null
[Windows.Forms.Application]::DoEvents(); Start-Sleep 1; [Windows.Forms.Application]::DoEvents(); Shot-Bar "a2-behind"
foreach ($m in @(2,"00000000"),@(3,"00000000"),@(4,"40000000"),@(1,"ff0000ff"),@(0,"0")) { & $x accent $m[0] $m[1]; Start-Sleep 1; Shot-Bar "a3-accent$($m[0])" }
Shot-Full "a4-full"
& $x accent 2 00000000
Rules "b1-icons" ($base + @("Taskbar.TaskListButton > Image#Icon|Width|32","Taskbar.TaskListButton > Image#Icon|Height|32","AnimatedVisualPlayer#Icon|Width|32","AnimatedVisualPlayer#Icon|Height|32"))
Rules "b2-indicator" ($base + @("Rectangle#RunningIndicator|Fill|#FFFF0000","Rectangle#RunningIndicator|Height|5","Rectangle#RunningIndicator|Width|20","Border#BackgroundElement|CornerRadius|14","Border#BackgroundElement|Background|#8000FF00"))
Rules "b3-clock" ($base + @("TextBlock#TimeInnerTextBlock|Foreground|#FF0000FF","TextBlock#TimeInnerTextBlock|FontSize|18","TextBlock#TimeInnerTextBlock|FontWeight|Bold","TextBlock#TimeInnerTextBlock|FontFamily|Consolas","TextBlock#DateInnerTextBlock|Visibility|Collapsed","SystemTray.AdaptiveTextBlock > TextBlock#InnerTextBlock|Foreground|#FFFF0000"))
Rules "b4-hide" ($base + @("SystemTray.Stack#NotifyIconStack|Visibility|Collapsed","SystemTray.OmniButton#ControlCenterButton|Visibility|Collapsed","SystemTray.NotificationAreaIcons|Visibility|Collapsed","SystemTray.Stack#ShowDesktopStack|Visibility|Collapsed"))
Rules "b5-margin" ($base + @("Grid#SystemTrayFrameGrid|Margin|0,0,60,0","Taskbar.TaskListButton|Margin|8,0,8,0","ItemsRepeater#TaskbarFrameRepeater|Opacity|0.5","SearchUx.SearchUI.SearchBoxButton > Border#BackgroundElement|Background|#40FFFFFF","SearchUx.SearchUI.SearchBoxButton > Border#BackgroundElement|BorderThickness|0"))
Rules "c-restored" @("Nope|X|1")
$f.Close(); & $x accent 0 0; Start-Sleep 1; Shot-Bar "c2-restored"
"@@LOG"; Get-Content log.txt | Select-String "hr=|yok" | % Line | Sort-Object -Unique
