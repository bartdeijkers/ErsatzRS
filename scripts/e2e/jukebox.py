#!/usr/bin/env python3
"""Prove jukebox submission, host restart, Block scheduling, and playback on loopback."""

import argparse
import contextlib
import datetime as dt
import http.client
import json
import os
import re
import runpy
from pathlib import Path
import secrets
import socket
import sqlite3
import subprocess
import tempfile
import time
from urllib.parse import urlsplit


def request(port, method, path, headers=None, data=None, media=False):
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=30)
    try:
        body = json.dumps(data) if data is not None else None
        conn.request(method, path, body, {"Content-Type": "application/json", **(headers or {})})
        response = conn.getresponse()
        payload = response.read()
        if response.status != 200:
            raise RuntimeError(f"{method} {path} returned {response.status}")
        return payload if media else json.loads(payload)
    finally:
        conn.close()


def wait_for(check, seconds, description):
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        result = check()
        if result:
            return result
        time.sleep(0.3)
    raise RuntimeError(f"timed out waiting for {description}")


def ledger_diagnostics(root):
    db = root / "gate.db"
    logfile = root / "server.log"
    if logfile.is_file():
        log = logfile.read_text(errors="replace").lower()
        signatures = ("ffmpeg runtime acquisition failed", "explicit ffmpeg", "explicit runtime",
                      "next runtime acquisition failed", "next runtime configuration failed",
                      "failed to bind", "panicked at", "checksum", "http 404", "http 403")
        print("Startup diagnostics:", ", ".join(item for item in signatures if item in log) or "none", flush=True)
        for signature in ("tracking linked hls producer", "jukebox hls producer ended before", "hls process failed",
                          "hls process exited", "no active playout item", "failed to load active"):
            matching = [line for line in log.splitlines() if signature in line]
            if matching:
                facts = re.findall(r"(?:duration_ms|produced_ms|needed_ms|item|terminal)=(?:[0-9]+|true|false)", matching[-1])
                print(f"{signature}: {len(matching)} occurrences, {' '.join(facts)}", flush=True)
    if not db.is_file():
        return
    try:
        # Only aggregate fixture facts. Host logs can contain credential headers or paths.
        with sqlite3.connect(f"{db.as_uri()}?mode=ro", uri=True) as conn:
            states = conn.execute("SELECT State, COUNT(*) FROM JukeboxRequest GROUP BY State").fetchall()
            items = conn.execute("SELECT COUNT(*),COUNT(JukeboxRequestId) FROM PlayoutItem").fetchone()
            intents = conn.execute("SELECT COUNT(*) FROM ScanPlayoutRefreshIntent").fetchone()[0]
            print(f"Fixture request states {states}, playout rows and claims {items}, refresh intents {intents}.", flush=True)
    except sqlite3.Error:
        print("Fixture ledger was unavailable.", flush=True)


@contextlib.contextmanager
def host(server, env, root, port):
    with (root / "server.log").open("ab") as log:
        kwargs = {}
        if os.name == "nt":
            info = subprocess.STARTUPINFO()
            info.dwFlags |= subprocess.STARTF_USESHOWWINDOW
            kwargs.update(creationflags=subprocess.CREATE_NEW_CONSOLE, startupinfo=info)
            env = dict(env, TEMP=str(root), TMP=str(root))
        proc = subprocess.Popen([server], env=env, stdout=log, stderr=log, **kwargs)
        def ready():
            if proc.poll() is not None:
                raise RuntimeError(f"fixture host exited with {proc.returncode}")
            try:
                request(port, "GET", "/healthz", media=True)
                return True
            except (OSError, RuntimeError):
                return False
        try:
            wait_for(ready, 120, "fixture host readiness")
            yield
        except Exception:
            ledger_diagnostics(root)
            raise
        finally:
            try:
                if os.name == "nt" and proc.poll() is None:
                    # Use the packaged launcher's Ctrl+C contract so the live
                    # encoder drains and releases the fixture's input file.
                    gate = Path(__file__).resolve().parents[1] / "release" / "qualify-official-addon-host.py"
                    runpy.run_path(str(gate))["graceful_windows"](proc.pid)
                else:
                    proc.terminate()
                proc.wait(timeout=20)
            finally:
                if proc.poll() is None:
                    if os.name == "nt":
                        subprocess.run(["taskkill", "/T", "/F", "/PID", str(proc.pid)],
                                       capture_output=True, timeout=15, check=False)
                    else:
                        proc.kill()
                    proc.wait(timeout=15)


