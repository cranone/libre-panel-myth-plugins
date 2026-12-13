"""One read-only view per physical display session. Frames are borrowed, never mutate them."""


class DisplayContext:
    def __init__(self, device_id, size):
        self.device_id = device_id
        self.size = size
        self._connected = True
        self._frame = None

    @property
    def connected(self):
        return self._connected

    def current_frame(self):
        return self._frame if self._connected else None

    def _invalidate(self):
        self._connected = False
        self._frame = None
