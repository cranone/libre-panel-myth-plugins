"""
Loaded only in a temporary copy of the plugin via tests/host.py.
Use the bundled Pillow and plugin API without touching USB or changing volume.
"""
from .buttons import Speaker
from . import touch, actions, digitizer
from PIL import Image
from types import SimpleNamespace
from pathlib import Path
import os

context = SimpleNamespace(connected=True, current_frame=lambda: frame)
ctl = touch.Controller(context)
touch.active = ctl
try:
    button = Speaker()
    widget = dict(id="speaker", x=826, y=227, w=40, h=40)
    ctx = SimpleNamespace(preview=True, size=(960, 360))
    button.draw(widget, ctx, None, 0)
    assert not ctl.targets
    ctx.preview = False
    normal = button.draw(widget, ctx, None, 0)
    frame = Image.new("RGB", ctx.size)
    assert ctl.hit((849, 249)) is None
    frame.paste(normal, (826, 227), normal)
    target = ctl.hit((849, 249))
    assert target and target.action == "speaker"
    ctl.pressed = target
    highlighted = button.draw(widget, ctx, None, 0)
    assert ctl.hit((849, 249)) == target
    frame.paste(highlighted, (826, 227), highlighted)
    ctl.pressed = None
    button.draw(widget, ctx, None, 0)
    assert ctl.hit((849, 249)) == target
    touch.states["speaker"] = True
    muted = button.draw(widget, ctx, None, 0)
    assert normal.tobytes() != muted.tobytes()
    frame.paste(muted, (826, 227), muted)
    assert ctl.hit((849, 249)) == target
    context.connected = False
    assert ctl.hit((849, 249)) is None
    Path(os.environ["MYTH_SIM_DIR"], "widget-ok").touch()
finally:
    touch.states.clear()
    ctl.close()
