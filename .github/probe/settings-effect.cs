// Helpers for the settings-effect probe: place the Files window at a fixed rect and compare
// two captures pixel by pixel in managed code (a PowerShell loop over ~500k pixels for the
// whole settings matrix would be far too slow).
//
// Screenshots are taken by the PowerShell side with System.Drawing, and the raw 32bpp pixels
// are handed to DiffBytes. Add-Type's compiler on PowerShell 7 / .NET 8 does not reference
// System.Drawing.Common, so a C# file that names Bitmap fails with CS1069 even though the
// type is available to the script at run time.
using System;
using System.Runtime.InteropServices;

public static class ShotDiff
{
    [DllImport("user32.dll")]
    private static extern bool MoveWindow(IntPtr h, int x, int y, int w, int hgt, bool repaint);
    [DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(IntPtr h);

    public static void Place(IntPtr h)
    {
        MoveWindow(h, 0, 0, 1024, 752, true);
        SetForegroundWindow(h);
    }

    // Two 32bpp BGRA buffers with stride = width * 4. Returns "differentPixels,minX,minY,maxX,maxY".
    public static string DiffBytes(byte[] a, byte[] b, int width, int height)
    {
        if (a == null || b == null || a.Length != b.Length || a.Length != width * height * 4) return "-1,0,0,0,0";
        long n = 0;
        int minx = int.MaxValue, miny = int.MaxValue, maxx = -1, maxy = -1;
        for (int y = 0; y < height; y++)
        {
            int row = y * width * 4;
            for (int x = 0; x < width; x++)
            {
                int i = row + x * 4;
                if (a[i] != b[i] || a[i + 1] != b[i + 1] || a[i + 2] != b[i + 2])
                {
                    n++;
                    if (x < minx) minx = x;
                    if (x > maxx) maxx = x;
                    if (y < miny) miny = y;
                    if (y > maxy) maxy = y;
                }
            }
        }
        if (n == 0) return "0,0,0,0,0";
        return n + "," + minx + "," + miny + "," + maxx + "," + maxy;
    }
}
