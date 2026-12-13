"""Resolve only when a real widget is drawn. Registry lookup never opens USB."""
import logging
from pathlib import Path
import tomllib
from time import monotonic

from . import touch

DRIVER = "myth.c03"
_retry = 0.0


def enabled():
    try:
        path = Path(__file__).resolve().parents[1] / "settings.toml"
        return tomllib.loads(path.read_text(encoding="utf-8-sig"))[DRIVER]["touch"] is True
    except (OSError, ValueError, TypeError, KeyError):
        return False


def resolve():
    from libre_panel.plugins.loader import registry
    driver = registry().get("devices", DRIVER)
    if getattr(driver, "context_api", None) == 1:
        ctx = driver.get_context()
        if (ctx is not None and ctx.connected and ctx.device_id == DRIVER
                and ctx.size == (960, 360)):
            return ctx
    return None


def bind():
    global _retry
    ctl = touch.active
    if ctl is not None:
        if ctl.online():
            return ctl
        ctl.close()
    now = monotonic()
    if now < _retry:
        return None
    _retry = now + 1
    try:
        ctx = resolve() if enabled() else None
        if ctx is not None:
            return touch.start(ctx)
    except Exception:
        logging.getLogger(__name__).exception("Touch binding unavailable")
    return None
