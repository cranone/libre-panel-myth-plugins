import ctypes as c
from functools import lru_cache
from pathlib import Path

OPEN, FRAME, LIGHT, STATUS, CLOSE = range(1, 6)


@lru_cache(maxsize=1)
def library():
    if c.sizeof(c.c_void_p) != 8:
        raise OSError("myth_usb requires a 64-bit host")
    dll = c.CDLL(str(Path(__file__).resolve().with_name("myth_usb.dll")))
    dll.myth_abi_version.restype = c.c_uint32
    if dll.myth_abi_version() != 1:
        raise OSError("Unsupported myth_usb ABI")
    dll.myth_call.argtypes = [c.c_uint32, c.c_uint64, c.c_uint32,
                              c.c_char_p, c.c_uint32, c.POINTER(c.c_uint64),
                              c.POINTER(c.c_char)]
    dll.myth_call.restype = c.c_int
    return dll


def call(op, session=0, arg=0, data=b""):
    value = c.c_uint64()
    error = c.create_string_buffer(512)
    if library().myth_call(op, session, arg, data, len(data), c.byref(value), error):
        raise OSError(error.value.decode("utf8", "replace"))
    return value.value
