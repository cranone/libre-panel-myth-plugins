"""Synthetic touch tests. No HID or Windows action is invoked."""
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "plugins/myth-touch"))
from types import SimpleNamespace
from myth_touch import touch


class TouchTest(unittest.TestCase):
    def setUp(self):
        self.g = touch.Gesture()
        self.audio = touch.Target("speaker", "a", 826, 227, 40, 40, 0)
        self.power = touch.Target("shutdown", "p", 658, 227, 40, 40, 1500)

    def hit(self, pos):
        return next((t for t in (self.audio, self.power) if t.contains(pos)), None)

    def send(self, points, time):
        return self.g.feed(points, self.hit, time)

    def test_axes_and_ranges(self):
        self.assertEqual(touch.canvas(4096, 0), (0, 0))
        self.assertEqual(touch.canvas(0, 4096), (959, 359))
        self.assertEqual(touch.canvas(2048, 2048), (480, 180))
        self.assertIsNone(touch.canvas(5000, 1))

    def test_tap_once(self):
        for t in (0, .01, .02):
            self.assertIsNone(self.send([(0, 1280, 3610)], t))
        self.assertEqual(self.send([], .06), self.audio)
        self.assertIsNone(self.send([], .07))
        self.send([(0, 1280, 3610)], .1)
        self.assertIsNone(self.send([], .2))

    def test_power_hold(self):
        for start, seconds, expected in ((0, .8, None), (1, 1.7, self.power), (4, 10, None)):
            self.send([(1, 1280, 2900)], start)
            self.assertEqual(self.send([], start+seconds), expected)

    def test_drag_multitouch_and_layout_change_cancel(self):
        first = [(0, 1280, 3610)]
        for stray in ([(0, 900, 3510)], first+[(1, 1280, 2900)], [(1, 1280, 3610)]):
            self.send(first, 0)
            self.send(stray, .05)
            self.send(first, .1)
            self.assertIsNone(self.send([], .2))
        self.send(first, 1)
        self.assertIsNone(self.g.feed([], lambda _: None, 1.1))

    def test_expiry_hidden_and_overlapping_widgets(self):
        ctl = touch.Controller(SimpleNamespace(connected=True, current_frame=lambda: None))
        ctl.register(self.audio, object())
        with patch.object(touch, "visible", return_value=False):
            self.assertIsNone(ctl.hit((840, 240)))
        with patch.object(touch, "visible", return_value=True):
            self.assertEqual(ctl.hit((840, 240)), self.audio)
            with patch.object(touch, "monotonic", return_value=ctl.last_draw + 3):
                self.assertIsNone(ctl.hit((840, 240)))
            ctl.register(touch.Target("microphone", "b", 825, 225, 40, 40, 0), object())
            self.assertIsNone(ctl.hit((840, 240)))
        ctl.close()

    def test_cancelled_power_never_runs_a_command(self):
        from myth_touch import actions
        with patch.object(actions.user, "MessageBoxW", return_value=7), patch("subprocess.run") as run:
            actions.confirm_power("shutdown", lambda: True)
            run.assert_not_called()
        with patch.object(actions.user, "MessageBoxW", return_value=6), patch("subprocess.run") as run:
            actions.confirm_power("restart", lambda: False)
            run.assert_not_called()
