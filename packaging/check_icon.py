"""Check an inert PE's icon resources and ask the Windows shell for file icons.

No executable code is loaded. This check reads only file metadata and returned
icon bitmaps. It does not inspect the screen, other apps or the icon cache.
"""
import ctypes as c
from ctypes import wintypes as w
import hashlib
import json
from pathlib import Path
import struct
import sys

APP = Path(__file__).resolve().parents[1] / "app" / "assets"
SIDES = [16,20,24,28,32,36,40,48,56,60,64,72,80,96,128,192,256]
kernel, shell, user, gdi = (c.WinDLL(lib, use_last_error=True)
                            for lib in ("kernel32","shell32","user32","gdi32"))
Ptr = c.c_void_p


def api(fn, result, *params):
    fn.argtypes, fn.restype = params, result
    return fn


def require(value):
    if not value:
        raise c.WinError(c.get_last_error())
    return value


def resource(module, name, kind):
    entry = require(api(kernel.FindResourceW, Ptr, Ptr, Ptr, Ptr)(module, name, kind))
    size = require(api(kernel.SizeofResource, w.DWORD, Ptr, Ptr)(module, entry))
    loaded = require(api(kernel.LoadResource, Ptr, Ptr, Ptr)(module, entry))
    return c.string_at(require(api(kernel.LockResource, Ptr, Ptr)(loaded)), size)


def resources(exe, ico):
    module = require(api(kernel.LoadLibraryExW, Ptr, w.LPCWSTR, Ptr, w.DWORD)(str(exe), None, 2))
    try:
        group = resource(module, 1, 14)  # RT_GROUP_ICON
        if group[:6] != struct.pack("<HHH",0,1,len(SIDES)) or group[:6] != ico[:6]:
            raise ValueError("Unexpected Windows icon group")
        for i, side in enumerate(SIDES):
            start = 6 + i*16
            offset = 6 + i*14
            w8, h8, _, _, planes, depth, length, pos = struct.unpack_from("<BBBBHHII",ico,start)
            if (w8 or 256,h8 or 256,planes,depth) != (side,side,1,32):
                raise ValueError("Incorrect frame metadata")
            if group[offset:offset+12] != ico[start:start+12]:
                raise ValueError(f"Icon group differs at {side} px")
            key, = struct.unpack_from("<H",group,offset+12)
            payload = resource(module,key,3)  # RT_ICON
            if payload != ico[pos:pos+length] or struct.unpack_from(">II",payload,16)!=(side,side):
                raise ValueError(f"Incorrect embedded image at {side} px")
        return SIDES
    finally:
        api(kernel.FreeLibrary,w.BOOL,Ptr)(module)


class FileInfo(c.Structure):
    _fields_ = [("icon",Ptr),("index",c.c_int),("attrs",w.DWORD),
                ("name",w.WCHAR*260),("type",w.WCHAR*80)]


class IconInfo(c.Structure):
    _fields_ = [("flag",w.BOOL),("x",w.DWORD),("y",w.DWORD),("mask",Ptr),("color",Ptr)]


class Bitmap(c.Structure):
    _fields_ = [("kind",w.LONG),("width",w.LONG),("height",w.LONG),("stride",w.LONG),
                ("planes",w.WORD),("depth",w.WORD),("bits",Ptr)]


def shell_icon(exe, small):
    info, icon, bitmap = FileInfo(), IconInfo(), Bitmap()
    flags = 0x100 | int(small)  # SHGFI_ICON + SHGFI_SMALLICON or SHGFI_LARGEICON
    require(api(shell.SHGetFileInfoW,Ptr,w.LPCWSTR,w.DWORD,Ptr,w.UINT,w.UINT)(
        str(exe),0,c.byref(info),c.sizeof(info),flags))
    dc = None
    try:
        require(api(user.GetIconInfo,w.BOOL,Ptr,Ptr)(info.icon,c.byref(icon)))
        require(api(gdi.GetObjectW,c.c_int,Ptr,c.c_int,Ptr)(icon.color,c.sizeof(bitmap),c.byref(bitmap)))
        n = bitmap.width
        if n < 12 or n > 512 or n != bitmap.height:
            raise ValueError("Unexpected shell icon dimensions")
        dib = c.create_string_buffer(struct.pack("<IiiHHIIIIII",40,n,-n,1,32,0,0,0,0,0,0))
        buf = c.create_string_buffer(n*n*4)
        dc = require(api(gdi.CreateCompatibleDC,Ptr,Ptr)(None))
        rows = api(gdi.GetDIBits,c.c_int,Ptr,Ptr,w.UINT,w.UINT,Ptr,Ptr,w.UINT)(
            dc,icon.color,0,n,buf,dib,0)
        if rows != n:
            raise ValueError("Incomplete shell image")
        data = buf.raw
        bgra = list(struct.iter_unpack("BBBB",data))
        tile = bgra[(n//8)*n+n//2]
        bird = bgra[(n//2)*n+5*n//8]
        if tile != (252,218,223,255) or bird != (39,23,24,255) or bgra[0][3] > 4:
            raise ValueError(f"Shell image mismatch at {n} pixels. Tile {tile}, bird {bird}")
        return {"size":n,"tile":"#DFDAFC","silhouette":"#181727",
                "bitmap_bgra_sha256":hashlib.sha256(data).hexdigest()}
    finally:
        if dc:
            api(gdi.DeleteDC,w.BOOL,Ptr)(dc)
        for handle in (icon.color,icon.mask):
            if handle:
                api(gdi.DeleteObject,w.BOOL,Ptr)(handle)
        api(user.DestroyIcon,w.BOOL,Ptr)(info.icon)


def audit(exe):
    svg = hashlib.sha256((APP/"Tracknest-Takeoff-C.svg").read_bytes()).hexdigest()
    ico = (APP/"Tracknest.ico").read_bytes()
    digest = hashlib.sha256(ico).hexdigest()
    if svg != "08ae72eba2e886e9d3387de70f89151b4d2bcf03710e61b01e8870c3d8f5813e":
        raise ValueError("Unexpected source mark")
    if digest != "be99e5fb97eac28e2eac988c0f241ade887e09c320dc7c21fce053a90f3804f7":
        raise ValueError("Unexpected ICO")
    header = (APP/"Tracknest-header.png").read_bytes()
    mark = hashlib.sha256(header).hexdigest()
    if mark != "18d63e680bee9dad9534b050249517247b10b0fcf50d0c1904159083aec34f41":
        raise ValueError("Unexpected header coverage")
    binary = exe.read_bytes()
    if header not in binary:
        raise ValueError("The approved header mask was not embedded")
    return {"svg_sha256":svg,"ico_sha256":digest,"header_sha256":mark,
            "executable_sha256":hashlib.sha256(binary).hexdigest(),
            "verified_resource_sizes":resources(exe,ico),
            "shell_small":shell_icon(exe,True),"shell_large":shell_icon(exe,False),
            "scope":"PE resource bytes and Shell file icon bitmaps. No visible window, taskbar or folder inspection."}


if __name__ == "__main__":
    print(json.dumps(audit(Path(sys.argv[1]).resolve(strict=True)),indent=2))
