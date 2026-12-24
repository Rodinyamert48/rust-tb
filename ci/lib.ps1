# Gercek Windows uzerinde test yardimcilari: ekran goruntusu + pencere bilgisi.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint c);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L,T,R,B; }
  public static string Cls(IntPtr h){ var s=new StringBuilder(256); GetClassNameW(h,s,256); return s.ToString(); }
}
"@
[W]::SetProcessDPIAware() | Out-Null

function Get-Tray { [W]::FindWindowW("Shell_TrayWnd", $null) }
function Get-Rect($h) { $r = New-Object W+RECT; [W]::GetWindowRect($h, [ref]$r) | Out-Null; $r }

function Get-Shot($x, $y, $w, $h) {
  $b = New-Object Drawing.Bitmap $w, $h
  $g = [Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen($x, $y, 0, 0, $b.Size); $g.Dispose(); $b
}
# Goruntuyu gunluge base64 olarak yazar (artefakt indirmeden incelenebilsin).
function Out-Shot($name, $bmp) {
  $ms = New-Object IO.MemoryStream
  $enc = [Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | ? MimeType -eq "image/jpeg"
  $p = New-Object Drawing.Imaging.EncoderParameters 1
  $p.Param[0] = New-Object Drawing.Imaging.EncoderParameter ([Drawing.Imaging.Encoder]::Quality), 80L
  $bmp.Save($ms, $enc, $p)
  $s = [Convert]::ToBase64String($ms.ToArray())
  Write-Host "@@IMG $name"
  for ($i = 0; $i -lt $s.Length; $i += 4000) { Write-Host ("@@D " + $s.Substring($i, [Math]::Min(4000, $s.Length - $i))) }
  Write-Host "@@END"
}
function Shot-Full($name) {
  $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $b = Get-Shot $s.X $s.Y $s.Width $s.Height; Out-Shot $name $b; $b.Dispose()
}
function Shot-Bar($name) {
  $r = Get-Rect (Get-Tray)
  $b = Get-Shot $r.L $r.T ($r.R - $r.L) ($r.B - $r.T); Out-Shot $name $b; $b.Dispose()
}

# --- Uctan uca test yardimcilari ---
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class T {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, IntPtr e);
}
"@
$script:Exe = "$PWD\RustTB.exe"; $script:Fail = 0
function Check($name, $ok, $info = "") {
  if (!$ok) { $script:Fail++ }
  Write-Host ("@@T {0} {1} {2}" -f $(if ($ok) { "GECTI" } else { "KALDI" }), $name, $info)
}
function App([string[]]$a) { Start-Process $Exe -ArgumentList $a -Wait }
function Status {
  Remove-Item st.txt -ea 0; App "--status", "st.txt"
  $h = @{}; Get-Content st.txt -ea 0 | % { $k, $v = $_ -split '=', 2; $h[$k] = $v }; $h
}
function Wait-Link($sec = 30) {
  $t = Get-Date
  while (((Get-Date) - $t).TotalSeconds -lt $sec) { $s = Status; if ($s.link -eq 'ok' -and [int]$s.applied -gt 0) { break }; Start-Sleep -m 500 }
  Write-Host ("baglanti: {0} {1}/{2} ({3:n1} sn)" -f $s.link, $s.applied, $s.matched, ((Get-Date) - $t).TotalSeconds); $s
}
function Set-Theme([string[]]$lines, $wait = 900) { Set-Content t.rusttb $lines -Encoding utf8; App "--load", "t.rusttb"; Start-Sleep -m $wait }
# Cubukta oransal bolgenin ortalama rengi
function Avg($x0, $x1, $y0 = 0.1, $y1 = 0.9) {
  $r = Get-Rect (Get-Tray); $w = $r.R - $r.L; $h = $r.B - $r.T
  $b = Get-Shot ([int]($r.L + $w * $x0)) ([int]($r.T + $h * $y0)) ([int]($w * ($x1 - $x0))) ([int]($h * ($y1 - $y0)))
  $s = 0, 0, 0; $n = 0
  for ($y = 0; $y -lt $b.Height; $y += 3) { for ($x = 0; $x -lt $b.Width; $x += 3) { $c = $b.GetPixel($x, $y); $s[0] += $c.R; $s[1] += $c.G; $s[2] += $c.B; $n++ } }
  $b.Dispose(); , @([int]($s[0] / $n), [int]($s[1] / $n), [int]($s[2] / $n))
}
function Near($a, $b, $tol = 14) { ([Math]::Abs($a[0] - $b[0]) -le $tol) -and ([Math]::Abs($a[1] - $b[1]) -le $tol) -and ([Math]::Abs($a[2] - $b[2]) -le $tol) }
function Bar-Hash { $r = Get-Rect (Get-Tray); $b = Get-Shot $r.L $r.T 200 ($r.B - $r.T); $ms = New-Object IO.MemoryStream; $b.Save($ms, [Drawing.Imaging.ImageFormat]::Bmp); $b.Dispose(); [BitConverter]::ToString([Security.Cryptography.MD5]::HashData($ms.ToArray())) }
function Prep {
  $v = Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion"; "OS: $($v.ProductName) $($v.CurrentBuildNumber).$($v.UBR)"
  Get-Process | ? Name -match 'WWAHost|OOBE|CloudExperience|WebExperience' | Stop-Process -Force -ea 0
  Get-Process WindowsTerminal, conhost -ea 0 | % { [W]::ShowWindow($_.MainWindowHandle, 6) } | Out-Null
  [T]::SetCursorPos(500, 200) | Out-Null; Start-Sleep 2
}
function Kill-Oobe { Get-Process | ? Name -match 'WWAHost|OOBE|CloudExperience|WebExperience' | Stop-Process -Force -ea 0 }
function Wait-Error($sec = 20) { $t = Get-Date; do { Start-Sleep -m 300; $e = (Status).error } while (!$e -and ((Get-Date) - $t).TotalSeconds -lt $sec); $e }
function Dump-Log($name) { App "--dump", "$name.txt"; Write-Host "@@LOG $name"; Get-Content "$name.txt" | Select-String "make |create |hr=[89a-f]" | select -Last 25 | % { Write-Host $_.Line } }
function Finish { Write-Host "@@SONUC basarisiz=$Fail"; if ($Fail) { exit 1 } }
