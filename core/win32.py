"""Accès à l'API Windows par ctypes : Bureau, icônes, opérations de fichiers."""
from __future__ import annotations

import ctypes as C
import os
import sys
import threading
import winreg
from ctypes import wintypes as W

from .constants import APP_NAME

user32 = C.WinDLL("user32", use_last_error=True)
gdi32 = C.WinDLL("gdi32")
shell32 = C.WinDLL("shell32")
ole32 = C.WinDLL("ole32")
dwmapi = C.WinDLL("dwmapi")
kernel32 = C.WinDLL("kernel32", use_last_error=True)


def _sig(fn, res, *args):
    fn.restype, fn.argtypes = res, args


_sig(user32.FindWindowExW, W.HWND, W.HWND, W.HWND, W.LPCWSTR, W.LPCWSTR)
_sig(user32.GetWindow, W.HWND, W.HWND, W.UINT)
_sig(user32.SetWindowPos, W.BOOL, W.HWND, W.HWND, C.c_int, C.c_int, C.c_int, C.c_int, W.UINT)
_sig(user32.ShowWindow, W.BOOL, W.HWND, C.c_int)
_sig(user32.IsWindow, W.BOOL, W.HWND)
_sig(user32.IsWindowVisible, W.BOOL, W.HWND)
_sig(user32.WindowFromPoint, W.HWND, W.POINT)
_sig(user32.GetClassNameW, C.c_int, W.HWND, W.LPWSTR, C.c_int)
_sig(user32.GetWindowLongPtrW, C.c_ssize_t, W.HWND, C.c_int)
_sig(user32.SetWindowLongPtrW, C.c_ssize_t, W.HWND, C.c_int, C.c_ssize_t)
_sig(user32.SendMessageTimeoutW, C.c_ssize_t, W.HWND, W.UINT, W.WPARAM, W.LPARAM, W.UINT,
     W.UINT, C.POINTER(C.c_size_t))
_sig(user32.SetForegroundWindow, W.BOOL, W.HWND)
_sig(user32.PostMessageW, W.BOOL, W.HWND, W.UINT, W.WPARAM, W.LPARAM)
_sig(user32.RegisterWindowMessageW, W.UINT, W.LPCWSTR)
_sig(user32.RegisterHotKey, W.BOOL, W.HWND, C.c_int, W.UINT, W.UINT)
_sig(user32.UnregisterHotKey, W.BOOL, W.HWND, C.c_int)
_sig(user32.GetAsyncKeyState, C.c_short, C.c_int)
_sig(user32.GetDC, W.HDC, W.HWND)
_sig(user32.ReleaseDC, C.c_int, W.HWND, W.HDC)
_sig(gdi32.GetObjectW, C.c_int, W.HANDLE, C.c_int, C.c_void_p)
_sig(gdi32.DeleteObject, W.BOOL, W.HANDLE)
_sig(gdi32.GetDIBits, C.c_int, W.HDC, W.HBITMAP, W.UINT, W.UINT, C.c_void_p, C.c_void_p, W.UINT)
_sig(shell32.SHCreateItemFromParsingName, C.c_long, W.LPCWSTR, C.c_void_p, C.c_void_p,
     C.POINTER(C.c_void_p))
_sig(dwmapi.DwmSetWindowAttribute, C.c_long, W.HWND, W.DWORD, C.c_void_p, W.DWORD)
_sig(kernel32.CreateMutexW, W.HANDLE, C.c_void_p, W.BOOL, W.LPCWSTR)

WM_HOTKEY = 0x0312
SWP_ZONLY = 0x0001 | 0x0002 | 0x0010 | 0x0200 | 0x0400  # nosize nomove noactivate noowner nosending
HWND_TOP, HWND_TOPMOST, HWND_NOTOPMOST = 0, -1, -2


