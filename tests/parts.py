"""Check each ZIP and both scan orders with the portable host. No HID or USB I/O."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from host import ask, root

# Inject only into temporary copies. Exercise the real registry and simulated sessions.
HOOK = """
import sys
import os
_original_show = C03.show
def check_show(self, frame, region=None):
    _original_show(self, frame, region)
    bridge = next(m for name, m in sys.modules.copy().items()
                  if name.endswith("myth_touch.bridge"))
    bridge.touch.Controller.launch = lambda *args: None
    bridge._retry = 0
    previous = bridge.touch.active
    controller = bridge.bind()
    assert controller and controller.context is self.get_context()
    assert controller.context.current_frame() is frame
    if previous:
        assert not previous.online() and previous.context.current_frame() is None
        assert previous is not controller
    with open(Path(os.environ["MYTH_SIM_DIR"]) / "bound", "a") as f:
        f.write("ok\\n")
C03.show = check_show
"""


def check(app, order):
    with tempfile.TemporaryDirectory() as d:
        home = Path(d)
        plugins = home / "plugins"
        for i, part in enumerate(order):
            with zipfile.ZipFile(root / f"dist/myth-{part}.zip") as z:
                z.extractall(plugins)
            folder = (plugins / f"myth-{part}").rename(plugins / f"{i}-myth-{part}")
            if part == "libusb0":
                pkg = folder / "myth_libusb0"
                shutil.copy(root / "native/target/debug/myth_usb.dll", pkg)
                if len(order) == 2:
                    path = pkg / "display.py"
                    code = path.read_text().replace('not hasattr(native.library(), "myth_simulation")', 'True')
                    path.write_text(code + HOOK, encoding="utf-8")
        env = dict(os.environ, LIBRE_PANEL_HOME=d, MYTH_SIM_DIR=d)
        p = subprocess.Popen([app / "plugin-host/libre-panel-plugins.exe", "--folder", plugins],
                             env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        try:
            ask(p, "hello")
            parts = ask(p, "check")["parts"]
            expected = set()
            if "libusb0" in order:
                expected.update(["myth.c03", "myth.a08"])
            if "touch" in order:
                expected.update(["myth.microphone", "myth.speaker", "myth.restart", "myth.shutdown"])
            assert len(parts) == len(expected) and {x["name"] for x in parts if not x.get("error")} == expected, parts
            if len(order) == 2:
                for _ in range(2):
                    ident = ask(p, "display.open", driver="myth.c03")["display"]
                    ask(p, "display.show", bytes(960*360*3), display=ident, size=[960, 360], mode="RGB")
                    ask(p, "display.close", display=ident)
                assert (home / "bound").read_text().splitlines() == ["ok", "ok"]
            print("PASS", order)
        finally:
            p.stdin.close()
            p.wait(10)


if __name__ == "__main__":
    for order in [("libusb0",), ("touch",), ("libusb0", "touch"), ("touch", "libusb0")]:
        check(Path(sys.argv[1]), order)
