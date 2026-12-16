using System;
using System.Runtime.InteropServices;
using System.Drawing;

// Asks the shell for the drawing it keeps for a file at a given pixel size — the same call Explorer answers from.
public static class IconProbe {
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
  static extern int SHCreateItemFromParsingName(string path, IntPtr pbc, ref Guid riid, out IShellItemImageFactory ppv);
  [StructLayout(LayoutKind.Sequential)] struct SIZE { public int cx, cy; }
  [ComImport, Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  interface IShellItemImageFactory { [PreserveSig] int GetImage(SIZE size, int flags, out IntPtr phbm); }
  [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr h);
  public static void Save(string path, int px, string outPng) {
    Guid g = new Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b");
    IShellItemImageFactory f;
    int hr = SHCreateItemFromParsingName(path, IntPtr.Zero, ref g, out f);
    if (hr != 0) throw new Exception("create " + hr);
    IntPtr h;
    hr = f.GetImage(new SIZE { cx = px, cy = px }, 1, out h);
    if (hr != 0) throw new Exception("get " + hr);
    using (var bmp = Image.FromHbitmap(h)) { bmp.Save(outPng, System.Drawing.Imaging.ImageFormat.Png); }
    DeleteObject(h);
  }
}
