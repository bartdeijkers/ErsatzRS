#!/usr/bin/env python3
"""Exercise the installed jukebox add-on using an isolated host, admin UI and two viewer sessions."""

import argparse
import datetime as dt
import json
import os
from pathlib import Path
import socket
import sqlite3
import subprocess
import tempfile
import uuid

import jukebox


def seed_authoring_policy(conn):
    fixture = (Path(__file__).resolve().parents[2] / "crates/ersatzrs-web/tests/fixtures"
               / "teletext-output-policy-v1.json")
    policy = json.loads(fixture.read_text(encoding="utf-8"))
    del policy["source"], policy["recovery_timeout_ms"]
    policy.update(
        version=2,
        operation_timeout_ms=30_000,
        preview=dict(max_pages=16, max_model_records=32_768, max_pixels=168_000,
                     max_diagnostics=1_400, max_work=50_000_000),
        guide_limits=dict(max_records=1_000, max_source_bytes=1_048_576,
                          max_model_nodes=10_000, max_model_bytes=16_777_216,
                          max_digest_fields=100_000, max_digest_bytes=16_777_216),
    )
    conn.executemany('REPLACE INTO "ConfigElement" ("Key", "Value") VALUES (?, ?)', [
        ("teletext.authoring.policy", json.dumps(policy)),
        ("teletext.work.max_concurrent", "1"),
    ])


def seed_channels(db, clip):
    start = dt.datetime.now(dt.timezone.utc).replace(second=0, microsecond=0) + dt.timedelta(minutes=15)
    jukebox.seed(db, clip, start, 12)
    with sqlite3.connect(db) as conn:
        conn.execute("PRAGMA foreign_keys=ON")
        seed_authoring_policy(conn)
        # The playback-only seed uses a one-minute block. Editor durations use five-minute increments.
        conn.execute("UPDATE Block SET Minutes=5 WHERE Id=10")
        # Start two otherwise identical Block channels without depending on optional channel fields.
        fields = [r[1] for r in conn.execute('PRAGMA table_info("Channel")')
                  if r[1] not in {"Id", "UniqueId", "Number", "SortNumber", "Name"}]
        shared = ",".join(f'"{name}"' for name in fields)
        conn.execute(f'INSERT INTO Channel (Id,UniqueId,Number,SortNumber,Name,{shared}) '
                     f'SELECT 2,?,\'2\',2,\'Second jukebox\',{shared} FROM Channel WHERE Id=1',
                     (str(uuid.uuid4()),))
        conn.execute("INSERT INTO Playout (Id,ChannelId,ScheduleKind,Seed) VALUES (20,2,2,2)")
        conn.execute('INSERT INTO PlayoutTemplate '
                     '(PlayoutId,TemplateId,DateUpdated,"Index",DaysOfWeek,DaysOfMonth,MonthsOfYear,'
                     'LimitToDateRange,StartMonth,StartDay,EndMonth,EndDay) '
                     'SELECT 20,TemplateId,DateUpdated,"Index",DaysOfWeek,DaysOfMonth,MonthsOfYear,'
                     'LimitToDateRange,StartMonth,StartDay,EndMonth,EndDay FROM PlayoutTemplate WHERE PlayoutId=10')
        # A second video joins the collection later to force a new published edition.
        conn.execute("INSERT INTO MediaItem (Id,LibraryPathId,State) VALUES (12,10,0)")
        conn.execute("INSERT INTO MusicVideo (Id,ArtistId) VALUES (12,10)")
        conn.execute("INSERT INTO MusicVideoMetadata (MusicVideoId,Title,DateAdded,DateUpdated,MetadataKind) "
                     "VALUES (12,'Second clip','2026-01-01','2026-01-01',0)")
        conn.execute("INSERT INTO MediaVersion (Id,MusicVideoId,DateAdded,DateUpdated,Duration,Width,Height,"
                     "RFrameRate,VideoScanKind) SELECT 12,12,DateAdded,DateUpdated,Duration,Width,Height,"
                     "RFrameRate,VideoScanKind FROM MediaVersion WHERE Id=11")
        conn.execute("INSERT INTO Collection (Id,Name,UseCustomPlaybackOrder) VALUES (20,'Evening requests',0)")
        conn.execute("INSERT INTO CollectionItem (CollectionId,MediaItemId) VALUES (20,12)")
        sibling = clip.with_name('second.mp4')
        os.link(clip, sibling)
        conn.execute("INSERT INTO MediaFile (MediaVersionId,Path,PathHash) VALUES (12,?,'second-fixture')",
                     (str(sibling),))


def exercise(server, site, ffmpeg, bundle, root):
    with socket.socket() as sock, socket.socket() as public:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
        public.bind(("127.0.0.1", 0))
        public_port = public.getsockname()[1]
    state = root / 'state'
    state.mkdir(mode=0o700)
    db = root / 'gate.db'
    env = dict(os.environ, DATABASE_URL=f"sqlite:{db}", ErsatzRS_DATABASE__URL=f"sqlite:{db}",
               ERSATZRS_DATABASE__URL=f"sqlite:{db}", ERSATZRS_APP_STATE_DIR=str(state),
               ERSATZRS_APP_DATA_DIR=str(root / 'data'), LEPTOS_SITE_ADDR=f"127.0.0.1:{port}",
               LEPTOS_SITE_ROOT=str(site), ERSATZRS_DISABLE_HDHR_DISCOVERY="1",
               CARGO_MANIFEST_DIR=str(Path(__file__).resolve().parents[2] / "crates/ersatzrs-web"),
               ErsatzRS_FFMPEG__PATH=str(ffmpeg), ErsatzRS_FFPROBE__PATH=str(ffmpeg.with_name("ffprobe"+ffmpeg.suffix)),
               TMPDIR=str(root), TZ="UTC", RUST_LOG="warn")
    env["ERSATZRS_STREAMING_ADDR"] = f"127.0.0.1:{public_port}"
    clip = root / 'first.mp4'
    subprocess.run([ffmpeg, "-nostdin", "-v", "error", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=30",
                    "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000", "-t", "12",
                    "-c:v", "libx264", "-threads", "2", "-preset", "ultrafast", "-c:a", "aac", str(clip)],
                   check=True, env=env)
    with jukebox.host(server, env, root, port):
        seed_channels(db, clip)
        subprocess.run(["node", str(Path(__file__).with_suffix('.cjs')), f'http://127.0.0.1:{port}',
                        f'http://127.0.0.1:{public_port}', str(bundle), str(db)], check=True, env=env, timeout=180)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--server', type=Path, required=True, help='candidate host binary')
    parser.add_argument('--site', type=Path, required=True, help='matched Leptos site directory')
    parser.add_argument('--ffmpeg', type=Path, required=True, help='FFmpeg 9 executable')
    parser.add_argument('--bundle', type=Path, required=True, help='repository ZIP with both jukebox add-ons')
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='ersatzrs-jukebox-viewer-') as tmp:
        exercise(args.server.resolve(), args.site.resolve(), args.ffmpeg.resolve(), args.bundle.resolve(), Path(tmp))