def seed(db, clip, start, duration):
    # This database is created exclusively for this run by the real host.
    with contextlib.closing(sqlite3.connect(db)) as conn, conn:
        conn.execute("PRAGMA foreign_keys=ON")
        conn.execute(Path(__file__).with_name("seed-channel.sql").read_text(encoding="utf-8"), {"number": "1"})
        conn.executescript("""
            INSERT INTO MediaSource (Id) VALUES (10);
            INSERT INTO LocalMediaSource (Id) VALUES (10);
            -- The host starts maintenance alongside HTTP. A NULL Library.LastScan
            -- could make it scan the fixture directory between the two clip inserts.
            INSERT INTO Library (Id,Name,MediaKind,MediaSourceId,LastScan)
                VALUES (10,'Jukebox gate',3,10,datetime('now'));
            INSERT INTO LocalLibrary (Id) VALUES (10);
            INSERT INTO Collection (Id,Name,UseCustomPlaybackOrder) VALUES (10,'Requests',0);
            UPDATE Channel SET StreamingEngine=0, StreamingMode=2, IsEnabled=1 WHERE Id=1;
            UPDATE FFmpegProfile SET HardwareAcceleration=0, VideoPreset='veryfast', VideoTune=NULL
                WHERE Id=(SELECT FFmpegProfileId FROM Channel WHERE Id=1);
        """)
        conn.execute("INSERT INTO LibraryPath (Id,Path,LibraryId,LastScan) VALUES (10,?,10,datetime('now'))",
                     (str(clip.parent),))
        conn.executescript("""
            INSERT INTO MediaItem (Id,LibraryPathId,State) VALUES (10,10,0),(11,10,0);
            INSERT INTO Artist (Id) VALUES (10);
            INSERT INTO MusicVideo (Id,ArtistId) VALUES (11,10);
            INSERT INTO MusicVideoMetadata (MusicVideoId,Title,DateAdded,DateUpdated,MetadataKind)
                VALUES (11,'Request clip','2026-01-01','2026-01-01',0);
            INSERT INTO CollectionItem (CollectionId,MediaItemId) VALUES (10,11);
        """)
        conn.execute("""
            INSERT INTO MediaVersion (Id,MusicVideoId,DateAdded,DateUpdated,Duration,Width,Height,RFrameRate,VideoScanKind)
                VALUES (11,11,'2026-01-01','2026-01-01',?,320,180,'30/1',1)
        """, (f"00:00:{duration:02d}",))
        conn.executescript("""
            INSERT INTO MediaStream ("Index",Codec,MediaStreamKind,Channels,"Default",Forced,MediaVersionId,PixelFormat)
                VALUES (0,'h264',1,0,1,0,11,'yuv420p');
            INSERT INTO MediaStream ("Index",Codec,MediaStreamKind,Language,Channels,"Default",Forced,MediaVersionId)
                VALUES (1,'aac',2,'eng',2,1,0,11);
        """)
        conn.execute("INSERT INTO MediaFile (MediaVersionId,Path,PathHash) VALUES (11,?,'fixture')",(str(clip),))
        conn.executescript("""
            INSERT INTO Playout (Id,ChannelId,ScheduleKind,Seed) VALUES (10,1,2,1);
            INSERT INTO BlockGroup (Id,Name) VALUES (10,'requests');
            INSERT INTO Block (Id,BlockGroupId,Name,DateUpdated,Minutes,StopScheduling)
                VALUES (10,10,'rotation','1001',1,'BeforeDurationEnd');
            INSERT INTO BlockItem (Id,"Index",BlockId,CollectionType,CollectionId,PlaybackOrder,IncludeInProgramGuide)
                VALUES (10,0,10,'Collection',10,'Chronological',1);
            INSERT INTO TemplateGroup (Id,Name) VALUES (10,'requests');
            INSERT INTO Template (Id,TemplateGroupId,Name,DateUpdated) VALUES (10,10,'daily','1001');
            INSERT INTO PlayoutTemplate (PlayoutId,TemplateId,DateUpdated,"Index",DaysOfWeek,DaysOfMonth,MonthsOfYear,
                LimitToDateRange,StartMonth,StartDay,EndMonth,EndDay) VALUES (10,10,'1001',0,'[0,1,2,3,4,5,6]',
                '[1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31]',
                '[1,2,3,4,5,6,7,8,9,10,11,12]',0,1,1,12,31);
        """)
        conn.execute("INSERT INTO TemplateItem (Id,TemplateId,BlockId,StartTime) VALUES (10,10,10,?)",
                     (start.strftime("%H:%M:%S"),))


