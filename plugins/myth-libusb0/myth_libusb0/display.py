from pathlib import Path
import tomllib
from libre_panel.devices import DeviceError, Display, FrameError
from . import native
from .context import DisplayContext


class Myth(Display):
    api = 1
    session = 0
    context_api = 1
    _context = None
    _physical = False

    @classmethod
    def get_context(cls):
        return cls._context

    def _disconnect(self):
        ctx = type(self)._context
        if ctx is not None and self.session:
            ctx._invalidate()
            type(self)._context = None

    def _call(self, op, arg=0, data=b""):
        try:
            return native.call(op, self.session, arg, data)
        except (OSError, AttributeError) as exc:
            self.counters.usb_errors += 1
            raise DeviceError(f"{self.name}: {exc}") from exc

    def open(self):
        if not self.session:
            path = Path(__file__).resolve().parents[1] / "settings.toml"
            cfg = {}
            data = b""
            if path.is_file():
                try:
                    cfg = tomllib.loads(path.read_text(encoding="utf-8-sig"))[self.name]
                    values = [cfg[k] for k in ("fps", "warm_fps", "warm_seconds")]
                    if any(type(x) is not int for x in values):
                        raise ValueError("Expected integers")
                    data = bytes(values)
                except (KeyError, TypeError, ValueError, OSError) as exc:
                    raise DeviceError(f"{path}: {exc}") from exc
            self.session = self._call(native.OPEN, self.index, data)
            self._physical = not hasattr(native.library(), "myth_simulation")
            if self._physical:
                type(self)._context = DisplayContext(self.name, self.size)

    def show(self, frame, region=None):
        # The host has already pasted the changed rectangle into this RGB image.
        if frame.size != self.size or frame.mode != "RGB":
            raise FrameError(f"{self.name} expects RGB {self.size}, got {frame.mode} {frame.size}")
        try:
            self.counters.bytes = self._call(native.FRAME, data=frame.tobytes())
        except DeviceError:
            self._disconnect()
            raise
        if self._physical:
            if type(self)._context is None:
                type(self)._context = DisplayContext(self.name, self.size)
            type(self)._context._frame = frame

    def set_brightness(self, percent):
        self._call(native.LIGHT, max(0, min(100, int(percent))))

    def describe(self):
        return f"{self.name} {self.size[0]}x{self.size[1]} (libusb0)"

    def close(self):
        self._disconnect()
        self._physical = False
        if self.session:
            try:
                self._call(native.CLOSE)
            finally:
                self.session = 0


class A08(Myth):
    name = "myth.a08"
    index = 0
    size = (320, 240)


class C03(Myth):
    name = "myth.c03"
    index = 1
    size = (960, 360)