# ---------------------------------------------------------------- Bureau
def find_desktop():
    """(hôte, SHELLDLL_DefView, liste d'icônes) ; des zéros si Explorer est absent."""
    for cls in ("Progman", "WorkerW"):
        host = None
        while True:
            host = user32.FindWindowExW(None, host, cls, None)
            if not host:
                break
            view = user32.FindWindowExW(host, None, "SHELLDLL_DefView", None)
            if view:
                return host, view, user32.FindWindowExW(view, None, "SysListView32", None) or 0
    return 0, 0, 0


def windows_hides_icons() -> bool:
    """Vrai si l'utilisateur a lui-même décoché « Afficher les icônes du Bureau »."""
    key = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as k:
            return bool(winreg.QueryValueEx(k, "HideIcons")[0])
    except OSError:
        return False


def set_native_icons(visible: bool):
    """Masque la liste d'icônes sans toucher au registre : relancer Explorer suffit à la rétablir."""
    listview = find_desktop()[2]
    if not listview or (visible and windows_hides_icons()):
        return
    if bool(user32.IsWindowVisible(listview)) != visible:
        user32.ShowWindow(listview, 5 if visible else 0)


def _is_topmost(hwnd) -> bool:
    return bool(user32.GetWindowLongPtrW(hwnd, -20) & 0x8)


def keep_above_desktop(hwnds: list[int]):
    """Place les fenêtres juste au-dessus du Bureau, donc sous toutes les applications."""
    host = find_desktop()[0]
    if not host or not hwnds:
        return
    wanted, anchor, inside = set(hwnds), None, 0
    h = user32.GetWindow(host, 3)
    while h:
        if h in wanted:
            if anchor is None:
                inside += 1
        elif user32.IsWindowVisible(h):
            anchor = h
            break
        h = user32.GetWindow(h, 3)
    if inside == len(wanted) and not any(_is_topmost(w) for w in wanted):
        return
    for hwnd in hwnds:
        if _is_topmost(hwnd):
            user32.SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_ZONLY)
        after = anchor if anchor and not _is_topmost(anchor) else HWND_TOP
        user32.SetWindowPos(hwnd, after, 0, 0, 0, 0, SWP_ZONLY)


def raise_topmost(hwnds):
    for hwnd in hwnds:
        user32.SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_ZONLY)


def set_no_activate(hwnd: int):
    user32.SetWindowLongPtrW(hwnd, -20, user32.GetWindowLongPtrW(hwnd, -20) | 0x08000000)


class DesktopClicks:
    """Détecte un double-clic sur une partie vide du Bureau, sans crochet souris global."""

    def __init__(self):
        self.last = None
        user32.GetAsyncKeyState(1)

    def poll(self) -> bool:
        if not user32.GetAsyncKeyState(1) & 1:
            return False
        pt = W.POINT()
        user32.GetCursorPos(C.byref(pt))
        buf = C.create_unicode_buffer(64)
        user32.GetClassNameW(user32.WindowFromPoint(pt), buf, 64)
        if buf.value not in ("Progman", "WorkerW", "SHELLDLL_DefView", "SysListView32"):
            self.last = None
            return False
        now, prev = kernel32.GetTickCount(), self.last
        if (prev and now - prev[0] <= user32.GetDoubleClickTime()
                and abs(pt.x - prev[1]) < 6 and abs(pt.y - prev[2]) < 6):
            self.last = None
            return not self._icon_selected()
        self.last = (now, pt.x, pt.y)
        return False

    @staticmethod
    def _icon_selected() -> bool:
        lv, res = find_desktop()[2], C.c_size_t()
        if not lv or not user32.IsWindowVisible(lv):
            return False
        ok = user32.SendMessageTimeoutW(lv, 0x1032, 0, 0, 2, 200, C.byref(res))
        return not ok or res.value > 0


# ---------------------------------------------------------------- Apparence
class _Accent(C.Structure):
    _fields_ = [("state", C.c_int), ("flags", C.c_int), ("color", C.c_uint), ("anim", C.c_int)]


