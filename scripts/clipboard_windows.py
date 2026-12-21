"""Exercise Sprig's compact editor on the Windows clipboard in a fresh process."""
import ctypes as c
from ctypes import wintypes as w
from pathlib import Path
import sys
import time
import subprocess
import contextlib

user = c.WinDLL("user32", use_last_error=True)
kernel = c.WinDLL("kernel32", use_last_error=True)
P, D, S = c.c_void_p, w.DWORD, w.LPCWSTR


def api(dll, name, result, *args):
    f = getattr(dll, name)
    f.argtypes, f.restype = args, result
    return f


def check(x):
    if not x:
        raise c.WinError(c.get_last_error())
    return x


@contextlib.contextmanager
def preserve(hwnd):
    # Snapshot ordinary movable-memory text formats only, never files or images.
    check(api(user,"OpenClipboard",w.BOOL,P)(hwnd))
    copies = {}
    blobs = {}
    owner = api(user,"GetClipboardOwner",P)
    get = api(user,"GetClipboardData",P,D)
    lock = api(kernel,"GlobalLock",P,P)
    unlock = api(kernel,"GlobalUnlock",w.BOOL,P)
    size = api(kernel,"GlobalSize",c.c_size_t,P)
    alloc = api(kernel,"GlobalAlloc",P,D,c.c_size_t)
    free = api(kernel,"GlobalFree",P,P)
    def read(fmt):
        h=check(get(fmt))
        n=check(size(h))
        ptr=check(lock(h))
        try:
            return c.string_at(ptr,n)
        finally:
            unlock(h)
    try:
        fmt=user.EnumClipboardFormats(0)
        if fmt and "--restore" not in sys.argv:
            raise RuntimeError("Clipboard in use. Pass --restore to preserve supported text formats.")
        while fmt:
            name=c.create_unicode_buffer(256)
            user.GetClipboardFormatNameW(fmt,name,256)
            if fmt not in (1,7,13,16) and name.value not in (
                "HTML Format", "Chromium Web Custom MIME Data Format",
                "Chromium internal source RFH token", "Chromium internal source URL"):
                raise RuntimeError("Unsupported existing clipboard format, cancelled before modifying it")
            data=blobs[fmt]=read(fmt)
            copies[fmt]=check(alloc(2,len(data)))
            ptr=check(lock(copies[fmt]))
            c.memmove(ptr,data,len(data))
            unlock(copies[fmt])
            fmt=user.EnumClipboardFormats(fmt)
    finally:
        user.CloseClipboard()
    try:
        yield owner
    finally:
        for _ in range(50):
            if user.OpenClipboard(hwnd):break
            time.sleep(.01)
        else:raise RuntimeError("Clipboard busy during restore")
        try:
            if owner()==hwnd:
                check(user.EmptyClipboard())
                for fmt in list(copies):
                    check(api(user,"SetClipboardData",P,D,P)(fmt,copies[fmt]))
                    del copies[fmt]
                for fmt,original in blobs.items():
                    assert read(fmt)==original,"Clipboard restoration mismatch"
                print("Restored and verified all original formats",len(blobs))
        finally:
            user.CloseClipboard()
            for h in copies.values():free(h)


def read_clip():
    check(user.OpenClipboard(None))
    try:
        handle = check(api(user, "GetClipboardData", P, w.UINT)(13))
        ptr = check(api(kernel, "GlobalLock", P, P)(handle))
        try:
            return c.wstring_at(ptr)
        finally:
            api(kernel, "GlobalUnlock", w.BOOL, P)(handle)
    finally:
        user.CloseClipboard()


def main():
    exe = Path(sys.argv[1]).resolve(strict=True)
    proc = subprocess.Popen([str(exe)])
    send = api(user, "SendMessageW", c.c_ssize_t, P, w.UINT, c.c_size_t, c.c_ssize_t)
    hwnd = None
    try:
        for _ in range(100):
            hwnd = api(user, "FindWindowW", P, S, S)("SprigEmbedded", exe.stem)
            if hwnd:
                break
            time.sleep(.1)
        check(hwnd)
        pid = D()
        api(user, "GetWindowThreadProcessId", D, P, P)(hwnd, c.byref(pid))
        assert pid.value == proc.pid
        time.sleep(.5)
        xy = (205 << 16) | 315
        send(hwnd, 513, 1, xy)
        send(hwnd, 514, 0, xy)

        with preserve(hwnd) as owner:
            initial = user.GetClipboardSequenceNumber()
            def char(code):
                if user.GetClipboardSequenceNumber()!=initial and owner()!=hwnd:
                    raise RuntimeError("Another app changed the clipboard")
                send(hwnd,258,code,0)
            char(1)
            char(3)
            assert read_clip() == "Sprig Native"
            char(24)
            assert read_clip() == "Sprig Native"
            char(22)
            char(22)
            char(1)
            char(3)
            assert read_clip() == "Sprig NativeSprig Native", "cut or paste failed"
            char(24)
            sample = "Cafe\u0301 \U0001f980"
            data = sample.encode("utf-16-le")
            for i in range(0, len(data), 2):
                char(int.from_bytes(data[i:i+2], "little"))
            char(1)
            char(24)
            assert read_clip() == sample
            char(22)
            char(1)
            char(3)
            assert read_clip() == sample
            print("Win32 clipboard copy, cut, paste and Unicode round trip passed")
    finally:
        if hwnd and pid.value==proc.pid:
            send(hwnd,16,0,0)
        try:proc.wait(timeout=3)
        except subprocess.TimeoutExpired:proc.terminate()


if __name__=="__main__":
    main()
