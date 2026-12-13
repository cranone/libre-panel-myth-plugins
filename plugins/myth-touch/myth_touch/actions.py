"""Fixed Windows actions. Never interpret theme data as commands or paths."""
import ctypes as c
from ctypes import wintypes as w
from contextlib import contextmanager
from uuid import UUID

ole = c.OleDLL("ole32")
user = c.WinDLL("user32")
ptr = c.c_void_p


def guid(value):
    return (c.c_ubyte * 16).from_buffer_copy(UUID(value).bytes_le)


def invoke(obj, index, *args):
    address = c.cast(obj, c.POINTER(c.POINTER(ptr)))[0][index]
    fn = c.WINFUNCTYPE(c.c_long, ptr, *(type(v) for v in args))(address)
    result = fn(obj, *args)
    if result < 0:
        raise OSError(f"Core Audio HRESULT {result & 0xffffffff:#x}")


@contextmanager
def endpoint(mic):
    """Acquire the current default endpoint on this thread, including after device changes."""
    init = c.WinDLL("ole32").CoInitializeEx(None, 0)
    if init < 0 and init != -2147417850:  # RPC_E_CHANGED_MODE: thread already owns an STA
        raise OSError("COM initialization failed")
    enumerator, device, volume = ptr(), ptr(), ptr()
    try:
        ole.CoCreateInstance(guid("BCDE0395-E52F-467C-8E3D-C4579291692E"), None, 1,
                             guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), c.byref(enumerator))
        invoke(enumerator, 4, c.c_int(int(mic)), c.c_int(1), c.pointer(device))
        invoke(device, 3, c.cast(guid("5CDF2C82-841E-4546-9722-0CF74078229A"), ptr),
               w.DWORD(23), ptr(), c.pointer(volume))
        yield volume
    finally:
        for obj in (volume, device, enumerator):
            if obj:
                invoke(obj, 2)
        if init >= 0:
            c.WinDLL("ole32").CoUninitialize()


def muted(action, toggle=False):
    with endpoint(action == "microphone") as volume:
        state = w.BOOL()
        invoke(volume, 15, c.pointer(state))
        if toggle:
            invoke(volume, 14, w.BOOL(not state.value), ptr())
            invoke(volume, 15, c.pointer(state))
        return bool(state.value)


def confirm_power(action, valid):
    name, flag = {"shutdown": ("关机 / Shut down", "/s"), "restart": ("重启 / Restart", "/r")}[action]
    # A physical hold can only open a desktop confirmation. Default to No.
    answer = user.MessageBoxW(None, f"{name}?\n请先保存工作。Save your work before continuing.",
                              "Libre Panel · Myth", 0x00010000 | 0x100 | 0x30 | 4)
    if answer == 6 and valid():
        import subprocess
        directory = c.create_unicode_buffer(1024)
        if not 0 < c.windll.kernel32.GetSystemDirectoryW(directory, len(directory)) < len(directory):
            raise OSError("System directory unavailable")
        subprocess.run([directory.value + r"\shutdown.exe", flag, "/t", "0"],
                       creationflags=0x08000000, check=True)