class _CompAttr(C.Structure):
    _fields_ = [("attr", C.c_int), ("data", C.c_void_p), ("size", C.c_size_t)]


def set_blur(hwnd: int, enabled: bool):
    accent = _Accent(3 if enabled else 0, 0, 0, 0)
    data = _CompAttr(19, C.cast(C.pointer(accent), C.c_void_p), C.sizeof(accent))
    user32.SetWindowCompositionAttribute(W.HWND(hwnd), C.byref(data))
    corner = C.c_int(2)
    dwmapi.DwmSetWindowAttribute(hwnd, 33, C.byref(corner), 4)
    none = C.c_uint(0xFFFFFFFE)  # pas de liseré système : la zone dessine le sien
    dwmapi.DwmSetWindowAttribute(hwnd, 34, C.byref(none), 4)


def set_dark_titlebar(hwnd: int, dark: bool):
    v = C.c_int(int(dark))
    dwmapi.DwmSetWindowAttribute(hwnd, 20, C.byref(v), 4)


# ---------------------------------------------------------------- Icônes et miniatures
class _BITMAP(C.Structure):
    _fields_ = [("type", C.c_long), ("w", C.c_long), ("h", C.c_long), ("stride", C.c_long),
                ("planes", W.WORD), ("bpp", W.WORD), ("bits", C.c_void_p)]


class _BIH(C.Structure):
    _fields_ = [("size", W.DWORD), ("w", C.c_long), ("h", C.c_long), ("planes", W.WORD),
                ("bpp", W.WORD), ("comp", W.DWORD), ("img", W.DWORD), ("xp", C.c_long),
                ("yp", C.c_long), ("used", W.DWORD), ("imp", W.DWORD), ("extra", W.DWORD * 4)]


_IID_FACTORY = (C.c_ubyte * 16).from_buffer_copy(
    bytes.fromhex("798bc1bc16ba2f4480c48a59c30c463b"))


def com_init():
    ole32.CoInitializeEx(None, 2)


def shell_image(path: str, size: int):
    """(octets BGRA, largeur, hauteur, mode alpha) ou None. mode : opaque, premultiplied, straight. COM doit être initialisé."""
    ptr = C.c_void_p()
    if shell32.SHCreateItemFromParsingName(path, None, _IID_FACTORY, C.byref(ptr)) < 0:
        return None
    vtbl = C.cast(ptr, C.POINTER(C.POINTER(C.c_void_p))).contents
    get_image = C.WINFUNCTYPE(C.c_long, C.c_void_p, W.SIZE, C.c_int, C.POINTER(W.HBITMAP))(vtbl[3])
    release = C.WINFUNCTYPE(C.c_ulong, C.c_void_p)(vtbl[2])
    hbm = W.HBITMAP()
    try:
        if get_image(ptr, W.SIZE(size, size), 0, C.byref(hbm)) < 0 or not hbm:
            return None
    finally:
        release(ptr)
    dc = user32.GetDC(None)
    try:
        bm = _BITMAP()
        gdi32.GetObjectW(hbm, C.sizeof(bm), C.byref(bm))
        head = _BIH(40, bm.w, -abs(bm.h), 1, 32)
        buf = C.create_string_buffer(bm.w * abs(bm.h) * 4)
        if not gdi32.GetDIBits(dc, hbm, 0, abs(bm.h), buf, C.byref(head), 0):
            return None
        raw = buf.raw
        # Windows renvoie, selon la source, un alpha prémultiplié ou non : une couleur
        # supérieure à son alpha ne peut exister que dans le second cas.
        a = raw[3::4]
        if not any(a):
            mode = "opaque"
        elif any(c > k for i in range(3) for c, k in zip(raw[i::4], a)):
            mode = "straight"
        else:
            mode = "premultiplied"
        return raw, bm.w, abs(bm.h), mode
    finally:
        user32.ReleaseDC(None, dc)
        gdi32.DeleteObject(hbm)


