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
"`t" | Out-Null
$t = "`t"; $b = "Windows.UI.Xaml.Media.SolidColorBrush"
Set-Content r1.txt "Taskbar.TaskbarBackground > Rectangle#BackgroundFill${t}Fill${t}$b${t}#00000000`nTaskbar.TaskbarBackground > Rectangle#BackgroundStroke${t}Fill${t}$b${t}#00000000"
& $x rules r1.txt; Start-Sleep 1; Shot-Bar "1-fill"
& $x dump "$PWD\tree2.txt"
& $x accent 2 00000000; Start-Sleep 1; Shot-Bar "2-clear"
# taskbar'in hemen arkasina renkli pencere
$r = Get-Rect (Get-Tray)
$f = New-Object Windows.Forms.Form; $f.FormBorderStyle = 'None'; $f.StartPosition = 'Manual'; $f.ShowInTaskbar = $false
$f.BackColor = 'Magenta'; $f.Bounds = New-Object Drawing.Rectangle $r.L, $r.T, 700, ($r.B - $r.T); $f.TopMost = $true; $f.Show()
Add-Type 'using System;using System.Runtime.InteropServices;public class Z{[DllImport("user32.dll")]public static extern bool SetWindowPos(IntPtr h,IntPtr a,int x,int y,int w,int c,uint f);}'
[Z]::SetWindowPos($f.Handle, (Get-Tray), 0,0,0,0, 0x13) | Out-Null
[Windows.Forms.Application]::DoEvents(); Start-Sleep 1; [Windows.Forms.Application]::DoEvents(); Shot-Bar "3-behind"
& $x accent 3 00000000; Start-Sleep 1; Shot-Bar "4-blur"
& $x accent 4 40000000; Start-Sleep 1; Shot-Bar "5-acrylic"
& $x accent 1 ff0000ff; Start-Sleep 1; Shot-Bar "6-opaque"
& $x accent 0 0; Start-Sleep 1; Shot-Bar "7-none"
foreach ($s in "Rectangle#BackgroundFill","Taskbar.TaskListButton","Taskbar.TaskListLabeledButtonPanel","Taskbar.TaskListButton > Border#BackgroundElement","Taskbar.TaskListButton > Image#Icon","Rectangle#RunningIndicator","SystemTray.DateTimeIconContent","TextBlock#TimeInnerTextBlock","Taskbar.TaskbarBackground","Taskbar.TaskbarFrame","Grid#RootGrid") { & $x props "$PWD\props.txt" $s | Out-Null }
"@@TREE"; Get-Content $tmp; "@@LOG"; Get-Content tree2.txt | Select-String "hr=" | % Line; "@@PROPS"; Get-Content props.txt
