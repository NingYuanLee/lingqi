param([Parameter(Mandatory=$true)][string]$Program)
$ErrorActionPreference = 'Stop'
if (-not ('LingqiEmbeddedIconVerifier' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Runtime.InteropServices;
public static class LingqiEmbeddedIconVerifier {
 [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true)] static extern IntPtr LoadLibraryExW(string p,IntPtr f,uint flags);
 [DllImport("kernel32.dll")] static extern bool FreeLibrary(IntPtr h);
 [DllImport("kernel32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindResourceW(IntPtr h,IntPtr id,IntPtr type);
 [DllImport("kernel32.dll")] static extern uint SizeofResource(IntPtr h,IntPtr r);
 [DllImport("kernel32.dll")] static extern IntPtr LoadResource(IntPtr h,IntPtr r);
 [DllImport("kernel32.dll")] static extern IntPtr LockResource(IntPtr r);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr LoadImageW(IntPtr h,IntPtr id,uint type,int w,int height,uint flags);
 [DllImport("shell32.dll",CharSet=CharSet.Unicode)] static extern uint ExtractIconExW(string p,int index,[Out] IntPtr[] large,[Out] IntPtr[] small,uint count);
 [DllImport("user32.dll")] static extern bool DestroyIcon(IntPtr h);
 [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr h);
 [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr h);
 [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr h);
 [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr h,IntPtr o);
 [DllImport("gdi32.dll")] static extern IntPtr CreateDIBSection(IntPtr h,ref Header info,uint usage,out IntPtr bits,IntPtr section,uint offset);
 [DllImport("gdi32.dll")] static extern bool GdiFlush();
 [DllImport("user32.dll")] static extern bool DrawIconEx(IntPtr dc,int x,int y,IntPtr icon,int w,int h,uint step,IntPtr brush,uint flags);
 [StructLayout(LayoutKind.Sequential)] struct Header {
  public uint Size; public int Width,Height; public ushort Planes,Bits;
  public uint Compression,ImageSize;public int X,Y;public uint Used,Important;
 }
 static byte[] Resource(IntPtr m,int type,int id) {
  var r=FindResourceW(m,(IntPtr)id,(IntPtr)type);if(r==IntPtr.Zero)throw new Exception("Missing embedded icon resource.");
  var data=new byte[SizeofResource(m,r)];Marshal.Copy(LockResource(LoadResource(m,r)),data,0,data.Length);return data;
 }
 static byte[] Pixels(IntPtr icon) {
  IntPtr dc=CreateCompatibleDC(IntPtr.Zero),bits;
  var info=new Header{Size=40,Width=32,Height=-32,Planes=1,Bits=32};
  IntPtr bmp=CreateDIBSection(dc,ref info,0,out bits,IntPtr.Zero,0);
  if(bmp==IntPtr.Zero){DeleteDC(dc);throw new Exception("Icon render allocation failed.");}
  IntPtr old=SelectObject(dc,bmp);
  try {
   var pixels=new byte[32*32*4];Marshal.Copy(pixels,0,bits,pixels.Length);
   if(!DrawIconEx(dc,0,0,icon,32,32,0,IntPtr.Zero,3))throw new Exception("Native icon rendering failed.");
   GdiFlush();Marshal.Copy(bits,pixels,0,pixels.Length);return pixels;
  }finally{SelectObject(dc,old);DeleteObject(bmp);DeleteDC(dc);}
 }
 public static int Verify(string exe) {
  IntPtr m=LoadLibraryExW(exe,IntPtr.Zero,2),taskbar=IntPtr.Zero;
  var large=new IntPtr[1];var small=new IntPtr[1];
  if(m==IntPtr.Zero)throw new System.ComponentModel.Win32Exception();
  try {
   var group=Resource(m,14,1);int count=BitConverter.ToUInt16(group,4);
   int[] expected={16,20,24,32,40,48,64,96,128,256};
   if(count!=expected.Length)throw new Exception("Incomplete embedded icon sizes.");
   for(int i=0;i<count;i++) {
    int entry=6+i*14,side=group[entry]==0?256:group[entry];
    if(side!=expected[i])throw new Exception("Wrong embedded icon dimensions.");
    var frame=Resource(m,3,BitConverter.ToUInt16(group,entry+12));
    if(side<256 && BitConverter.ToUInt32(frame,0)!=40)throw new Exception("Small icon is not a native 32-bit DIB.");
    if(side==256 && (frame[0]!=137 || frame[1]!=80))throw new Exception("Missing high-resolution PNG icon.");
   }
   taskbar=LoadImageW(m,(IntPtr)1,1,32,32,0);
   uint extracted=ExtractIconExW(exe,0,large,small,1);
   if(taskbar==IntPtr.Zero || extracted==0 || large[0]==IntPtr.Zero || small[0]==IntPtr.Zero)
    throw new Exception("Cannot extract executable icons: resource="+taskbar+", count="+extracted+", large="+large[0]+", small="+small[0]);
   var a=Pixels(taskbar);var b=Pixels(large[0]);int colored=0;
   for(int i=0;i<a.Length;i++){if(a[i]!=b[i])throw new Exception("EXE file icon differs from the taskbar resource.");}
   for(int i=0;i<a.Length;i+=4)if(a[i]!=a[i+1] || a[i+1]!=a[i+2])colored++;
   if(colored<50)throw new Exception("The embedded character icon is blank.");
   return count;
  }finally{if(taskbar!=IntPtr.Zero)DestroyIcon(taskbar);foreach(var icon in large)if(icon!=IntPtr.Zero)DestroyIcon(icon);foreach(var icon in small)if(icon!=IntPtr.Zero)DestroyIcon(icon);FreeLibrary(m);}
 }
}
'@
}
# Copy only the EXE, with a fresh path and no sidecar ICO. This also avoids the
# development workspace's inherited Low-integrity label and Shell cache.
$verifyDir = Join-Path ([IO.Path]::GetTempPath()) ('lingqi-icon-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $verifyDir | Out-Null
$isolatedExe = Join-Path $verifyDir 'lingqi.exe'
try {
    [IO.File]::Copy((Resolve-Path -LiteralPath $Program).Path, $isolatedExe)
    $count = [LingqiEmbeddedIconVerifier]::Verify($isolatedExe)
    Write-Output "PASS: isolated EXE has $count embedded icon sizes; native file icon equals taskbar icon."
} finally {
    if (Test-Path -LiteralPath $isolatedExe) { Remove-Item -LiteralPath $isolatedExe }
    Remove-Item -LiteralPath $verifyDir
}
