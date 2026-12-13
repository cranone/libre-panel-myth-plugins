"""Portable plugin-host smoke test. Simulation unless --hardware is explicit."""
import argparse
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile
import time
import zipfile

root = Path(__file__).resolve().parents[1]


def ask(p, op, blob=b"", **kw):
    body = json.dumps(dict(id=1, op=op, blob=len(blob), **kw)).encode()
    p.stdin.write(struct.pack("<I", len(body)) + body + blob)
    p.stdin.flush()
    while True:
        n, = struct.unpack("<I", p.stdout.read(4))
        msg = json.loads(p.stdout.read(n))
        p.stdout.read(msg.get("blob", 0))
        if msg.get("id") == 1:
            if msg.get("error"):
                raise RuntimeError(msg["error"])
            return msg


def test(p, home, hardware):
    parts = ask(p, "check")["parts"]
    print(parts)
    assert {x["name"] for x in parts if not x.get("error")} >= {"myth.a08", "myth.c03"}
    if not hardware:
        assert {x["name"] for x in parts if x["kind"] == "widgets" and not x.get("error")} == {
            "myth.microphone", "myth.speaker", "myth.shutdown", "myth.restart"}
        assert (home/"widget-ok").exists()
    displays = []
    for name, w, h in [("a08", 320, 240), ("c03", 960, 360)]:
        opened = ask(p, "display.open", driver="myth." + name)
        ident = opened["display"]
        displays.append(dict(display=ident, size=[w, h], mode="RGB"))
        print(opened)
    for args in displays:
        w, h = args["size"]
        bad = ask(p, "display.show", bytes(3), display=args["display"], size=[1, 1], mode="RGB")
        assert bad.get("skipped")
        if hardware:
            def pixel(x, y):
                dx = abs(x - w // 2)
                if h//8 <= y < h//3 and dx <= y-h//8 or h//3 <= y < h*2//3 and dx < h//16:
                    return b"\xff\xff\xff"
                return [b"\xb0\x10\x10", b"\x10\xa0\x10", b"\x10\x10\xb0"][x*3//w]
            data = b"".join(pixel(x, y) for y in range(h) for x in range(w))
        else:
            data = bytes([255, 0, 0]) * (w*h)
        assert "skipped" not in ask(p, "display.show", data, **args)
    time.sleep(1.3)
    for args in displays:
        msg = ask(p, "display.show", bytes(12), at=[0, 0], piece=[2, 2],
                  regions=[[0, 0, 2, 2]], **args)
        print(msg)
        assert msg["counters"]["bytes"] > 0
    time.sleep(0.4)
    if not hardware:
        assert (home/"MCVKA08").read_bytes()[8:16] == bytes([128,16,128,16,90,82,240,82])
        assert len((home/"MCVKC03").read_bytes()) == 691216
        for args in displays:
            ask(p, "display.brightness", display=args["display"], percent=0)
    else:
        time.sleep(12)
    for args in displays:
        ask(p, "display.close", display=args["display"])
    if not hardware:
        for filename in ["MCVKA08", "MCVKC03"]:
            raster = (home/filename).read_bytes()[8:-8]
            assert raster == bytes([128,16,128,16]) * (len(raster)//4)
    print("PASS host")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("app", type=Path)
    parser.add_argument("--hardware", action="store_true")
    parser.add_argument("--cli", action="store_true")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as d:
        home = Path(d)
        env = dict(os.environ, LIBRE_PANEL_HOME=d, MYTH_SIM_DIR=d)
        with zipfile.ZipFile(root/"dist/myth-bundle.zip") as z:
            z.extractall(home/"plugins")
        if not args.hardware:
            import ctypes
            sim = root/"native/target/debug/myth_usb.dll"
            assert ctypes.CDLL(str(sim)).myth_simulation() == 1
            shutil.copy(root/"native/target/debug/myth_usb.dll",
                        home/"plugins/myth-libusb0/myth_libusb0")
            if not args.cli:
                pkg = home/"plugins/myth-touch/myth_touch"
                shutil.copy(root/"tests/widget_smoke.py", pkg)
                with (pkg/"buttons.py").open("a", encoding="utf-8") as entry:
                    entry.write("\nfrom . import widget_smoke\n")
        if args.cli:
            config = (root/"examples/panels.toml").read_text(encoding="utf-8-sig")
            shutil.copytree(root/"examples/themes",home/"themes")
            # run --once renders the primary panel only.
            primary, secondary = config.split("[[panels]]")
            for model, text in [("MCVKA08", primary), ("MCVKC03", secondary.replace("driver =", "[device]\ndriver ="))]:
                (home/"config.toml").write_text(text,encoding="utf-8")
                result = subprocess.run([args.app/"libre-panel.exe","run","--once"],env=env,
                                        timeout=15,cwd=d,capture_output=True)
                time.sleep(1)
                print((result.stdout+result.stderr)[:700].decode(errors="replace"))
                assert result.returncode == 0
                if not args.hardware:
                    assert (home/model).exists()
                print("PASS",model)
            return
        p = subprocess.Popen([args.app/"plugin-host/libre-panel-plugins.exe","--folder",home/"plugins"],
                             env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        try:
            ask(p, "hello")
            test(p,home,args.hardware)
        finally:
            p.stdin.close()
            p.wait(10)


if __name__ == "__main__":
    main()
