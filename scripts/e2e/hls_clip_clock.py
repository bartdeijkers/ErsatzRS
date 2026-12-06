#!/usr/bin/env python3
"""Check published MPEG-TS packet clocks across fractional, mixed-frame-rate clips."""
import argparse
from contextlib import closing
import datetime as dt
import json
import os
from pathlib import Path
import re
import shutil
import socket
import sqlite3
import subprocess
import tempfile
import time
from urllib.parse import urlsplit

import jukebox
import jukebox_clip_change as fixture


def run(server, ffmpeg, site, root):
    db = root / "gate.db"
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    env = dict(os.environ, LEPTOS_SITE_ADDR=f"127.0.0.1:{port}", LEPTOS_SITE_ROOT=str(site),
               DATABASE_URL=f"sqlite:{db}", ErsatzRS_DATABASE__URL=f"sqlite:{db}",
               ERSATZRS_DATABASE__URL=f"sqlite:{db}", ERSATZRS_DISABLE_HDHR_DISCOVERY="1",
               ERSATZRS_APP_DATA_DIR=str(root / "data"), ERSATZRS_APP_STATE_DIR=str(root / "state"),
               ErsatzRS_FFMPEG__PATH=str(ffmpeg),
               ErsatzRS_FFPROBE__PATH=str(ffmpeg.with_name("ffprobe" + ffmpeg.suffix)),
               TMPDIR=str(root), TZ="UTC", TOKIO_WORKER_THREADS="2")
    env.pop("ERSATZRS_STREAMING_ADDR", None)
    with jukebox.host(server, env, root, port):
        pass
    specs = [("red", "48000/1001"), ("blue", "24000/1001"), ("green", "30000/1001")]
    clips = []
    for i, (color, rate) in enumerate(specs):
        path = root / f"{color}.mp4"
        subprocess.run([ffmpeg, "-nostdin", "-v", "error", "-f", "lavfi", "-i",
                        f"color={color}:s=320x180:r={rate}", "-f", "lavfi", "-i",
                        "sine=frequency=440:sample_rate=48000", "-t", "16", "-c:v",
                        "libx264", "-threads", "1", "-preset", "ultrafast", "-c:a", "aac",
                        "-ac", "2", path], check=True)
        clips.append((11 + i, color, 12, path))
    start = dt.datetime.now(dt.timezone.utc).replace(microsecond=0) - dt.timedelta(seconds=3)
    fixture.seed(db, clips, start, "hls")
    with closing(sqlite3.connect(db)) as conn, conn:
        for i, (_, rate) in enumerate(specs):
            conn.execute("UPDATE MediaVersion SET RFrameRate=?,Duration=? WHERE Id=?",
                         (rate, "00:00:12.021000", 11 + i))
        conn.execute("UPDATE FFmpegProfile SET AudioFormat=2,NormalizeFramerate=0,VideoPreset='ultrafast'")
        conn.execute("DELETE FROM ConfigElement WHERE Key='maintenance.loop.playout.last_run'")

    probe = ffmpeg.with_name("ffprobe" + ffmpeg.suffix)
    seen = set()
    last = {}
    rates = []
    packets = 0
    with jukebox.host(server, env, root, port):
        def on_air():
            with closing(sqlite3.connect(db)) as conn:
                return conn.execute(
                    "SELECT 1 FROM PlayoutItem WHERE Start<=datetime('now') AND Finish>datetime('now')"
                ).fetchone()
        jukebox.wait_for(on_air, 30, "the current synthetic programme")
        jukebox.request(port, "GET", "/iptv/channel/1.m3u8?mode=segmenter", media=True)
        deadline = time.monotonic() + 100
        while time.monotonic() < deadline:
            playlist = jukebox.request(port, "GET", "/iptv/session/1/hls.m3u8", media=True).decode()
            for uri in playlist.splitlines():
                if not uri or uri.startswith("#") or uri in seen:
                    continue
                path = urlsplit(uri).path
                name = path.rsplit("/", 1)[-1]
                assert re.fullmatch(r"live\d+\.ts", name), name
                if not path.startswith("/"):
                    path = "/iptv/session/1/" + path
                media = jukebox.request(port, "GET", path, media=True)
                ts = root / "received.ts"
                ts.write_bytes(media)
                rows = json.loads(subprocess.check_output([
                    probe, "-v", "error", "-show_entries", "packet=codec_type,dts,duration",
                    "-of", "json", ts]))["packets"]
                frame = next(int(p["duration"]) for p in rows if p["codec_type"] == "video")
                if not rates or abs(frame - rates[-1]) > 5:
                    rates.append(frame)
                for p in rows:
                    k = p["codec_type"]
                    if k not in ("audio", "video"):
                        continue
                    stamp = int(p["dts"])
                    if k in last:
                        delta = stamp - last[k][0]
                        assert delta > 0 and delta + 1 >= last[k][1], (name, k, last[k], stamp, delta)
                        assert delta <= 4 * max(last[k][1], int(p["duration"])), (name, k, delta)
                    last[k] = (stamp, int(p["duration"]))
                    packets += 1
                seen.add(uri)
            if len(set(rates)) >= 3 and len(rates) >= 5 and len(seen) >= 13:
                assert set(last) == {"audio", "video"}
                print(json.dumps(dict(segments=len(seen), packets=packets,
                                      frame_durations_90k=rates, monotonic=True)), flush=True)
                return
            time.sleep(.25)
    raise AssertionError(f"Missing mixed-rate transitions: {len(seen)} segments, rates {rates}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("server", "ffmpeg", "site"):
        parser.add_argument("--" + arg, required=True, type=Path)
    args = parser.parse_args()
    work = Path(tempfile.mkdtemp(prefix="ersatzrs-hls-clock-"))
    try:
        run(args.server.resolve(), args.ffmpeg.resolve(), args.site.resolve(), work)
    finally:
        # Windows can keep a clip open while the final encoder drains after Ctrl+C.
        deadline = time.monotonic() + 30
        while True:
            try:
                shutil.rmtree(work)
                break
            except PermissionError as error:
                if getattr(error, "winerror", None) != 32 or time.monotonic() >= deadline:
                    raise
                time.sleep(.25)
