"""Exercise HDR benchmark telemetry guards without requiring a GPU."""

from datetime import datetime, timedelta
from io import BytesIO
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import MagicMock, patch

BENCH = runpy.run_path(str(Path(__file__).with_name("nvenc-hdr.py")))
START = datetime(2026, 1, 1, 12, 0)
TICKS = range(0, 4000, 200)


def load(ticks, value="42"):
    samples = BytesIO()
    for tick in ticks:
        stamp = START + timedelta(milliseconds=tick)
        samples.write(f"{stamp:%Y/%m/%d %H:%M:%S.%f}, {value}\n".encode())
    return BENCH["gpu_load"](samples, START.timestamp(), 4)


class Telemetry(unittest.TestCase):
    def test_requires_full_run_coverage(self):
        self.assertEqual(load(TICKS), (42, 20))
        for ticks in [[], [0], TICKS[4:], TICKS[:-4], TICKS[::2],
                      [t for t in TICKS if not 1000 <= t < 1600], range(0, 4000, 100)]:
            with self.subTest(ticks=ticks), self.assertRaises(RuntimeError):
                load(ticks)

    def test_rejects_bad_readings(self):
        for value in ["N/A", "101", "-1", "driver error"]:
            with self.subTest(value=value), self.assertRaises(RuntimeError):
                load(TICKS, value)

    def test_early_monitor_exit_stops_encoder(self):
        monitor, encoder = MagicMock(), MagicMock()
        monitor.__enter__.return_value = monitor
        encoder.__enter__.return_value = encoder
        monitor.poll.return_value = 0
        encoder.poll.return_value = None
        with tempfile.TemporaryDirectory() as work, patch(
            "subprocess.Popen", side_effect=[monitor, encoder]
        ):
            with self.assertRaisesRegex(RuntimeError, "GPU monitor exited"):
                BENCH["measure"]("source", Path(work) / "out.ts", "graph", "device")
        encoder.kill.assert_called_once()


if __name__ == "__main__":
    unittest.main()
