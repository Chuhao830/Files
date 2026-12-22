# Probe the real Explorer system files for plaintext layout style definitions.
# Loads explorer.exe / ExplorerFrame.dll / shell32.dll / aero.msstyles as data files, enumerates
# their resource types and names, decodes text-ish resources, and scans for layout keywords
# (padding, itemspacing, height, UICollection, UIItem, rect(...)). Hits are dumped to resdump\.
# Goal: determine whether Win10/11 keeps list/item metrics in plaintext, or only in UIA-measured rects.

Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class ResEnum {
  public delegate bool EnumResTypeProc(IntPtr h, IntPtr lpszType, IntPtr lParam);
  public delegate bool EnumResNameProc(IntPtr h, IntPtr lpszType, IntPtr lpszName, IntPtr lParam);
  [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)]
  public static extern IntPtr LoadLibraryEx(string lp, IntPtr f, uint flags);
  [DllImport("kernel32.dll")] public static extern bool FreeLibrary(IntPtr h);
  [DllImport("kernel32.dll")] public static extern bool EnumResourceTypes(IntPtr h, EnumResTypeProc cb, IntPtr l);
  [DllImport("kernel32.dll")] public static extern bool EnumResourceNames(IntPtr h, IntPtr t, EnumResNameProc cb, IntPtr l);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindResource(IntPtr h, IntPtr n, IntPtr t);
  [DllImport("kernel32.dll")] public static extern IntPtr LoadResource(IntPtr h, IntPtr r);
  [DllImport("kernel32.dll")] public static extern IntPtr LockResource(IntPtr r);
  [DllImport("kernel32.dll")] public static extern uint SizeofResource(IntPtr h, IntPtr r);
}
"@

$RT = @{1="RT_CURSOR";2="RT_BITMAP";3="RT_ICON";4="RT_MENU";5="RT_DIALOG";6="RT_STRING";7="RT_FONT";8="RT_FONTDIR";9="RT_ACCELERATOR";10="RT_RCDATA";11="RT_MESSAGETABLE";12="RT_GROUP_CURSOR";14="RT_GROUP_ICON";16="RT_VERSION";17="RT_DLGINCLUDE";19="RT_PLUGPLAY";22="RT_ANIICON";23="RT_HTML";24="RT_MANIFEST"}

function ResId($p) {
    $lo = [int64]$p -band 0xFFFF
    $hi = ([int64]$p -shr 16) -band 0xFFFF
    if ($hi -eq 0) { return "#$lo" }
    return [Runtime.InteropServices.Marshal]::PtrToStringUni($p)
}

$keywords = @("padding", "itemspacing", "ucollection", "uiitem", "uifile", "rect(", "collection.list", "collection.details", "height=", "linegap", "contentmargin", "msstyle")

$targets = @(
    "C:\Windows\explorer.exe",
    "C:\Windows\ExplorerFrame.dll",
    "C:\Windows\System32\shell32.dll",
    "C:\Windows\System32\aero.msstyles",
    "C:\Windows\Resources\Themes\Aero\aero.msstyles"
)

$dumpRoot = Join-Path $env:GITHUB_WORKSPACE "resdump"
New-Item -ItemType Directory $dumpRoot -Force | Out-Null

foreach ($file in $targets) {
    Write-Output "=== $file ==="
    if (-not (Test-Path $file)) { Write-Output "  <not found>"; continue }
    $fi = Get-Item $file
    Write-Output ("  size={0} KB" -f [math]::Round($fi.Length/1KB,1))

    $mod = [ResEnum]::LoadLibraryEx($file, [IntPtr]::Zero, 0x2)  # LOAD_LIBRARY_AS_DATAFILE
    if ($mod -eq [IntPtr]::Zero) { Write-Output "  <LoadLibraryEx failed>"; continue }

    $script:resTypes = @{}
    $script:hits = New-Object System.Collections.ArrayList
    $script:modHandle = $mod

    $nameProc = [ResEnum+EnumResNameProc]{
        param($hMod, $t, $n, $lp)
        $tn = ResId $t
        $nn = ResId $n
        $res = [ResEnum]::FindResource($hMod, $n, $t)
        if ($res -eq [IntPtr]::Zero) { return $true }
        $size = [ResEnum]::SizeofResource($hMod, $res)
        if ($size -gt 2MB) { return $true }
        $r = [ResEnum]::LoadResource($hMod, $res)
        $lpRes = [ResEnum]::LockResource($r)
        if ($lpRes -eq [IntPtr]::Zero) { return $true }
        $buf = New-Object byte[] $size
        [Runtime.InteropServices.Marshal]::Copy($lpRes, $buf, 0, $size)

        # Decode: try UTF8 then Unicode, keep the readable one.
        $text = $null
        try { $u = [System.Text.Encoding]::Unicode.GetString($buf); if ($u -match "[^\x00-\x1F]{4,}") { $text = $u } } catch {}
        if (-not $text) { try { $text = [System.Text.Encoding]::UTF8.GetString($buf) } catch {} }

        if ($text) {
            $lower = $text.ToLower()
            $hitKw = $keywords | Where-Object { $lower.Contains($_) }
            if ($hitKw) {
                $base = [IO.Path]::GetFileName($file)
                $safe = ($nn -replace '[^\w]', '_')
                $out = Join-Path $dumpRoot ("{0}__{1}__{2}.txt" -f $base, $tn, $safe)
                [IO.File]::WriteAllText($out, $text)
                [void]$script:hits.Add("  HIT [$tn/$nn] size=$size kw=[$($hitKw -join ',')] -> $(Split-Path $out -Leaf)")
            }
        }
        return $true
    }

    $typeProc = [ResEnum+EnumResTypeProc]{
        param($hMod, $t, $lp)
        $tn = ResId $t
        if (-not $script:resTypes.ContainsKey($tn)) { $script:resTypes[$tn] = 0 }
        [ResEnum]::EnumResourceNames($hMod, $t, $nameProc, [IntPtr]::Zero) | Out-Null
        return $true
    }

    [ResEnum]::EnumResourceTypes($mod, $typeProc, [IntPtr]::Zero) | Out-Null

    foreach ($k in $script:resTypes.Keys) { Write-Output "  resource type: $k" }
    foreach ($line in $script:hits) { Write-Output $line }
    [ResEnum]::FreeLibrary($mod) | Out-Null
}
Write-Output "resdump done"