def consume_channel(port, mode, status, duration):
    if mode == "direct":
        output = request(port, "GET", "/iptv/hls-direct/1.ts", media=True)
        assert len(output) > 188 * 20 and output[0] == 0x47 and output[188] == 0x47
        return len(output)
    master = request(port, "GET", "/iptv/channel/1.m3u8?mode=segmenter", media=True)
    assert b"#EXT-X-STREAM-INF" in master
    seen = set()
    received = 0

    def consume_playlist():
        nonlocal received
        body = request(port, "GET", "/iptv/session/1/hls.m3u8", media=True).decode()
        assert body.startswith("#EXTM3U")
        for uri in body.splitlines():
            if not uri or uri.startswith("#") or uri in seen:
                continue
            url = urlsplit(uri)
            # All requests stay on this fixture's loopback listener.
            path = url.path if url.path.startswith("/") else "/iptv/session/1/" + url.path
            assert path.startswith("/iptv/session/1/") and ".." not in path
            payload = request(port, "GET", path, media=True)
            assert len(payload) > 188 and payload[0] == 0x47 and payload[188] == 0x47
            received += len(payload)
            seen.add(uri)
        return status() == "Played"

    wait_for(consume_playlist, duration + 35, "served HLS segments confirming the requested clip")
    return received


