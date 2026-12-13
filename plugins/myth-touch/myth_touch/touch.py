"""Live widget hit testing for the C03. Rendering a preview never starts input."""
from dataclasses import dataclass
import logging
import threading
from time import monotonic

log = logging.getLogger(__name__)
AUDIO = ("microphone", "speaker")
POWER = ("shutdown", "restart")
states = {}
active = None


def canvas(x, y):
    if 0 <= x <= 4096 and 0 <= y <= 4096:
        return min(959, y * 960 // 4096), min(359, (4096 - x) * 360 // 4096)
    return None


@dataclass(frozen=True)
class Target:
    action: str
    identity: str
    x: int
    y: int
    w: int
    h: int
    hold_ms: int

    def contains(self, point):
        margin = 6 if self.action in AUDIO else 0
        return point is not None and (self.x-margin <= point[0] < self.x+self.w+margin
                                      and self.y-margin <= point[1] < self.y+self.h+margin)


class Gesture:
    """One down/up pair, cancelling on drag, multiple fingers or a stale layout."""
    def __init__(self):
        self.down = None
        self.blocked = False
        self.until = 0

    def feed(self, points, hit, now):
        if not points:
            self.blocked = False
            down, self.down = self.down, None
            if down:
                finger, start, origin, target = down
                if target.hold_ms <= (now - start) * 1000 <= 8000 and hit(origin) == target:
                    self.until = now + .35
                    return target
            return None
        if self.blocked:
            return None
        if len(points) == 1 and now >= self.until:
            finger, x, y = points[0]
            pos = canvas(x, y)
            target = hit(pos) if pos else None
            if target and self.down is None:
                self.down = finger, now, pos, target
                return None
            if self.down and self.down[0] == finger and self.down[3] == target:
                return None
        self.down = None
        self.blocked = True


def visible(frame, target, image):
    # The host gives the display the composited frame, not its theme. Only bind
    # a widget if its opaque pixels actually arrived at the corresponding place.
    from PIL import ImageChops
    t = target
    if not frame or t.x < 0 or t.y < 0 or t.x+t.w > frame.width or t.y+t.h > frame.height:
        return False
    # Ignore the transient press border. Widget render and USB submission are
    # asynchronous, so the frame can legitimately be one highlight behind.
    border = max(1, t.w//14)
    if min(t.w, t.h) <= 2*border:
        return False
    image = image.crop((border, border, t.w-border, t.h-border))
    mask = image.getchannel("A").point(lambda a: 255 if a == 255 else 0)
    if mask.histogram()[255] < 16:
        return False
    area = frame.crop((t.x+border, t.y+border, t.x+t.w-border, t.y+t.h-border))
    diff = ImageChops.difference(area, image.convert("RGB"))
    return all(high <= 2 for _, high in ImageChops.multiply(diff, mask.convert("RGB")).getextrema())


class Controller:
    def __init__(self, context):
        self.stop = threading.Event()
        self.guard = threading.Lock()
        self.targets = {}
        self.context = context
        self.pressed = None
        self.confirming = False
        self.threads = []
        self.last_draw = 0

    def online(self):
        return not self.stop.is_set() and self.context.connected

    def launch(self, fn):
        thread = threading.Thread(target=fn, name="myth-" + fn.__name__, daemon=True)
        self.threads.append(thread)
        thread.start()

    def register(self, target, image):
        now = self.last_draw = monotonic()
        with self.guard:
            self.targets = {k: v for k, v in self.targets.items() if now - v[0] < 2}
            self.targets[target.identity] = (now, target, image)

    def hit(self, pos):
        if not self.online():
            return None
        with self.guard:
            candidates = list(self.targets.values())
            frame = self.context.current_frame()
        found = [t for at, t, img in candidates if monotonic()-at < 2
                 and t.contains(pos) and visible(frame, t, img)]
        return found[0] if len(found) == 1 else None

    def poll_audio(self):
        from .actions import muted
        while not self.stop.wait(.6) and self.online():
            with self.guard:
                requested = {t.action for at, t, _ in self.targets.values()
                             if monotonic()-at < 2 and t.action in AUDIO}
            for action in requested:
                try:
                    states[action] = muted(action)
                except OSError:
                    states[action] = None

    def dispatch(self, target):
        from .actions import muted, confirm_power
        if not self.online() or self.confirming:
            return
        if target.action in AUDIO:
            try:
                states[target.action] = muted(target.action, toggle=True)
            except OSError as exc:
                states[target.action] = None
                log.warning("Cannot toggle %s: %s", target.action, exc)
        elif target.action in POWER:
            self.confirming = True
            def confirm():
                deadline = monotonic() + 30
                def valid():
                    return monotonic() < deadline and self.hit((target.x + target.w//2, target.y + target.h//2)) == target
                try:
                    if valid():
                        confirm_power(target.action, valid)
                finally:
                    self.confirming = False
            threading.Thread(target=confirm, daemon=True).start()

    def listen(self):
        from .digitizer import reports
        while self.online():
            if monotonic() - self.last_draw >= 2:
                self.stop.wait(.2)
                continue
            gesture = Gesture()
            try:
                for points in reports(lambda: not self.online() or monotonic() - self.last_draw >= 2):
                    target = gesture.feed(points, self.hit, monotonic())
                    self.pressed = gesture.down[3] if gesture.down else None
                    if target:
                        self.dispatch(target)
            except OSError as exc:
                log.debug("C03 touch unavailable: %s", exc)
            finally:
                self.pressed = None
            self.stop.wait(1)

    def close(self):
        global active
        self.stop.set()
        if active is self:
            active = None
        for thread in self.threads:
            thread.join(.4)



def start(context):
    global active
    states.clear()
    active = Controller(context)
    active.launch(active.poll_audio)
    active.launch(active.listen)
    return active
