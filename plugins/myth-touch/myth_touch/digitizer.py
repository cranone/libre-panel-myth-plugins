"""Read only the 374A:A401 touch digitizer. No global input hooks."""
import ctypes as c
from ctypes import wintypes as w
from contextlib import contextmanager
from time import monotonic

hid = c.WinDLL("hid", use_last_error=True)
setup = c.WinDLL("setupapi", use_last_error=True)
kernel = c.WinDLL("kernel32", use_last_error=True)
setup.SetupDiGetClassDevsW.restype = kernel.CreateFileW.restype = w.HANDLE
kernel.CreateEventW.restype = w.HANDLE
INVALID = c.c_void_p(-1).value


def paths():
    guid = c.create_string_buffer(16)
    hid.HidD_GetHidGuid(guid)
    devices = w.HANDLE(setup.SetupDiGetClassDevsW(guid, None, None, 18))
    if devices.value == INVALID:
        raise c.WinError(c.get_last_error())
    found = []
    try:
        info = c.create_string_buffer(32)  # SP_DEVICE_INTERFACE_DATA, x64
        c.c_uint.from_buffer(info).value = 32
        for i in range(1024):
            if not setup.SetupDiEnumDeviceInterfaces(devices, None, guid, i, info):
                break
            detail = c.create_string_buffer(4096)
            c.c_uint.from_buffer(detail).value = 8
            if setup.SetupDiGetDeviceInterfaceDetailW(devices, info, detail, len(detail), None, None):
                path = c.wstring_at(c.addressof(detail) + 4)
                if path.lower().split("#")[1:2] == ["vid_374a&pid_a401"]:
                    found.append(path)
    finally:
        setup.SetupDiDestroyDeviceInfoList(devices)
    return found


@contextmanager
def opened():
    matches = paths()
    if len(matches) != 1:
        raise OSError(f"Expected one 374A:A401 touch device, found {len(matches)}")
    handle = w.HANDLE(kernel.CreateFileW(matches[0], w.DWORD(0x80000000), 3, None, 3, 0x40000000, None))
    if handle.value == INVALID:
        raise c.WinError(c.get_last_error())
    pp = w.HANDLE()
    event = w.HANDLE(kernel.CreateEventW(None, True, False, None))
    try:
        if not event.value or not hid.HidD_GetPreparsedData(handle, c.byref(pp)):
            raise c.WinError(c.get_last_error())
        caps = (w.USHORT * 32)()
        if hid.HidP_GetCaps(pp, caps) != 0x110000 or caps[:3] != [4, 13, 32]:
            raise OSError("Unsupported HID descriptor")
        hid.HidD_FlushQueue(handle)
        yield handle, pp, event
    finally:
        if pp.value:
            hid.HidD_FreePreparsedData(pp)
        if event.value:
            kernel.CloseHandle(event)
        kernel.CloseHandle(handle)


def decode(pp, buf):
    contacts = []
    for link in range(1, 6):
        usages = (w.USHORT * 8)()
        size = w.ULONG(8)
        if hid.HidP_GetUsages(0, 13, link, usages, c.byref(size), pp, buf, 32) != 0x110000:
            raise OSError("Invalid touch usage")
        if 0x42 not in usages[:size.value]:
            continue
        point = []
        for page, usage in ((13, 0x51), (1, 0x30), (1, 0x31)):
            value = w.ULONG()
            if hid.HidP_GetUsageValue(0, page, link, usage, c.byref(value), pp, buf, 32) != 0x110000:
                raise OSError("Invalid touch coordinate")
            point.append(value.value)
        contacts.append(tuple(point))
    return contacts


def reports(stop):
    with opened() as (handle, pp, event):
        buf = c.create_string_buffer(32)
        while not stop():
            # OVERLAPPED contains two pointers, an eight-byte union and hEvent.
            ov = (w.HANDLE * 4)(None, None, None, event.value)
            n = w.DWORD()
            kernel.ResetEvent(event)
            if not kernel.ReadFile(handle, buf, 32, c.byref(n), c.byref(ov)):
                if c.get_last_error() != 997:
                    raise c.WinError(c.get_last_error())
                try:
                    while kernel.WaitForSingleObject(event, 100) == 258:
                        if stop():
                            return
                finally:
                    kernel.CancelIoEx(handle, c.byref(ov))
                    ok = kernel.GetOverlappedResult(handle, c.byref(ov), c.byref(n), True)
                if not ok:
                    raise c.WinError(c.get_last_error())
            if n.value == 32 and buf[0] == b"\x01":
                yield decode(pp, buf)


if __name__ == "__main__":
    end = monotonic() + 85
    print("Ready", flush=True)
    last = None
    for points in reports(lambda: monotonic() >= end):
        if bool(points) != last:
            print(points, flush=True)
            last = bool(points)
