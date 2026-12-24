. "$PSScriptRoot/lib.ps1"; Prep
function Ini($k) { ((Get-Content "$env:APPDATA\RustTB\config.ini") -match "^$k=")[0] -replace '^.*?=' }
function Win { [W]::FindWindowW("RustTB_Settings2", $null) }
function Click($x, $y) { $r = Get-Rect (Win); $o = Origin; [T]::SetCursorPos($o[0] + $x, $o[1] + $y) | Out-Null; Start-Sleep -m 150; [T]::mouse_event(2,0,0,0,0); Start-Sleep -m 60; [T]::mouse_event(4,0,0,0,0); Start-Sleep -m 350 }
Add-Type 'using System;using System.Runtime.InteropServices;public class C{[StructLayout(LayoutKind.Sequential)]public struct P{public int X,Y;}[DllImport("user32.dll")]public static extern bool ClientToScreen(IntPtr h,ref P p);}'
function Origin { $p = New-Object C+P; [C]::ClientToScreen((Win), [ref]$p) | Out-Null; $p.X, $p.Y }
Start-Process $Exe; Start-Sleep 4
Check "ilk calistirmada ayarlar aciliyor" ((Win) -ne 0)
[W]::SetForegroundWindow((Win)) | Out-Null; $s = Wait-Link; Shot-Full "00-ilk"
0..5 | % { App "--settings", "$_"; Start-Sleep -m 700; Shot-Full "0$($_+1)-sayfa$_" }
App "--settings", "0"; Start-Sleep -m 500
$r = Get-Rect (Win); Write-Host "pencere $($r.L),$($r.T) $($r.R-$r.L)x$($r.B-$r.T)"
# Kenar cubugundan sayfaya gercek tiklama, sonra ilk hazir tema
Click 100 144; Shot-Full "10-temalar-tik"
Click 320 270; Start-Sleep 1; Check "tema tiklamasi" ((Ini "scene") -eq "0" -or (Ini "scene") -eq "2") "scene=$(Ini scene)"
Click 100 100; Start-Sleep -m 300
# Sahne kutulari: 3. sahne (Kutup) ilk satirda, 4. sahne Akan gradyan
$o = Origin; $cw = $r.R - $r.L - 16 - 216 - 56; $cols = [Math]::Floor($cw / 180); $tw = ($cw - ($cols - 1) * 8) / $cols
function Tile($i) { Click ([int](244 + ($i % $cols) * ($tw + 8) + $tw / 2)) ([int](148 + [Math]::Floor($i / $cols) * 90 + 60)) }
Tile 3; Start-Sleep 1; Check "sahne kutusu: gradyan" ((Ini "scene") -eq "1") "scene=$(Ini scene)"
Tile 4; Start-Sleep 1; Check "sahne kutusu: dalgalar" ((Ini "scene") -eq "3") "scene=$(Ini scene)"
# Genel anahtar
$hgt = $r.B - $r.T - 39; $o = Origin
$cr = New-Object W+RECT; $ch = 0
Add-Type 'using System;using System.Runtime.InteropServices;public class R{[DllImport("user32.dll")]public static extern bool GetClientRect(IntPtr h,out W2 r);[StructLayout(LayoutKind.Sequential)]public struct W2{public int L,T,R,B;}}'
$q = New-Object R+W2; [R]::GetClientRect((Win), [ref]$q) | Out-Null; $ch = $q.B
Click 100 ($ch - 104); Start-Sleep 1; Check "kapatma anahtari" ((Ini "enabled") -eq "0"); Shot-Full "11-kapali"
Click 100 ($ch - 104); Start-Sleep 1; Check "acma anahtari" ((Ini "enabled") -eq "1")
# Kaydirici: Cam ve sekil sayfasinda surukleme
App "--set", "glass=1"; Click 100 188; Shot-Full "12-cam"
$px = $q.R; $x1 = $px - 28 - 16 - 330 + 40; $before = Ini "margin_x"
foreach ($y in 196..700) { if ($y % 25) { continue } }
[T]::mouse_event(0x0800,0,0,-240,0); Start-Sleep -m 400; Shot-Full "13-kaydirma"
# Renk secici
App "--settings", "2"; Start-Sleep -m 500
Click 500 ($q.B - $q.B + 148 + 42 + 50 + 23); Shot-Full "14-renk"
Click 500 ($q.B - $q.B + 148 + 42 + 50 + 50 + 101); Start-Sleep 1; Check "renk paleti" ((Ini "glass_color") -ne "#000000") "$(Ini glass_color)"
Click 500 ($q.B - $q.B + 148 + 42 + 50 + 23); Click ([int]($px - 28 - 16 - 200)) ($q.B - $q.B + 148 + 42 + 50 + 50 + 23); Start-Sleep 1
Check "kaydirici" ([int](Ini "glass_alpha") -gt 10) "glass_alpha=$(Ini glass_alpha)"
Shot-Full "15-son"
App "--close-settings"; Start-Sleep 1; Check "ayarlar kapaniyor" ((Win) -eq 0)
Start-Process $Exe -Wait; Start-Sleep 1; Check "ikinci calistirma ayarlari acar" ((Win) -ne 0); Check "tek kopya" (@(Get-Process RustTB).Count -eq 1)
App "--exit"; Start-Sleep 2; Check "surec kapandi" (!(Get-Process RustTB -ea 0))
Finish
