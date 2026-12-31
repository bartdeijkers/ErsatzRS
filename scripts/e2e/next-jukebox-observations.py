#!/usr/bin/env python3
"""Qualify the private Next jukebox observation contract with actual FFmpeg output."""

import argparse
from datetime import datetime, timedelta, timezone
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import time


def exercise(worker, ffmpeg):
    describe = json.loads(subprocess.check_output([worker, "describe"]))
    contract = describe["contract"]
    sidecar = contract["output_files"]["jukebox_observations_v1"]
    assert sidecar == "jukebox-v1/observations.json"
    with tempfile.TemporaryDirectory(prefix="next-jukebox-") as directory:
        root = Path(directory)
        playout, output = root / "playout", root / "output"
        playout.mkdir()
        output.mkdir()
        clip = root / "request.mp4"
        subprocess.run([ffmpeg, "-nostdin", "-v", "error", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=30",
                        "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000", "-t", "20",
                        "-c:v", "libx264", "-threads", "2", "-preset", "ultrafast", "-c:a", "aac", str(clip)], check=True)
        config = {"version": contract["channel_config_schema"]["uri"], "playout": {"folder": str(playout)},
                  "ffmpeg": {"ffmpeg_path": str(ffmpeg), "ffprobe_path": str(ffmpeg.with_name("ffprobe" + ffmpeg.suffix))},
                  "normalization": {"audio": {"format": "aac"},
                                    "video": {"format": "h264", "bit_depth": 8, "width": 320, "height": 180}}}
        conf = root / "channel.json"
        conf.write_text(json.dumps(config))
        start = datetime.now(timezone.utc).replace(microsecond=0) - timedelta(seconds=1)
        middle, end = start + timedelta(seconds=16), start + timedelta(seconds=43)
        def item(key, begin, finish, path):
            return {"id": key, "start": begin.isoformat(timespec="milliseconds"), "finish": finish.isoformat(timespec="milliseconds"),
                    "source": {"source_type": "local", "path": str(path)}}
        (playout / f"{int(start.timestamp()) * 1000}_{int(end.timestamp()) * 1000}.json").write_text(json.dumps({
            "version": contract["playout_schema"]["uri"],
            "items": [item("jukebox-v1-1-11", start, middle, clip), item("jukebox-v1-2-22", middle, end, root / "missing.mp4")]}))
        with (root / "worker.log").open("wb") as log:
            proc = subprocess.Popen([worker, "run", conf, "--output-folder", output, "--number", "1"], stdout=log, stderr=log)
            try:
                deadline = time.monotonic() + 75
                seen = {}
                while time.monotonic() < deadline and proc.poll() is None:
                    time.sleep(0.25)
                    if not (output / sidecar).is_file():
                        continue
                    seen = json.loads((output / sidecar).read_bytes())
                    assert all(s["claim"] == {"request": 1, "item": 11} for s in seen["segments"].values())
                    terminal = [(name, s) for name, s in seen["segments"].items() if s["terminal"]]
                    if terminal and seen["failures"].get("2") == {"request": 2, "item": 22}:
                        assert len(terminal) == 1 and len(seen["segments"]) > 1
                        assert set(seen["failures"]) == {"2"}
                        for name, segment in seen["segments"].items():
                            assert hashlib.sha256((output / name).read_bytes()).digest() == bytes(segment["digest"])
                        # Wait for actual fallback transport to be published without attribution.
                        playlist = output / contract["output_files"]["playlist"]
                        advertised = [line for line in playlist.read_text().splitlines() if line.endswith(".ts")]
                        last = terminal[0][0]
                        if last not in advertised:
                            continue
                        end_index = advertised.index(last) + 1
                        # An earlier missing receipt is never evidence of fallback.
                        assert set(advertised[:end_index]) == set(seen["segments"])
                        after = advertised[end_index:]
                        if after and (output / after[0]).stat().st_size > 188:
                            print("Confirmed requested terminal media, failed second request, and separate fallback transport.")
                            return
                diagnostic = (root / "worker.log").read_text(errors="replace")[-1536:].replace(str(root), "<fixture>")
                raise RuntimeError(f"{diagnostic}\nWorker exit {proc.poll()}, received {len(seen.get('segments', {}))} segment records, "
                                   f"terminal {sum(s['terminal'] for s in seen.get('segments', {}).values())}, failures {list(seen.get('failures', {}))}")
            finally:
                proc.terminate()
                try:
                    proc.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--worker", type=Path, required=True)
    parser.add_argument("--ffmpeg", type=Path, required=True)
    args = parser.parse_args()
    exercise(args.worker.resolve(), args.ffmpeg.resolve())
