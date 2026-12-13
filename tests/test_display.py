"""Exercise the simulation DLL, with no USB access."""
import ctypes
import os
import sys
import time
import unittest
import tempfile
from pathlib import Path
from unittest.mock import patch

root = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(root/"plugins/myth-libusb0"))
from myth_libusb0 import native as n


class Lifecycle(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.sim = ctypes.CDLL(str(root/"native/target/debug/myth_usb.dll"))
        assert cls.sim.myth_simulation() == 1
        with patch.object(n.c, "CDLL", return_value=cls.sim):
            n.library()

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name)
        ctx = patch.dict(os.environ, MYTH_SIM_DIR=tmp.name)
        ctx.start()
        self.addCleanup(ctx.stop)

    def open(self, index=0):
        key = n.call(n.OPEN, arg=index)
        self.addCleanup(n.call, n.CLOSE, key)
        return key

    def test_open_close(self):
        a = self.open()
        with self.assertRaises(OSError):
            self.open()
        b = self.open(1)
        with self.assertRaises(OSError):
            n.call(n.FRAME, b, data=bytes(320*240*3))
        n.call(n.CLOSE, a)
        n.call(n.CLOSE, a)
        self.assertNotEqual(self.open(), a)
        with self.assertRaises(OSError):
            n.call(n.STATUS, a)

    def test_latest_and_light(self):
        a = self.open()
        for value in (128, 42, 255):
            n.call(n.FRAME, a, data=bytes([value])*(320*240*3))
        for light in (50, 0, 100):
            n.call(n.LIGHT, a, light)
            time.sleep(.25)
            y = (self.home/"MCVKA08").read_bytes()[9]
            self.assertEqual(y, {50:126, 0:16, 100:235}[light])

    def test_idle_recovery(self):
        a = self.open()
        (self.home/"offline").touch()
        n.call(n.FRAME, a, data=bytes(320*240*3))
        with self.assertRaisesRegex(OSError, "disconnect"):
            n.call(n.STATUS, a)
        (self.home/"offline").unlink()
        time.sleep(4.5)
        self.assertGreaterEqual(n.call(n.STATUS, a), 2*153616)

    def test_settings(self):
        for data in (b"xx", bytes([0, 5, 1]), bytes([10, 11, 1]), bytes([30, 10, 31])):
            with self.assertRaises(OSError):
                n.call(n.OPEN, arg=0, data=data)
        a = n.call(n.OPEN, arg=0, data=bytes([15, 5, 2]))
        self.addCleanup(n.call, n.CLOSE, a)
        for i in range(10):
            n.call(n.FRAME, a, data=bytes([i])*(320*240*3))
        self.assertEqual(n.call(6, a, 0), 10)
        self.assertLess(n.call(6, a, 1), 10)

    def test_abi_mismatch(self):
        n.library.cache_clear()
        try:
            with patch.object(n.c, "CDLL") as loader:
                loader.return_value.myth_abi_version.return_value = 9
                with self.assertRaises(OSError):
                    n.library()
        finally:
            with patch.object(n.c, "CDLL", return_value=self.sim):
                n.library()
