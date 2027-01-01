// Helpers for the settings-effect probe: place the Files window at a fixed rect, capture the
// same screen region every run and compare two captures pixel by pixel in managed code (a
// PowerShell loop over ~500k pixels for 271 settings would be far too slow).
using System;
using System.Drawing;
using System.Drawing.Imaging;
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

    public static void Capture(string path, int x, int y, int w, int h)
    {
        using (var bmp = new Bitmap(w, h, PixelFormat.Format32bppArgb))
        using (var g = Graphics.FromImage(bmp))
        {
            g.CopyFromScreen(x, y, 0, 0, new Size(w, h), CopyPixelOperation.SourceCopy);
            bmp.Save(path, ImageFormat.Png);
        }
    }

    // "differentPixels,minX,minY,maxX,maxY" in the captured region's own coordinates.
    public static string Diff(string a, string b)
    {
        using (var A = new Bitmap(a))
        using (var B = new Bitmap(b))
        {
            if (A.Width != B.Width || A.Height != B.Height) return "-1,0,0,0,0";
            var r = new Rectangle(0, 0, A.Width, A.Height);
            var da = A.LockBits(r, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            var db = B.LockBits(r, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            var ba = new byte[da.Stride * da.Height];
            var bb = new byte[db.Stride * db.Height];
            Marshal.Copy(da.Scan0, ba, 0, ba.Length);
            Marshal.Copy(db.Scan0, bb, 0, bb.Length);
            int stride = da.Stride, width = A.Width, height = A.Height;
            A.UnlockBits(da);
            B.UnlockBits(db);
            long n = 0;
            int minx = int.MaxValue, miny = int.MaxValue, maxx = -1, maxy = -1;
            for (int y = 0; y < height; y++)
            {
                int row = y * stride;
                for (int x = 0; x < width; x++)
                {
                    int i = row + x * 4;
                    if (ba[i] != bb[i] || ba[i + 1] != bb[i + 1] || ba[i + 2] != bb[i + 2])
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
}