# ---------------------------------------------------------------- Actions sur les fichiers
class _SEI(C.Structure):
    _fields_ = [("cb", W.DWORD), ("mask", W.ULONG), ("hwnd", W.HWND), ("verb", W.LPCWSTR),
                ("file", W.LPCWSTR), ("params", W.LPCWSTR), ("dir", W.LPCWSTR),
                ("show", C.c_int), ("inst", W.HINSTANCE), ("idl", C.c_void_p),
                ("cls", W.LPCWSTR), ("key", W.HKEY), ("hot", W.DWORD), ("icon", W.HANDLE),
                ("proc", W.HANDLE)]


def shell_execute(path: str, verb: str | None = None) -> bool:
    info = _SEI(cb=C.sizeof(_SEI), mask=0x0C if verb == "properties" else 0, verb=verb,
                file=path, show=1, dir=None if path.startswith("::") else os.path.dirname(path))
    return bool(shell32.ShellExecuteExW(C.byref(info)))


def show_in_explorer(path: str):
    shell32.ShellExecuteW(None, None, "explorer.exe", f'/select,"{path}"', None, 1)


def empty_recycle_bin():
    threading.Thread(target=lambda: shell32.SHEmptyRecycleBinW(None, None, 0), daemon=True).start()


class _FILEOP(C.Structure):
    _fields_ = [("hwnd", W.HWND), ("func", W.UINT), ("src", C.c_void_p), ("dst", C.c_void_p),
                ("flags", W.WORD), ("aborted", W.BOOL), ("map", C.c_void_p), ("title", W.LPCWSTR)]


def transfer(paths: list[str], folder: str, move: bool):
    """Copie ou déplace avec la boîte de dialogue de Windows (conflits, Ctrl+Z)."""
    def run():
        src = C.create_unicode_buffer("\0".join(paths) + "\0\0")
        dst = C.create_unicode_buffer(folder + "\0\0")
        op = _FILEOP(func=1 if move else 2, src=C.addressof(src), dst=C.addressof(dst), flags=0x40)
        com_init()
        shell32.SHFileOperationW(C.byref(op))
        ole32.CoUninitialize()
    t = threading.Thread(target=run)
    t.start()
    return t


# ---------------------------------------------------------------- Application
_RUN = r"Software\Microsoft\Windows\CurrentVersion\Run"


def autostart_enabled() -> bool:
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, _RUN) as k:
            winreg.QueryValueEx(k, APP_NAME)
            return True
    except OSError:
        return False


def set_autostart(enabled: bool):
    if getattr(sys, "frozen", False):
        cmd = f'"{sys.executable}"'
    else:
        exe = os.path.join(os.path.dirname(sys.executable), "pythonw.exe")
        cmd = f'"{exe}" "{os.path.abspath(sys.argv[0])}"'
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, _RUN, 0, winreg.KEY_SET_VALUE) as k:
        if enabled:
            winreg.SetValueEx(k, APP_NAME, 0, winreg.REG_SZ, cmd)
        else:
            try:
                winreg.DeleteValue(k, APP_NAME)
            except FileNotFoundError:
                pass


_mutex = None


def acquire_single_instance() -> bool:
    global _mutex
    _mutex = kernel32.CreateMutexW(None, False, f"Local\\{APP_NAME}.instance")
    return C.get_last_error() != 183


MSG_SHOW = user32.RegisterWindowMessageW(f"{APP_NAME}.show")
MSG_TASKBAR = user32.RegisterWindowMessageW("TaskbarCreated")


def wake_other_instance():
    user32.PostMessageW(0xFFFF, MSG_SHOW, 0, 0)


def register_hotkeys(keys: dict[int, int]) -> list[int]:
    """Renvoie les identifiants refusés (raccourci déjà pris par un autre logiciel)."""
    return [i for i, vk in keys.items() if not user32.RegisterHotKey(None, i, 0x4003, vk)]


def unregister_hotkeys(ids):
    for i in ids:
        user32.UnregisterHotKey(None, i)
