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
