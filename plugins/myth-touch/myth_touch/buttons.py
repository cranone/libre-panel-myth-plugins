"""Four design palette entries with type-specific asset selectors."""
from PIL import Image, ImageDraw
from libre_panel.plugins import WidgetType
from libre_panel.plugins.drawing import theme_file
from . import touch, bridge


def icon(action, muted):
    # Vector-like fallback for new widgets, also used before any assets exist.
    pic = Image.new("RGBA", (128, 128))
    d = ImageDraw.Draw(pic)
    d.rounded_rectangle((0, 0, 127, 127), 20, "#b299fe" if not muted else "#746a9d")
    white = "#ffffff"
    if action == "shutdown":
        d.arc((29, 30, 99, 100), -58, 238, white, 9)
        d.line((64, 20, 64, 63), white, 9)
    elif action == "restart":
        d.arc((27, 27, 101, 101), -130, 169, white, 9)
        d.polygon([(30, 20), (30, 53), (63, 50)], white)
    elif action == "microphone":
        d.rounded_rectangle((48, 19, 80, 74), 16, white)
        d.arc((33, 29, 95, 89), 0, 180, white, 7)
        d.line((64, 89, 64, 105), white, 7)
        d.line((46, 105, 82, 105), white, 7)
    else:
        d.polygon([(23, 51), (40, 51), (65, 30), (65, 98), (40, 77), (23, 77)], white)
        for r in (25, 43):
            d.arc((61-r, 64-r, 61+r, 64+r), -53, 53, white, 7)
    return pic


def asset(ctx, name):
    # API 1 exposes the theme folder on PluginTheme; guard the optional path.
    root = getattr(getattr(getattr(ctx, "_renderer", None), "theme", None), "root", None)
    if name and root:
        try:
            with Image.open(theme_file(root, name)) as im:
                if im.width * im.height <= 16777216:
                    return im.convert("RGBA")
        except (ValueError, OSError, Image.DecompressionBombError):
            pass
    return None


class Button(WidgetType):
    api = 1
    audio = {"enabled_image": ("asset", ""), "muted_image": ("asset", ""),
             "w": ("int", 40), "h": ("int", 40)}
    power = {"image": ("asset", ""), "hold_ms": ("int", 1500),
             "w": ("int", 40), "h": ("int", 40)}

    def key(self, widget, snapshot, now):
        # Renew the hit region only for live, visible draws. No I/O on this path.
        ctl = bridge.bind() if getattr(self, "live", False) else None
        if ctl and getattr(self, "controller", None) is ctl:
            cached = self.targets.get(widget["id"])
            if cached and cached[0] == widget:
                ctl.register(*cached[1:])
        return (ctl, touch.states.get(self.action, False), ctl.pressed if ctl else None)

    def draw(self, widget, ctx, snapshot, now):
        action = self.action
        w, h = (max(1, min(2048, int(widget[k]))) for k in ("w", "h"))
        delay = max(1000, min(5000, int(widget.get("hold_ms", 1500)))) if action in touch.POWER else 0
        target = touch.Target(action, widget["id"], widget["x"], widget["y"], w, h, delay)
        state = touch.states.get(action, False)
        muted = bool(state)
        image = asset(ctx, widget.get("muted_image")) if muted else None
        slash = muted and image is None
        if image is None:
            image = asset(ctx, widget.get("enabled_image") or widget.get("image"))
        if image is None:
            image = icon(action, muted)
        image = image.resize((w, h), Image.Resampling.LANCZOS)
        d = ImageDraw.Draw(image)
        if slash:
            line = (w//5, h//5, 4*w//5, 4*h//5)
            d.line(line, "#73354c", max(3, w//8))
            d.line(line, "#ffd1dc", max(1, w//15))
        if state is None:
            d.ellipse((w*.7, h*.7, w*.97, h*.97), fill="#ffbe51")
        self.live = not ctx.preview and ctx.size == (960, 360)
        ctl = bridge.bind() if self.live else None
        if ctl:
            if ctl.pressed == target:
                d.rectangle((0, 0, w-1, h-1), outline="white", width=max(1, w//14))
            if getattr(self, "controller", None) is not ctl:
                self.controller, self.targets = ctl, {}
            self.targets[target.identity] = (dict(widget), target, image)
            ctl.register(target, image)
        return image


class Microphone(Button):
    action, type, spec = "microphone", "myth.microphone", Button.audio
    label = {"zh": "触摸 · 麦克风", "en": "Touch · Microphone"}
    presets = [{"label": label, "widget": {}}]


class Speaker(Button):
    action, type, spec = "speaker", "myth.speaker", Button.audio
    label = {"zh": "触摸 · 扬声器", "en": "Touch · Speaker"}
    presets = [{"label": label, "widget": {}}]


class Shutdown(Button):
    action, type, spec = "shutdown", "myth.shutdown", Button.power
    label = {"zh": "触摸 · 关机", "en": "Touch · Shut down"}
    presets = [{"label": label, "widget": {}}]


class Restart(Button):
    action, type, spec = "restart", "myth.restart", Button.power
    label = {"zh": "触摸 · 重启", "en": "Touch · Restart"}
    presets = [{"label": label, "widget": {}}]
