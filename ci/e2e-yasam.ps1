. "$PSScriptRoot/lib.ps1"; Prep
$base = Avg 0.06 0.14; $red = 255,0,0
function Usage($name, $sec = 8) {
  $p = Get-Process RustTB; $c = $p.TotalProcessorTime.TotalMilliseconds; $e0 = (Get-Process explorer | measure CPU -Sum).Sum; Start-Sleep $sec; $p.Refresh()
  $cpu = ($p.TotalProcessorTime.TotalMilliseconds - $c) / ($sec * 10); $s = Status
  Write-Host ("@@OLCUM {0}: ozel {1:n1} MB, calisma kumesi {2:n1} MB, islemci %{3:n2} (tek cekirdek), {4} fps" -f $name, ($p.PrivateMemorySize64 / 1MB), ($p.WorkingSet64 / 1MB), $cpu, $s.fps)
  , @(($p.PrivateMemorySize64 / 1MB), $cpu, [int]$s.fps)
}
Start-Process $Exe "--tray"; $s = Wait-Link; App "--close-settings"; Start-Sleep 7
Set-Theme "scene=11","color2=#FF0000"; $u = Usage "duz renk"; Check "duran sahne islemci harcamaz" ($u[1] -lt 1.0 -and $u[2] -le 2) "%$($u[1])"
Set-Theme "scene=2"; $u = Usage "kutup isigi 30fps"; Check "canli sahne bellek < 25 MB" ($u[0] -lt 25) "$($u[0])"; Check "kare hizi" ($u[2] -ge 25) "$($u[2])"
Set-Theme "scene=6"; $u = Usage "ates 30fps"
Set-Theme "scene=30"; $u = Usage "ses cubuklari" 5; Write-Host "ses aygiti: $((Status).audio)"
Set-Theme "scene=99","fit=2","file=$PWD\ci\test.mp4"; $u = Usage "video" 5
Set-Theme "scene=99","file=$PWD\ci\test.gif"; $u = Usage "gif" 5
# Tam ekran ve maximize
Set-Theme "scene=11","color2=#FF0000","on_maximized=2"
$f = New-Object Windows.Forms.Form; $f.FormBorderStyle = 'Sizable'; $f.BackColor = 'White'; $f.WindowState = 'Maximized'; $f.Show(); $f.Activate()
1..15 | % { [Windows.Forms.Application]::DoEvents(); Start-Sleep -m 150 }; Check "maximize iken gizle" ((Status).bars -eq "0"); Shot-Full "10-max"
$f.WindowState = 'Minimized'; 1..12 | % { [Windows.Forms.Application]::DoEvents(); Start-Sleep -m 150 }; Check "maximize bitince geri gelir" ((Status).bars -eq "1")
$f.FormBorderStyle = 'None'; $f.WindowState = 'Maximized'; $f.TopMost = $true; $f.Activate(); [W]::SetForegroundWindow($f.Handle) | Out-Null
1..15 | % { [Windows.Forms.Application]::DoEvents(); Start-Sleep -m 150 }; $c = Avg 0.06 0.14; Shot-Full "11-tamekran"; Check "tam ekranda sahne yok" (!(Near $c $red 60) -and (Status).bars -eq "0") "$c"
$f.Close(); 1..12 | % { [Windows.Forms.Application]::DoEvents(); Start-Sleep -m 150 }; $c = Avg 0.06 0.14; Check "tam ekran bitince geri gelir" (Near $c $red) "$c"
# Fare isigi
Set-Theme "scene=11","color2=#000000","mouse_glow=100","mouse_color=#00FF00"; $r = Get-Rect (Get-Tray); [T]::SetCursorPos(100, $r.T + 24) | Out-Null; Start-Sleep 1; Shot-Bar "20-fare"; $c = Avg 0.06 0.14
Check "fare isigi" ($c[1] -gt 60) "$c"; [T]::SetCursorPos(500, 200) | Out-Null
# Kapali anahtar
Set-Theme "scene=11","color2=#FF0000","enabled=0" 1500; $c = Avg 0.06 0.14; Check "kapatinca Windows gorunumu" (Near $c $base 8) "$c / $base"
# Coken uygulama: gorev cubugu kendiliginden duzelir
Set-Theme "scene=11","color2=#FF0000" 1500; $c = Avg 0.06 0.14; Check "yeniden acinca sahne" (Near $c $red) "$c"
Stop-Process -Name RustTB -Force; Start-Sleep 5; $c = Avg 0.06 0.14; Shot-Bar "30-cokme"; Check "cokunce gorev cubugu duzeldi" (Near $c $base 8) "$c / $base"
Start-Process $Exe "--tray"; $s = Wait-Link; Start-Sleep 2; $c = Avg 0.06 0.14; Check "yeniden baslayinca ayar korunmus" (Near $c $red) "$c"
# Explorer yeniden baslar
$old = Get-Tray; Get-Process explorer | Stop-Process -Force; Start-Sleep 4; if ((Get-Tray) -eq 0) { Start-Process explorer }
$t = Get-Date; do { Start-Sleep 1; Kill-Oobe; $c = Avg 0.06 0.14; $s = Status } while (!((Near $c $red) -and $s.link -eq "ok") -and ((Get-Date) - $t).TotalSeconds -lt 50)
Shot-Full "40-explorer"; $s = Status; Check "explorer yeniden baslayinca geri gelir" ((Near $c $red) -and $s.link -eq 'ok') "$c $($s.link) $($s.hr) $([int]((Get-Date)-$t).TotalSeconds) sn"
Check "explorer ayakta" (@(Get-Process explorer -ea 0).Count -ge 1)
# Cokme kaydi
$ev = Get-WinEvent -FilterHashtable @{LogName='Application'; Id=1000; StartTime=(Get-Date).AddMinutes(-10)} -ea 0 | ? Message -match 'explorer|RustTB'
Check "cokme kaydi yok" (!$ev) "$(($ev | select -First 2 | % { $_.Message.Substring(0, [Math]::Min(200, $_.Message.Length)) }) -join ' | ')"
App "--exit"; Start-Sleep 2; Check "surec kapandi" (!(Get-Process RustTB -ea 0))
Finish