def exercise(server, ffmpeg, root, mode, next_folder):
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    db = root / "gate.db"
    state_dir = root / "state"
    state_dir.mkdir(mode=0o700)
    machine = secrets.token_urlsafe(32)
    descriptor = os.open(state_dir / "api-secrets.json", os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(descriptor, "w", encoding="utf-8") as file:
        json.dump({"ApiKey": machine}, file)
    env = dict(os.environ, DATABASE_URL=f"sqlite:{db}", ErsatzRS_DATABASE__URL=f"sqlite:{db}",
               ERSATZRS_DATABASE__URL=f"sqlite:{db}", LEPTOS_SITE_ADDR=f"127.0.0.1:{port}",
               ERSATZRS_APP_STATE_DIR=str(state_dir), ERSATZRS_APP_DATA_DIR=str(root / "data"),
               TMPDIR=str(root), ERSATZRS_DISABLE_HDHR_DISCOVERY="1", CARGO_MANIFEST_DIR=str(Path(__file__).resolve().parents[2] / "crates/ersatzrs-web"),
               ErsatzRS_FFMPEG__PATH=str(ffmpeg), ErsatzRS_FFPROBE__PATH=str(ffmpeg.with_name("ffprobe" + ffmpeg.suffix)), TZ="UTC")
    env["RUST_LOG"] = "warn,ersatzrs_infra::hls_worker::jukebox=debug"
    env.pop("ERSATZRS_STREAMING_ADDR", None)
    if next_folder is not None:
        env["ETV_NEXT_FOLDER"] = str(next_folder.resolve())
    # Exercise native HLS beyond the 30-second rolling manifest window.
    duration = 48 if mode == "hls" else 12
    clip = root / "request.mp4"
    subprocess.run([ffmpeg, "-nostdin", "-v", "error", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=30",
                    "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000", "-t", str(duration), "-c:v",
                    "libx264", "-threads", "2", "-preset", "ultrafast", "-c:a", "aac", "-ac", "2", str(clip)],
                   check=True, env=env)
    operator = {"X-Ers-Api-Key": machine}
    requests = "/jukebox/v1/channels/1/requests"
    control = "/api/jukebox/v1"
    command = {"media_item_id": 11, "requester_id": "viewer", "idempotency_key": "one"}
    with host(server, env, root, port):
        # Keep the fixed block beyond the host's normal producer-prefetch and publication window.
        start = dt.datetime.now(dt.timezone.utc).replace(second=0, microsecond=0) + dt.timedelta(minutes=5)
        seed(db, clip, start, duration)
        if mode in ("hls", "next"):
            with contextlib.closing(sqlite3.connect(db)) as conn, conn:
                conn.execute("UPDATE Channel SET StreamingMode=4, StreamingEngine=? WHERE Id=1", (int(mode == "next"),))
        request(port, "PUT", f"{control}/channels/1/collection", operator, {"collection_id": 10})
        sources = []
        for source in ["form", "phone"]:
            path = f"{control}/sources/{source}"
            issued = request(port, "POST", path, operator)
            sources.append({"Authorization": "Bearer " + issued["bearer"]})
            request(port, "PUT", path + "/channels/1", operator, {"can_submit": True, "can_cancel": True})
        found = request(port, "GET", "/jukebox/v1/channels/1/catalog?q=Request", sources[0])
        assert [row["media_item_id"] for row in found] == [11]
        first = request(port, "POST", requests, sources[0], command)
        assert first["state"] == "Pending"
        assert request(port, "POST", requests, sources[0], command) == first
        # ADR 0141 scopes outstanding votes to the requester and source.
        duplicate = request(port, "POST", requests, sources[0], dict(command, idempotency_key="two"))
        assert duplicate["state"] == "Rejected" and duplicate["reason"] == "duplicate_video"
        independent = request(port, "POST", requests, sources[1], command)
        assert independent["state"] == "Pending" and independent["id"] != first["id"]
        assert [row["id"] for row in request(port, "GET", requests, sources[1])] == [independent["id"]]
        # Keep a single active vote for the exact transition counts below.
        cancelled = request(port, "POST", f'{requests}/{independent["id"]}/cancel', sources[1])
        assert cancelled["state"] == "Cancelled"
        approved = request(port, "POST", f'{control}/channels/1/requests/{first["id"]}/moderation',
                           operator, {"decision": "approve"})
        assert approved["state"] == "Accepted"
        print("Two independent sources, scoped reads, idempotent retry, moderation and duplicate rejection passed.", flush=True)
    with host(server, env, root, port):
        path = f'{requests}/{first["id"]}'
        wait_for(lambda: request(port, "GET", path, sources[0])["state"] == "Queued", 90, "durable claim after restart")
        with contextlib.closing(sqlite3.connect(db)) as conn, conn:
            claims = conn.execute("SELECT Id,Start,Finish FROM PlayoutItem WHERE JukeboxRequestId=?", (first["id"],)).fetchall()
        assert len(claims) == 1
        scheduled = dt.datetime.fromisoformat(claims[0][1]).replace(tzinfo=dt.timezone.utc)
        assert scheduled == start, f"expected {start.isoformat()}, reserved {scheduled.isoformat()}"
        print("The restarted host reserved exactly one playout item at the configured programme boundary.", flush=True)
        # A segmenter needs a viewer before the fixed boundary to initialize
        # and build its HLS window, just as on a continuously watched channel.
        tune_at = scheduled if mode == "direct" else scheduled - dt.timedelta(seconds=8)
        wait_for(lambda: dt.datetime.now(dt.timezone.utc) >= tune_at, 320, "channel tune time")
        def status():
            return request(port, "GET", path, sources[0])["state"]
        received = consume_channel(port, mode, status, duration)
        wait_for(lambda: status() == "Played", 5, "confirmed playback")
        with contextlib.closing(sqlite3.connect(db)) as conn, conn:
            events = conn.execute("SELECT State FROM JukeboxEvent WHERE RequestId=? ORDER BY Id", (first["id"],)).fetchall()
            assert [row[0] for row in events] == ["Pending", "Accepted", "Queued", "Playing", "Played"]
            assert conn.execute("SELECT COUNT(*) FROM PlayoutItem WHERE JukeboxRequestId=?", (first["id"],)).fetchone()[0] == 1
        metrics = request(port, "GET", f"{control}/metrics", operator)
        assert metrics["queue_depth"] == 0 and metrics["stalled_claims"] == 0
        assert metrics["transitions"]["Played"] == 1 and metrics["failed_handoffs_last_day"] == 0
        print(f"Received {received} MPEG-TS bytes over {mode} and observed one Playing and one Played transition.", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", required=True, type=Path)
    parser.add_argument("--ffmpeg", required=True, type=Path)
    parser.add_argument("--mode", choices=["direct", "hls", "next"], default="direct")
    parser.add_argument("--next-folder", type=Path, help="directory containing the candidate ersatztv-channel executable")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="ersatzrs-jukebox-gate-") as work:
        exercise(args.server.resolve(), args.ffmpeg.resolve(), Path(work), args.mode, args.next_folder)
