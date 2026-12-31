# Shared helpers for the FIFTH Explorer measurement round (final 7 gaps).
# Dot-source AFTER explorer-probe-common.ps1 / explorer-probe-common4.ps1.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\explorer-probe-common4.ps1"

if (-not ('FP5.Native' -as [type])) {
  Add-Type -Namespace FP5 -Name Native -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
[StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct LOGFONTW {
  public int lfHeight, lfWidth, lfEscapement, lfOrientation, lfWeight;
  public byte lfItalic, lfUnderline, lfStrikeOut, lfCharSet, lfOutPrecision, lfClipPrecision, lfQuality, lfPitchAndFamily;
  [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string lfFaceName;
}
[StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct ICONMETRICSW {
  public uint cbSize; public int iHorzSpacing, iVertSpacing, iTitleWrap; public LOGFONTW lfFont;
}
[StructLayout(LayoutKind.Sequential)] public struct HIGHCONTRASTW {
  public uint cbSize, dwFlags; public IntPtr lpszDefaultScheme;
}
public delegate bool EnumProc(IntPtr h, IntPtr l);
[DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc p, IntPtr l);
[DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr h, EnumProc p, IntPtr l);
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
[DllImport("user32.dll")] public static extern IntPtr GetDC(IntPtr h);
[DllImport("user32.dll")] public static extern int ReleaseDC(IntPtr h, IntPtr dc);
[DllImport("gdi32.dll")] public static extern int GetDeviceCaps(IntPtr hdc, int index);
[DllImport("user32.dll", EntryPoint="SystemParametersInfoW", CharSet=CharSet.Unicode, SetLastError=true)]
public static extern bool SPI_Logfont(uint a, uint b, ref LOGFONTW c, uint d);
[DllImport("user32.dll", EntryPoint="SystemParametersInfoW", CharSet=CharSet.Unicode, SetLastError=true)]
public static extern bool SPI_IconMetrics(uint a, uint b, ref ICONMETRICSW c, uint d);
[DllImport("user32.dll", EntryPoint="SystemParametersInfoW", CharSet=CharSet.Unicode, SetLastError=true)]
public static extern bool SPI_HighContrast(uint a, uint b, ref HIGHCONTRASTW c, uint d);
[DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
public static extern IntPtr SendMessageTimeout(IntPtr h, uint msg, UIntPtr wp, string lp, uint flags, uint timeout, out UIntPtr res);
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr wp, IntPtr lp);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);

public static string WinLine(IntPtr h) {
  System.Text.StringBuilder c = new System.Text.StringBuilder(256), t = new System.Text.StringBuilder(512);
  GetClassName(h, c, 256); GetWindowText(h, t, 512);
  RECT r; GetWindowRect(h, out r); uint pid; GetWindowThreadProcessId(h, out pid);
  return h.ToInt64() + "|" + c.ToString() + "|" + t.ToString() + "|" + r.Left + "," + r.Top + "," + (r.Right - r.Left) + "," + (r.Bottom - r.Top) + "|" + IsWindowVisible(h) + "|" + pid;
}
public static string[] TopWindows() {
  var list = new System.Collections.Generic.List<string>();
  EnumWindows((h, l) => { list.Add(WinLine(h)); return true; }, IntPtr.Zero);
  return list.ToArray();
}
public static string[] ChildWindows(long hwnd) {
  var list = new System.Collections.Generic.List<string>();
  EnumChildWindows(new IntPtr(hwnd), (h, l) => { list.Add(WinLine(h)); return true; }, IntPtr.Zero);
  return list.ToArray();
}
public static string GetIconFont() {
  LOGFONTW f = new LOGFONTW();
  SPI_Logfont(0x001F, (uint)System.Runtime.InteropServices.Marshal.SizeOf(typeof(LOGFONTW)), ref f, 0);
  return f.lfHeight + "|" + f.lfWidth + "|" + f.lfWeight + "|" + f.lfCharSet + "|" + f.lfFaceName;
}
public static bool SetIconFont(int height) {
  LOGFONTW f = new LOGFONTW();
  uint sz = (uint)System.Runtime.InteropServices.Marshal.SizeOf(typeof(LOGFONTW));
  SPI_Logfont(0x001F, sz, ref f, 0);
  f.lfHeight = height;
  return SPI_Logfont(0x0020, sz, ref f, 3);
}
public static string GetIconMetrics() {
  ICONMETRICSW m = new ICONMETRICSW(); m.cbSize = (uint)System.Runtime.InteropServices.Marshal.SizeOf(typeof(ICONMETRICSW));
  SPI_IconMetrics(0x002D, m.cbSize, ref m, 0);
  return m.cbSize + "|" + m.iHorzSpacing + "|" + m.iVertSpacing + "|" + m.iTitleWrap + "|" + m.lfFont.lfHeight + "|" + m.lfFont.lfWeight + "|" + m.lfFont.lfFaceName;
}
public static string SetIconMetrics(int horz, int vert, int wrap, int height) {
  ICONMETRICSW m = new ICONMETRICSW(); m.cbSize = (uint)System.Runtime.InteropServices.Marshal.SizeOf(typeof(ICONMETRICSW));
  SPI_IconMetrics(0x002D, m.cbSize, ref m, 0);
  string before = m.iHorzSpacing + "|" + m.iVertSpacing + "|" + m.iTitleWrap + "|" + m.lfFont.lfHeight;
  if (horz > 0) m.iHorzSpacing = horz;
  if (vert > 0) m.iVertSpacing = vert;
  if (wrap >= 0) m.iTitleWrap = wrap;
  if (height != 0) m.lfFont.lfHeight = height;
  bool ok = SPI_IconMetrics(0x002E, m.cbSize, ref m, 3);
  return ok + "|" + before + "|" + GetIconMetrics();
}
public static string GetHighContrast() {
  HIGHCONTRASTW h = new HIGHCONTRASTW(); h.cbSize = (uint)System.Runtime.InteropServices.Marshal.SizeOf(typeof(HIGHCONTRASTW));
  SPI_HighContrast(0x0042, h.cbSize, ref h, 0);
  string scheme = "";
  if (h.lpszDefaultScheme != IntPtr.Zero) { try { scheme = System.Runtime.InteropServices.Marshal.PtrToStringUni(h.lpszDefaultScheme); } catch { scheme = "?"; } }
  return h.dwFlags + "|" + scheme;
}
public static string SetHighContrast(bool on) {
  HIGHCONTRASTW h = new HIGHCONTRASTW(); h.cbSize = (uint)System.Runtime.InteropServices.Marshal.SizeOf(typeof(HIGHCONTRASTW));
  SPI_HighContrast(0x0042, h.cbSize, ref h, 0);
  string before = "" + h.dwFlags;
  h.dwFlags = on ? 1u : 0u;
  h.lpszDefaultScheme = IntPtr.Zero;
  bool ok = SPI_HighContrast(0x0043, h.cbSize, ref h, 3);
  return ok + "|" + before + "|" + GetHighContrast();
}
public static int[] DpiCaps() {
  IntPtr dc = GetDC(IntPtr.Zero);
  try { return new int[] { GetDeviceCaps(dc, 88), GetDeviceCaps(dc, 90), GetDeviceCaps(dc, 10), GetDeviceCaps(dc, 11) }; }
  finally { ReleaseDC(IntPtr.Zero, dc); }
}
public static bool Broadcast(string topic) { UIntPtr r; return SendMessageTimeout(new IntPtr(0xffff), 0x001A, UIntPtr.Zero, topic, 2, 1000, out r) != IntPtr.Zero; }
'@
}

# ---------------------------------------------------------------- window enumeration
function Get-TopWindows5 {
  $out = @()
  foreach ($line in [FP5.Native]::TopWindows()) {
    $p = $line.Split('|')
    $xy = $p[3].Split(',')
    $out += [ordered]@{ hwnd = [long]$p[0]; cls = $p[1]; title = $p[2]; x = [int]$xy[0]; y = [int]$xy[1]; w = [int]$xy[2]; h = [int]$xy[3]; visible = ($p[4] -eq 'True'); pid = [int]$p[5] }
  }
  return $out
}
function Get-ChildWindows5([long]$hwnd) {
  $out = @()
  foreach ($line in [FP5.Native]::ChildWindows($hwnd)) {
    $p = $line.Split('|'); $xy = $p[3].Split(',')
    $out += [ordered]@{ hwnd = [long]$p[0]; cls = $p[1]; title = $p[2]; x = [int]$xy[0]; y = [int]$xy[1]; w = [int]$xy[2]; h = [int]$xy[3]; visible = ($p[4] -eq 'True') }
  }
  return $out
}
function Get-PopupWindows5 {
  # windows that are typical XAML / tooltip / menu popups, or top-level windows born near the cursor
  $all = @(Get-TopWindows5)
  return @($all | Where-Object { $_.visible -and ($_.cls -match '#32768|tooltips_class32|CoreWindow|Xaml|Popup|Menu|Tooltip|#32770') })
}

# ---------------------------------------------------------------- Raw UIA view
function Get-RawTree5($el, [int]$maxDepth = 10, [int]$maxNodes = 800) {
  $walker = [System.Windows.Automation.TreeWalker]::RawViewWalker
  $out = New-Object System.Collections.ArrayList
  $stack = New-Object System.Collections.Stack
  $stack.Push(@($el, 0))
  while ($stack.Count -gt 0 -and $out.Count -lt $maxNodes) {
    $pair = $stack.Pop(); $node = $pair[0]; $depth = [int]$pair[1]
    try { $c = $node.Current; $r = $c.BoundingRectangle } catch { continue }
    [void]$out.Add([ordered]@{
      depth = $depth; type = $c.ControlType.ProgrammaticName; name = $c.Name; aid = $c.AutomationId; cls = $c.ClassName
      x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height; offscreen = [bool]$c.IsOffscreen
    })
    if ($depth -lt $maxDepth) {
      try {
        $kids = New-Object System.Collections.ArrayList
        $child = $walker.GetFirstChild($node)
        while ($null -ne $child -and $kids.Count -lt 150) { [void]$kids.Add($child); $child = $walker.GetNextSibling($child) }
        for ($k = $kids.Count - 1; $k -ge 0; $k--) { $stack.Push(@($kids[$k], ($depth + 1))) }
      } catch {}
    }
  }
  return $out.ToArray()
}
function Find-All5($el, [int]$maxNodes = 1200) {
  $out = @()
  try {
    $all = $el.FindAll($TS::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    $n = [math]::Min($all.Count, $maxNodes)
    for ($i = 0; $i -lt $n; $i++) {
      try {
        $c = $all.Item($i).Current; $r = $c.BoundingRectangle
        if ($r.Width -le 0 -or $r.Height -le 0) { continue }
        $out += [ordered]@{ type = $c.ControlType.ProgrammaticName; name = $c.Name; aid = $c.AutomationId; cls = $c.ClassName; x = R2 $r.X; y = R2 $r.Y; w = R2 $r.Width; h = R2 $r.Height; offscreen = [bool]$c.IsOffscreen }
      } catch {}
    }
  } catch {}
  return $out
}
function Snap-Popups5([string]$dir, [string]$tag, [bool]$fullTree = $true) {
  $wins = @(Get-PopupWindows5)
  $trees = @()
  foreach ($p in $wins) {
    if ($p.w -le 0 -or $p.h -le 0) { continue }
    try {
      $el = $AE::FromHandle([IntPtr]$p.hwnd)
      $trees += [ordered]@{ hwnd = $p.hwnd; cls = $p.cls; rect = [ordered]@{ x = $p.x; y = $p.y; w = $p.w; h = $p.h }; nodes = @(Get-RawTree5 $el 8 400) }
    } catch {}
  }
  $desc = @()
  if ($fullTree) { $desc = @(Find-All5 $AE::RootElement 1400) }
  Save-Json ([ordered]@{ tag = $tag; windows = $wins; popup_trees = $trees; desktop_descendants = $desc }) (Join-Path $dir ($tag + '.json'))
  Shot4 $dir $tag
  return $wins
}
function Snap-WindowTree5($w, [string]$dir, [string]$tag, [int]$maxNodes = 1100) {
  $root = Get-Root4 $w
  $raw = @(Get-RawTree5 $root 10 $maxNodes)
  $desc = @(Find-All5 $root $maxNodes)
  Save-Json ([ordered]@{ tag = $tag; raw_nodes = $raw; descendants = $desc }) (Join-Path $dir ($tag + '.json'))
  Shot4 $dir $tag
  return $raw
}

# ---------------------------------------------------------------- pixels
function Crop5([string]$src, [string]$dst, [int]$x, [int]$y, [int]$w, [int]$h) {
  try {
    $im = [System.Drawing.Image]::FromFile($src)
    try {
      $bmp = New-Object System.Drawing.Bitmap $w, $h
      $g = [System.Drawing.Graphics]::FromImage($bmp)
      try { $g.DrawImage($im, (New-Object System.Drawing.Rectangle(0, 0, $w, $h)), (New-Object System.Drawing.Rectangle($x, $y, $w, $h)), [System.Drawing.GraphicsUnit]::Pixel) } finally { $g.Dispose() }
      $bmp.Save($dst, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
    } finally { $im.Dispose() }
  } catch { Log ("ERR crop :: " + $_.Exception.Message) }
}
function Diff5([string]$aPath, [string]$bPath, [int]$x0 = 0, [int]$y0 = 0, [int]$x1 = 1024, [int]$y1 = 768) {
  $res = [ordered]@{ bbox = $null; new_colors = @(); changed = 0 }
  try {
    $a = New-Object System.Drawing.Bitmap $aPath
    $b = New-Object System.Drawing.Bitmap $bPath
    $minx = 100000; $miny = 100000; $maxx = -1; $maxy = -1; $n = 0
    $cnt = New-Object 'System.Collections.Generic.Dictionary[string,int]'
    for ($y = $y0; $y -lt $y1; $y++) {
      for ($x = $x0; $x -lt $x1; $x++) {
        $pa = $a.GetPixel($x, $y); $pb = $b.GetPixel($x, $y)
        if ($pa.R -ne $pb.R -or $pa.G -ne $pb.G -or $pa.B -ne $pb.B) {
          $n++
          if ($x -lt $minx) { $minx = $x }; if ($x -gt $maxx) { $maxx = $x }
          if ($y -lt $miny) { $miny = $y }; if ($y -gt $maxy) { $maxy = $y }
          $key = "$($pb.R),$($pb.G),$($pb.B)"
          if ($cnt.ContainsKey($key)) { $cnt[$key] = $cnt[$key] + 1 } else { $cnt[$key] = 1 }
        }
      }
    }
    $a.Dispose(); $b.Dispose()
    $res.changed = $n
    if ($maxx -ge 0) { $res.bbox = [ordered]@{ x = $minx; y = $miny; w = ($maxx - $minx + 1); h = ($maxy - $miny + 1) } }
    $res.new_colors = @($cnt.GetEnumerator() | Sort-Object -Property Value -Descending | Select-Object -First 10 | ForEach-Object { [ordered]@{ color = $_.Key; count = $_.Value } })
  } catch { Log ("ERR diff :: " + $_.Exception.Message) }
  return $res
}
function Top-Colors5([string]$path, [int]$x, [int]$y, [int]$w, [int]$h, [int]$top = 8) {
  $cnt = New-Object 'System.Collections.Generic.Dictionary[string,int]'
  $bmp = New-Object System.Drawing.Bitmap $path
  for ($yy = $y; $yy -lt ($y + $h); $yy++) {
    for ($xx = $x; $xx -lt ($x + $w); $xx++) {
      $p = $bmp.GetPixel($xx, $yy); $key = "$($p.R),$($p.G),$($p.B)"
      if ($cnt.ContainsKey($key)) { $cnt[$key] = $cnt[$key] + 1 } else { $cnt[$key] = 1 }
    }
  }
  $bmp.Dispose()
  return @($cnt.GetEnumerator() | Sort-Object -Property Value -Descending | Select-Object -First $top | ForEach-Object { [ordered]@{ color = $_.Key; count = $_.Value } })
}

# ---------------------------------------------------------------- environment
function Get-Env5($w) {
  $o = [ordered]@{}
  try { $eh = [IntPtr]$w.HWND; $o.dpi_window = [FPU.Native]::GetDpiForWindow($eh) } catch { $o.dpi_window = 'ERR' }
  try { $o.dpi_caps = @([FP5.Native]::DpiCaps()) } catch { $o.dpi_caps = 'ERR' }
  try { $o.screen = [ordered]@{ w = [FPU.Native]::GetSystemMetrics(0); h = [FPU.Native]::GetSystemMetrics(1) } } catch { $o.screen = 'ERR' }
  try { $o.icon_font = [FP5.Native]::GetIconFont() } catch { $o.icon_font = 'ERR' }
  try { $o.icon_metrics = [FP5.Native]::GetIconMetrics() } catch { $o.icon_metrics = 'ERR' }
  try { $o.high_contrast = [FP5.Native]::GetHighContrast() } catch { $o.high_contrast = 'ERR' }
  try { $o.foreground = [long][FP5.Native]::GetForegroundWindow().ToInt64() } catch { $o.foreground = 'ERR' }
  return $o
}
function Close-OtherExplorers5([long]$keepHwnd) {
  $n = 0
  foreach ($p in @(Get-TopWindows5)) {
    if ($p.cls -ne 'CabinetWClass' -or $p.hwnd -eq $keepHwnd) { continue }
    try { [FP5.Native]::PostMessage([IntPtr]$p.hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; $n++ } catch {}
  }
  Start-Sleep -Milliseconds 400
  return $n
}
function Dismiss-Dialogs5NoClick {
  $n = 0
  foreach ($p in @(Get-TopWindows5)) {
    if ($p.cls -ne '#32770' -or -not $p.visible -or $p.w -le 0) { continue }
    try { [FP5.Native]::PostMessage([IntPtr]$p.hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; $n++ } catch {}
  }
  if ($n -gt 0) { Start-Sleep -Milliseconds 400 }
  return $n
}
function Raise5([long]$hwnd) {
  [FP5.Native]::ShowWindow([IntPtr]$hwnd, 9) | Out-Null
  [FPU.Native]::SetForegroundWindow([IntPtr]$hwnd) | Out-Null
  Start-Sleep -Milliseconds 350
}
function Broadcast5([string]$topic = 'ImmersiveColorSet') { return [FP5.Native]::Broadcast($topic) }

# ---------------------------------------------------------------- env phase helpers
# These rely on the caller script's $sample / $shots / $w (PowerShell dynamic scope).
function Reopen5([string]$tag) {
  Restart-Explorer
  $ww = Open-Explorer $sample $tag
  Size4 $ww 1024 740
  Focus-List $ww
  Switch-View $ww $script:Modes[5] | Out-Null
  return $ww
}
function Env-Record5([string]$tag) {
  $e = Get-Env5 $w
  $c = Top-Colors5 (Join-Path $shots ($tag + '.png')) 200 160 500 260 10
  $r = [ordered]@{ tag = $tag; env = $e; colors = $c }
  Save-Json $r (Join-Path $shots ($tag + '-env.json'))
  return $r
}
function Snap-EnvViews5([string]$prefix, [int[]]$idx = @(5, 4, 2, 7, 0)) {
  $out = @()
  foreach ($i in $idx) {
    $m = $script:Modes[$i]
    Switch-View $w $m | Out-Null
    $tag = $prefix + '-' + $m.Name
    $rec = Snap4 $w $shots $tag 0 $true
    $raw = @(Snap-WindowTree5 $w $shots ($tag + '-raw') 900)
    $texts = @($raw | Where-Object { $_.cls -match 'UIProperty|UISmartProperty|UILabel' -or $_.name -eq 'Name' })
    $it0 = if ($rec.items.Count -gt 0) { $rec.items[0] } else { $null }
    Save-Json ([ordered]@{
      tag = $tag; view_mode = $rec.view_mode; icon_size = $rec.icon_size
      items_view = $rec.parts.items_view
      item0 = if ($it0) { [ordered]@{ name = $it0.name; x = $it0.x; y = $it0.y; w = $it0.w; h = $it0.h } } else { $null }
      item_rects = @($rec.items | ForEach-Object { [ordered]@{ name = $_.name; x = $_.x; y = $_.y; w = $_.w; h = $_.h } })
      text_nodes = @($texts | Select-Object -First 40)
      header_columns = @($rec.parts.header.columns)
    }) (Join-Path $shots ($tag + '-summary.json'))
    $out += [ordered]@{ view = $m.Name; item0 = $it0; view_mode = $rec.view_mode; icon_size = $rec.icon_size }
    Log ("$prefix $($m.Name): " + $(if ($it0) { "$($it0.w)x$($it0.h) @($($it0.x),$($it0.y))" } else { 'no items' }))
  }
  Save-Json ([ordered]@{ tag = $prefix + '-views'; rows = $out }) (Join-Path $shots ($prefix + '-views.json'))
  return $out
}
function Init-EnvSample5([string]$sub) {
  $root = 'C:\probe\v5'
  Ensure-Dir $root
  $sh = Start-Round4 $root $sub
  $sm = Join-Path $root $sub
  Ensure-Dir $sm
  1..10 | ForEach-Object { New-File $sm ('T{0:d3}.xlsx' -f $_) (16 + $_ * 16) }
  New-File $sm 'Notes.txt' 64
  New-File $sm 'Long_File_Name_That_Wraps_In_Icon_Views_0123456789_ABCDEFGHIJ.xlsx' 2048
  Ensure-Dir (Join-Path $sm 'AlphaFolder')
  return @($sh, $sm)
}
