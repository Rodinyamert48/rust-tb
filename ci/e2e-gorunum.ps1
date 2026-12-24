. "$PSScriptRoot/lib.ps1"; Prep
$base = Avg 0.06 0.14; Shot-Bar "00-once"
Start-Process $Exe "--tray"; $s = Wait-Link
Check "explorer baglantisi" ($s.link -eq 'ok' -and $s.matched -eq $s.applied) "$($s.applied)/$($s.matched)"
Start-Sleep 1; Shot-Bar "01-varsayilan"
Set-Theme "scene=11", "color2=#FF0000"; $c = Avg 0.06 0.14; Shot-Bar "02-duz"; Check "duz renk cubukta gorunuyor" (Near $c (255,0,0)) "$c"
Set-Theme "scene=11", "color2=#FF0000", "opacity=0"; $c = Avg 0.06 0.14; Shot-Bar "03-saydam"; Check "saydamken zemin degisti" (!(Near $c $base 6)) "$c / $base"
foreach ($n in 1,2,3,4,5,6,7,8,9,10,20,21,22,23,24,25,26,27,30) {
  Set-Theme "scene=$n" 500; $a = Bar-Hash; Start-Sleep -m 350; $b = Bar-Hash
  if ($n -in 2,3,5,6,7,20,22,25,30) { Shot-Bar "10-sahne$n" }
  if ($n -lt 30 -and $n -ne 24 -and $n -ne 26 -and $n -ne 27) { Check "sahne $n hareketli" ($a -ne $b) }
}
$i = New-Object Drawing.Bitmap 1600, 400; $g = [Drawing.Graphics]::FromImage($i); $g.Clear('Blue'); $g.FillRectangle([Drawing.Brushes]::Lime, 0, 0, 800, 400); $i.Save("$PWD\r.png")
Set-Theme "scene=99", "file=$PWD\r.png"; $c = Avg 0.06 0.14; Shot-Bar "20-resim"; Check "resim" (Near $c (0,255,0)) "$c $((Status).error)"
Set-Theme "scene=99", "file=$PWD\ci\test.gif"; $g = 1..8 | % { Bar-Hash; Start-Sleep -m 130 }; Shot-Bar "21-gif"; Check "gif oynuyor" (@($g | select -Unique).Count -ge 3) "$(@($g | select -Unique).Count) farkli kare"
Set-Theme "scene=99", "fit=2", "file=$PWD\ci\test.mp4" 1200
$t = Get-Date; do { Start-Sleep -m 300; $q = Avg 0.06 0.14 0 0.12 } while ($q[2] -lt 170 -and !(Status).error -and ((Get-Date) - $t).TotalSeconds -lt 40)
$e = (Status).error; Write-Host "video acilisi $([int]((Get-Date) - $t).TotalSeconds) sn"; Shot-Bar "22-video"
if ($e -match "Media Foundation yok") { Write-Host "@@T ATLANDI video ($e)" } else {
  $seen = @(); 1..14 | % { $q = Avg 0.06 0.14 0.4 0.9; $seen += $(if ($q[1] -gt 150) { 'Y' } elseif ($q[0] -gt 150) { 'K' } else { '?' }); Start-Sleep -m 250 }
  $top = Avg 0.06 0.14 0 0.12
  Check "video oynuyor ve basa sariyor" ($seen -contains 'Y' -and $seen -contains 'K' -and !$e) "$($seen -join '') $e"
  Check "video ters degil" ($top[2] -gt 170) "$top"
}
Set-Theme "scene=99", "file=C:\yok.png"; $e = Wait-Error; Check "eksik dosya hatasi" ($e -match "Resim") "$e"
foreach ($m in 1,2,3,4) { Set-Theme "scene=9", "glass=$m", "glass_color=#0000FF", "glass_alpha=40" 1300; $s = Status; Shot-Bar "30-cam$m"; if ($m -eq 3) { Dump-Log "akrilik" }; Check "cam $m" ($s.matched -eq $s.applied) "$($s.applied)/$($s.matched)" }
$c = Avg 0.06 0.14; Check "opak cam rengi" (Near $c (0,0,255)) "$c"
Set-Theme "scene=11","color2=#101020","icon_size=32","icon_gap=10","button_radius=14","button_fill=1","button_color=#00FF00","button_alpha=30","indicator=1","indicator_color=#FF0000","indicator_width=20","indicator_height=5","search_clear=1" 1500
$s = Status; Shot-Bar "40-simgeler"; Check "simge ayarlari" ($s.matched -eq $s.applied) "$($s.applied)/$($s.matched)"
Set-Theme "scene=11","color2=#101020","text=1","text_color=#FFFF00","clock_size=18","clock_font=2","clock_bold=1","hide_date=1" 1500
$s = Status; Shot-Bar "41-saat"; Check "saat ayarlari" ($s.matched -eq $s.applied) "$($s.applied)/$($s.matched)"
function Yesil { $r = Get-Rect (Get-Tray); $b = Get-Shot $r.L $r.T ($r.R - $r.L) 48; $n = 0; for ($x = 0; $x -lt $b.Width; $x += 1) { for ($y = 14; $y -lt 34; $y++) { $p = $b.GetPixel($x, $y); if ($p.G -gt 170 -and $p.R -lt 90 -and $p.B -lt 110) { $n++ } } }; $b.Dispose(); $n }
# Windows kutuyu daraltip acinca yaziyi yeniden boyar; gecis birkac kez denenir.
$h = "scene=11","color2=#101020","hide_quick=1","hide_clock=1","hide_tray=1","hide_chevron=1"
$ns = 1..5 | % { Set-Theme "scene=11","color2=#101020","icon_size=32","icon_gap=10","text=1" 1300; Set-Theme ($h + "search_clear=1","text=1","text_color=#00FF00") 3500; Yesil; if ($_ -eq 1) { Shot-Bar "43-arama" | Out-Null } }
Shot-Bar "44-arama"; Check "arama yazisi rengi (5 gecis)" (!($ns | ? { $_ -le 60 })) "$ns piksel"
Set-Theme "scene=11","color2=#101020","hide_chevron=1","hide_tray=1","hide_quick=1","hide_clock=1" 1500
$s = Status; Shot-Bar "42-gizle"; Check "gizleme" ($s.matched -eq $s.applied) "$($s.applied)/$($s.matched)"
0..11 | % { App "--preset", "$_"; Start-Sleep -m 1100; Shot-Bar ("50-tema{0:d2}" -f $_) }
Set-Theme "scene=11","color2=#FF00FF","margin_x=120","radius=20","margin_top=3","margin_bottom=3" 1200; Shot-Bar "60-dok"
$o = Avg 0.02 0.08; $c = Avg 0.30 0.42 0.07 0.13; Check "yuzen dok kenari bos, ici dolu" (!(Near $o (255,0,255) 60) -and (Near $c (255,0,255))) "$o / $c"
App "--exit"; Start-Sleep 3; $c = Avg 0.06 0.14; Shot-Bar "99-sonra"; Check "cikista eski haline dondu" (Near $c $base 8) "$c / $base"
Check "surec kapandi" (!(Get-Process RustTB -ea 0))
Finish
