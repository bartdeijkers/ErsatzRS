#!/usr/bin/env python3
"""Verify a viewer's requested clip on two public outputs inside one running Block."""

import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
import datetime as dt
from http.cookiejar import CookieJar
import json
import os
from pathlib import Path
import re
import socket
import sqlite3
import subprocess
import tempfile
from threading import Timer
import time
from urllib.parse import urlencode
from urllib.request import build_opener, HTTPCookieProcessor

import jukebox


def now():
    return dt.datetime.now(dt.timezone.utc)


def timestamp(value):
    return dt.datetime.fromisoformat(value).replace(tzinfo=dt.timezone.utc)


def seed(db, clips, start, mode):
    jukebox.seed(db, clips[0][3], start, clips[0][2])
    with sqlite3.connect(db) as conn:
        conn.execute("PRAGMA foreign_keys=ON")
        conn.execute("UPDATE Block SET Minutes=60 WHERE Id=10")
        conn.execute("UPDATE MediaVersion SET RFrameRate='25/1' WHERE Id=11")
        conn.execute(
            "UPDATE FFmpegProfile SET ThreadCount=2 WHERE Id=(SELECT FFmpegProfileId FROM Channel WHERE Id=1)"
        )
        conn.execute(
            "UPDATE Channel SET StreamingMode=?,StreamingEngine=? WHERE Id=1",
            (2 if mode == "direct" else 4, int(mode == "next")),
        )
        for index, (media, title, seconds, path) in enumerate(clips):
            if index:
                conn.execute(
                    "INSERT INTO MediaItem(Id,LibraryPathId,State) VALUES(?,10,0)", (media,)
                )
                conn.execute("INSERT INTO MusicVideo(Id,ArtistId) VALUES(?,10)", (media,))
                conn.execute(
                    "INSERT INTO MusicVideoMetadata(MusicVideoId,Title,DateAdded,DateUpdated,MetadataKind) "
                    "VALUES(?,?,'2026-01-01','2026-01-01',0)",
                    (media, title),
                )
                duration = str(dt.timedelta(seconds=seconds))
                conn.execute(
                    "INSERT INTO MediaVersion(Id,MusicVideoId,DateAdded,DateUpdated,Duration,Width,Height,RFrameRate,VideoScanKind) "
                    "SELECT ?,?,DateAdded,DateUpdated,?,Width,Height,RFrameRate,VideoScanKind FROM MediaVersion WHERE Id=11",
                    (media, media, duration),
                )
                conn.execute(
                    "INSERT INTO MediaFile(MediaVersionId,Path,PathHash) VALUES (?,?,?)",
                    (media, str(path), title),
                )
                conn.execute(
                    'INSERT INTO MediaStream("Index",Codec,MediaStreamKind,Language,Channels,"Default",Forced,MediaVersionId,PixelFormat) '
                    'SELECT "Index",Codec,MediaStreamKind,Language,Channels,"Default",Forced,?,PixelFormat FROM MediaStream WHERE MediaVersionId=11',
                    (media,),
                )
                conn.execute(
                    "INSERT INTO CollectionItem(CollectionId,MediaItemId) VALUES(10,?)", (media,)
                )
            conn.execute(
                "UPDATE MusicVideoMetadata SET Title=?,ReleaseDate=? WHERE MusicVideoId=?",
                (title, f"2026-01-{index+1:02d}", media),
            )
        # One configured source slot per draw, populated well beyond this seam.
        for slot in range(1, 30):
            conn.execute(
                'INSERT INTO BlockItem(Id,"Index",BlockId,CollectionType,CollectionId,PlaybackOrder,IncludeInProgramGuide) '
                "VALUES(?,?,10,'Collection',10,'Chronological',1)",
                (10 + slot, slot),
            )
        # Keep encoding the simultaneous fixture outputs lightweight.
        conn.execute(
            "UPDATE Resolution SET Width=320,Height=180 WHERE Id=(SELECT p.ResolutionId FROM "
            "FFmpegProfile p JOIN Channel c ON c.FFmpegProfileId=p.Id WHERE c.Id=1)"
        )


def bind_fixture(conn, clips):
    conn.execute("UPDATE Collection SET IsJukebox=1 WHERE Id=10")
    entries = [
        dict(code=f"{i:03d}", media_item_id=media, artist="", title=title)
        for i, (media, title, _, _) in enumerate(clips, 1)
    ]
    document = dict(generation="test", title="Fixture jukebox", prompt="Choose", entries=entries)
    manifest = dict(
        manifest_version=6,
        id="org.ersatzrs.fixture",
        version="1.0.0",
        license="Zlib",
        name={"en-US": "Fixture"},
        summary={"en-US": "Synthetic jukebox"},
        host_version="*",
        source_url="https://example.test/fixture",
        capabilities=[{"id": "addon.check.v1"}, {"id": "jukebox.viewer.v1"}],
        entrypoints={"linux-x64": {"path": "addon.sh", "kind": "posix_shell"}},
    )
    conn.execute(
        "INSERT INTO AddonInstallation(AddonId,Version,Enabled,PackageSha256,ContentSha256,ManifestJson,InstallPath,InstalledAt,UpdatedAt) "
        "VALUES('org.ersatzrs.fixture','1.0.0',1,'digest','digest',?,'fixture','2026-01-01','2026-01-01')",
        (json.dumps(manifest),),
    )
    conn.execute(
        "INSERT INTO JukeboxEdition(CollectionId,AddonId,ContentSha256,Generation,Document,VideoCooldownMinutes,ArtistCooldownMinutes) "
        "VALUES(10,'org.ersatzrs.fixture','digest','test',?,0,0)",
        (json.dumps(document),),
    )
    conn.execute("INSERT INTO JukeboxChannel(ChannelId,CollectionId) VALUES(1,10)")
    conn.execute(
        "INSERT INTO JukeboxViewerBinding(ChannelId,CollectionId,AutomaticApproval) VALUES(1,10,1)"
    )


def colors(ffmpeg, url, seconds, root, name, *, read_to_eof=False):
    # Decode the middle of the picture, away from the real on-air ticker.
    command = [
        ffmpeg,
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "info",
        "-rw_timeout",
        "65000000",
        "-analyzeduration",
        "15000000",
        "-probesize",
        "24000000",
        "-threads",
        "1",
        "-i",
        url,
        "-map",
        "0:v:0",
        "-an",
        *([] if read_to_eof else ["-t", str(seconds)]),
        "-vf",
        "fps=1,crop=8:8:(iw-8)/2:(ih-8)/2,scale=1:1,format=rgb24",
        "-threads",
        "1",
        "-f",
        "rawvideo",
        "pipe:1",
    ]
    with (root / f"{name}.log").open("ab") as log:
        result = subprocess.run(command, stdout=subprocess.PIPE, stderr=log, timeout=seconds + 85)
    if result.returncode:
        raise RuntimeError(
            f"{name} could not decode the fixture: {(root/f'{name}.log').read_text()[-2400:]}"
        )
    output = result.stdout
    order = []
    for i in range(0, len(output) - 2, 3):
        pixel = output[i : i + 3]
        if max(pixel) < 70 or max(pixel) - min(pixel) < 55:
            continue
        label = "Other" if min(pixel[:2]) > 120 else ("A", "B", "C")[pixel.index(max(pixel))]
        if not order or order[-1] != label:
            order.append(label)
    return order


def gold_pixels(strip):
    return {
        offset // 3
        for offset in range(0, len(strip), 3)
        if strip[offset] > 155 and strip[offset + 1] > 120 and strip[offset + 2] < 120
    }


def expected_code_pixels(ffmpeg, code, width, band):
    font_dir = Path(__file__).resolve().parents[2] / "assets/fonts"
    pixels = subprocess.check_output(
        [
            ffmpeg, "-nostdin", "-v", "error", "-f", "lavfi", "-i",
            f"color=black:s={width}x{band},format=rgba,"
            f"drawtext=fontfile=Roboto-Regular.ttf:text={code}:fontsize={band * 0.66}:"
            f"fontcolor=0xffcc00:box=1:boxcolor=black:boxw={width}:boxh={band}:text_align=C+M",
            "-frames:v", "1", "-threads", "1", "-pix_fmt", "rgb24", "-f", "rawvideo", "pipe:1",
        ],
        cwd=font_dir,
        timeout=10,
    )
    return gold_pixels(pixels)


def check_on_air_code(ffmpeg, url, vote, root):
    """Decode one continuous viewer connection across ticker, code and ticker."""
    width, height, band, rate = 640, 360, 26, 10
    wanted = expected_code_pixels(ffmpeg, "005", width, band)
    control = expected_code_pixels(ffmpeg, "003", width, band)
    assert wanted and wanted != control
    with (root / "notice-decoder.log").open("wb") as log, subprocess.Popen(
        [
            ffmpeg, "-nostdin", "-v", "error", "-rw_timeout", "35000000",
            *(("-live_start_index", "-1") if ".m3u8" in url else ()),
            "-threads", "1", "-i", url, "-an", "-vf", f"fps={rate}",
            "-threads", "1", "-pix_fmt", "rgb24", "-f", "rawvideo", "pipe:1",
        ],
        stdout=subprocess.PIPE,
        stderr=log,
    ) as decoder:
        watchdog = Timer(85, decoder.kill)
        watchdog.start()
        try:
            samples = []
            started = False
            matched = 0
            for _ in range(50 * rate):
                frame = decoder.stdout.read(width * height * 3)
                assert len(frame) == width * height * 3, "the current clip stopped during the notice"
                middle = (width * (height // 2) + width // 2) * 3
                assert frame[middle] > 170 and frame[middle + 1] < 65, "red clip was interrupted"
                strip = frame[-width * band * 3 :]
                gold = gold_pixels(strip)
                if gold and any(abs(pixel % width - width // 2) > 24 for pixel in gold):
                    samples.append("crawl")
                    if not started:
                        vote()
                        started = True
                    elif matched >= 5:
                        break
                elif len(gold) >= 8:
                    if len(gold & wanted) > max(len(wanted) * 0.6, len(gold & control)):
                        matched += 1
                    samples.append("code")
                else:
                    samples.append("blank")
            assert started, samples
            assert samples[-1] == "crawl" and matched >= 5, (matched, len(samples))
            visible = samples.count("code") / rate
            assert 2.2 <= visible <= 3.8, (visible, samples)
            print(f"Decoded crawl, centered 005 ({visible:.1f}s), then crawl over uninterrupted red video.")
        finally:
            watchdog.cancel()
            decoder.kill()


def exercise(args, root):
    root.mkdir(exist_ok=True)
    with closing(socket.socket()) as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    origin = f"http://127.0.0.1:{port}"
    db = root / "gate.db"
    env = dict(
        os.environ,
        TOKIO_WORKER_THREADS="2",
        ERSATZRS_APP_STATE_DIR=str(root / "state"),
        ERSATZRS_APP_DATA_DIR=str(root / "data"),
        LEPTOS_SITE_ADDR=f"127.0.0.1:{port}",
        LEPTOS_SITE_ROOT=str(args.site),
        TMPDIR=str(root),
        CARGO_MANIFEST_DIR=str(Path(__file__).resolve().parents[2] / "crates/ersatzrs-web"),
        DATABASE_URL=f"sqlite:{db}",
        ErsatzRS_DATABASE__URL=f"sqlite:{db}",
        ERSATZRS_DATABASE__URL=f"sqlite:{db}",
        ErsatzRS_FFMPEG__PATH=str(args.ffmpeg),
        ErsatzRS_FFPROBE__PATH=str(args.ffmpeg.with_name("ffprobe")),
        ERSATZRS_DISABLE_HDHR_DISCOVERY="1",
        TZ="UTC",
        RUST_LOG=os.environ.get("RUST_LOG", "warn,ersatzrs_web::transport::iptv::stream=info"),
    )
    env.pop("ERSATZRS_STREAMING_ADDR", None)
    if args.next_folder:
        env["ETV_NEXT_FOLDER"] = str(args.next_folder)
    (root / "state").mkdir(mode=0o700)
    (root / "clips").mkdir()
    start = now().replace(second=0, microsecond=0) - dt.timedelta(minutes=1)
    elapsed = int((now() - start).total_seconds())
    clips = []
    for media, title, seconds, color in [
        (11, "Intro", 12, "white"),
        (12, "A", elapsed + (145 if args.protected else 275), "red"),
        (13, "C", 235, "blue"),
        (14, "Other", 20, "yellow"),
        (15, "B", 24, "lime"),
    ]:
        path = root / "clips" / f"{media}.mp4"
        subprocess.run(
            [
                args.ffmpeg,
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                f"color={color}:s=320x180:r=25",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000",
                "-t",
                str(seconds),
                "-c:v",
                "libx264",
                "-threads",
                "1",
                "-preset",
                "ultrafast",
                "-c:a",
                "aac",
                "-ac",
                "2",
                str(path),
            ],
            check=True,
        )
        clips.append((media, title, seconds, path))

    def rows(sql, params=()):
        with closing(sqlite3.connect(db)) as conn:
            return conn.execute(sql, params).fetchall()

    active_sql = "SELECT MediaItemId,Start,Finish FROM PlayoutItem WHERE PlayoutId=10 AND Start<=? AND Finish>?"

    def active():
        at = now().strftime("%Y-%m-%d %H:%M:%S")
        return rows(active_sql, (at, at))

    def claim():
        return rows(
            "SELECT i.Id,i.Start,i.Finish FROM PlayoutItem i JOIN JukeboxRequest r ON i.JukeboxRequestId=r.Id "
            "WHERE i.PlayoutId=10 AND i.MediaItemId=15 AND r.PlayoutItemId=i.Id"
        )

    def host():
        return jukebox.host(args.server, env, root, port)

    # Bootstrap the schema, then let the ordinary scheduler materialize the hour.
    with host():
        pass
    seed(db, clips, start, args.mode)
    with sqlite3.connect(db) as conn:
        conn.execute("DELETE FROM ConfigElement WHERE Key='maintenance.loop.playout.last_run'")
        if args.on_air_code:
            conn.execute(
                "UPDATE Resolution SET Width=640,Height=360 WHERE Id=(SELECT p.ResolutionId FROM "
                "FFmpegProfile p JOIN Channel c ON c.FFmpegProfileId=p.Id WHERE c.Id=1)"
            )
    viewer = build_opener(HTTPCookieProcessor(CookieJar()))
    form_url = origin + "/jukebox/watch/1"
    direct = origin + "/iptv/hls-direct/1.ts"
    hls = origin + "/iptv/channel/1.m3u8?mode=segmenter"
    with host():
        jukebox.wait_for(
            lambda: active() and active()[0][0] == 12, 30, "materialized A in current Block"
        )
        with sqlite3.connect(db) as conn:
            bind_fixture(conn, clips)
            intro = conn.execute(
                "SELECT Start, Finish FROM PlayoutItem WHERE PlayoutId=10 AND MediaItemId=11 AND Finish<=? ORDER BY Finish DESC LIMIT 1",
                (active()[0][1],),
            ).fetchone()
            assert intro is not None, "fixture must retain the aired intro"
            conn.execute(
                "DELETE FROM PlayoutHistory WHERE PlayoutId=10 AND [When]=? AND Finish=?", intro
            )
            assert not conn.execute(
                "SELECT 1 FROM PlayoutHistory WHERE PlayoutId=10 AND [When]=?", (intro[0],)
            ).fetchone()
        before = active()[0]
        if args.protected:
            future = rows(
                "SELECT MediaItemId,Finish FROM PlayoutItem WHERE PlayoutId=10 AND Start=?",
                (before[2],),
            )
            assert future[0][0] == 13
            seam = future[0][1]
        else:
            seam = before[2]
        transport = direct if args.mode == "direct" else hls
        assert colors(args.ffmpeg, transport, 1, root, "before") == ["A"]
        if args.mode == "next":
            identity = (
                args.next_folder / "origin.json"
                if args.next_folder else
                Path(__file__).resolve().parents[2] / "scripts/release/next-patches/manifest.json"
            )
            version = json.loads(identity.read_text())["distribution_version"]
            assert (
                f'Next engine version version="{version}"'
                in (root / "server.log").read_text()
            )

        def vote(session):
            page = session.open(form_url, timeout=10).read().decode()
            nonce = re.search(r'name="nonce" value="([^"]+)"', page)[1]
            response = session.open(
                form_url,
                urlencode(dict(generation="test", nonce=nonce, code="005")).encode(),
                timeout=10,
            )
            assert "request=" in response.geturl() and ">B<" in response.read().decode()
            return response.geturl()

        if args.on_air_code:
            check_on_air_code(args.ffmpeg, transport, lambda: vote(viewer), root)
            assert rows("SELECT Code FROM JukeboxOnAirRequest") == [("005",)]
            return

        if args.votes:
            settings = build_opener()
            codes = (
                settings.open(origin + "/collections/jukebox?collection_id=10")
                .read()
                .decode()
            )
            assert "clip=15#item-cooldown" in codes
            settings.open(
                origin + "/admin-api/collections/jukebox/item-cooldown",
                urlencode(
                    dict(
                        collection_id=10,
                        generation="test",
                        media_id=15,
                        expected_video_minutes="",
                        video_minutes="4",
                    )
                ).encode(),
            ).read()
            assert rows(
                "SELECT VideoCooldownMinutes FROM JukeboxItemCooldown WHERE CollectionId=10 AND MediaItemId=15"
            ) == [(4,)]
        assert (
            timestamp(seam) - now()
        ).total_seconds() > 175, "fixture lacks publication time"
        assert active()[0][0] == 12, "A must still be playing at submission"
        receipt = vote(viewer)
        linked = jukebox.wait_for(claim, 45, "next eligible reservation")
        assert len(linked) == 1 and linked[0][1] == seam, (linked, seam)
        if args.votes:
            second = build_opener(HTTPCookieProcessor(CookieJar()))
            second_receipt = vote(second)
            assert receipt != second_receipt
            assert (
                rows(
                    "SELECT State,PlayoutItemId FROM JukeboxRequest WHERE MediaItemId=15 ORDER BY Id"
                )
                == [("Queued", linked[0][0])] * 2
            )
        assert timestamp(seam).isoformat() in viewer.open(receipt).read().decode()
        print(f"{args.mode}: reserved {seam} inside the running hour", flush=True)
    with host():
        # A normal save of the same binding queues another preserving refresh.
        management = build_opener()
        saved = management.open(
            origin + "/admin-api/channels/1/jukebox/save",
            urlencode(dict(collection_id=10, automatic_approval="true")).encode(),
        )
        assert "result=saved" in saved.geturl(), saved.geturl()
        saved.read()
        jukebox.wait_for(
            lambda: not rows(
                "SELECT 1 FROM ScanPlayoutRefreshIntent WHERE PlayoutId=10"
            ),
            60,
            "post-restart refresh",
        )
        assert claim() == linked

        def watch(index):
            if args.mode != "direct":
                return colors(
                    args.ffmpeg,
                    hls,
                    int((timestamp(seam) - now()).total_seconds()) + 29,
                    root,
                    f"viewer{index}",
                )
            observed = []
            for title in ["A", "C", "B"] if args.protected else ["A", "B"]:
                current = active()[0]
                assert current[0] == {"A": 12, "C": 13, "B": 15}[title], (
                    title,
                    current,
                )
                duration = max(
                    1, int((timestamp(current[2]) - now()).total_seconds()) + 2
                )
                # A direct response is finite. Sample each ordinary clip while it is on air,
                # and read the complete requested clip so its delivery can be confirmed.
                observed.extend(
                    colors(
                        args.ffmpeg,
                        direct,
                        duration if title == "B" else 2,
                        root,
                        f"viewer{index}",
                        read_to_eof=title == "B",
                    )
                )
                if title != "B":
                    jukebox.wait_for(
                        lambda: now() >= timestamp(current[2]),
                        duration + 5,
                        "direct clip change",
                    )
            return observed

        with ThreadPoolExecutor(2) as clients:
            orders = list(clients.map(watch, range(2)))
        expected = ["A", "C", "B"] if args.protected else ["A", "B"]
        assert all(order[: len(expected)] == expected for order in orders), (
            expected,
            orders,
        )
        jukebox.wait_for(
            lambda: rows("SELECT State FROM JukeboxRequest WHERE MediaItemId=15")
            == [("Played",)] * (2 if args.votes else 1),
            25,
            "confirmed transmission",
        )
        assert rows(
            "SELECT State,count(*) FROM JukeboxEvent WHERE State IN ('Queued','Playing','Played') GROUP BY State ORDER BY State"
        ) == [
            (state, 2 if args.votes else 1) for state in ("Played", "Playing", "Queued")
        ]
        assert claim() == linked and "Played" in viewer.open(receipt).read().decode()
        if args.votes:
            assert "Played" in second.open(second_receipt).read().decode()
            if not args.protected:
                # The chronological draw after yellow would be green again. With no
                # outstanding request the ordinary rotation must skip it for white.
                following = rows(
                    "SELECT MediaItemId,JukeboxRequestId FROM PlayoutItem "
                    "WHERE PlayoutId=10 AND julianday(Start)>=julianday(?) ORDER BY Start LIMIT 2",
                    (linked[0][2],),
                )
                assert following == [(14, None), (11, None)], following
            third = build_opener(HTTPCookieProcessor(CookieJar()))
            vote(third)
            cutoff = timestamp(seam) + dt.timedelta(minutes=4)

            def cooldown_observed():
                state, scheduled = rows(
                    "SELECT State,ScheduledStart FROM JukeboxRequest ORDER BY Id DESC LIMIT 1"
                )[0]
                return state == "Queued" and scheduled

            next_start = jukebox.wait_for(
                cooldown_observed, 65, "next request beyond the item cooldown"
            )
            assert timestamp(next_start) >= cutoff, (seam, next_start)
            repeats = rows(
                "SELECT Start FROM PlayoutItem WHERE MediaItemId=15 AND PlayoutId=10 AND julianday(Start)>julianday(?) AND julianday(Start)<julianday(?)",
                (seam, cutoff.isoformat()),
            )
            assert not repeats, repeats
            with sqlite3.connect(db) as conn:
                # Two unscheduled blocks allow editing shared rules while the channel keeps running.
                for block in (21, 22):
                    conn.execute(
                        "INSERT INTO Block(Id,BlockGroupId,Name,DateUpdated,Minutes,StopScheduling) SELECT ?,BlockGroupId,?,DateUpdated,Minutes,StopScheduling FROM Block WHERE Id=10",
                        (block, f"Spacing fixture {block}"),
                    )
                    conn.execute(
                        'INSERT INTO BlockItem("Index",BlockId,CollectionType,CollectionId,PlaybackOrder,IncludeInProgramGuide) VALUES(0,?,0,10,3,1)',
                        (block,),
                    )
                graphic_id = conn.execute(
                    "SELECT GraphicsElementId FROM JukeboxTickerGraphic WHERE AddonId='org.ersatzrs.fixture'"
                ).fetchone()[0]
            subprocess.run(
                [
                    "node",
                    str(Path(__file__).with_name("jukebox_rotation_admin.cjs")),
                    origin,
                    str(graphic_id),
                ],
                check=True,
                timeout=120,
            )
            assert rows(
                "SELECT count(*),count(DISTINCT b.SmartShufflePresetId),min(json_extract(p.Policy,'$.after_items')) FROM BlockItem b JOIN SmartShufflePreset p ON p.Id=b.SmartShufflePresetId WHERE b.BlockId IN (21,22)"
            ) == [(2, 1, 7)]
            print(
                f"{args.mode}: both votes fulfilled by one airing, next request {next_start} after cooldown from {seam}",
                flush=True,
            )
        print(
            f"{args.mode}: both viewers decoded {expected}, receipt and exactly one completion verified",
            flush=True,
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for argument in ("server", "ffmpeg", "site"):
        parser.add_argument(
            "--" + argument, type=lambda v: Path(v).resolve(), required=True
        )
    parser.add_argument("--mode", choices=("direct", "hls", "next"), required=True)
    parser.add_argument("--next-folder", type=lambda v: Path(v).resolve())
    parser.add_argument(
        "--votes",
        action="store_true",
        help="verify distinct viewer votes and per-clip cooldown through the host",
    )
    parser.add_argument("--protected", action="store_true")
    parser.add_argument(
        "--on-air-code", action="store_true",
        help="decode one ongoing synthetic clip around a real request and verify its on-air notice",
    )
    args = parser.parse_args()
    if args.mode == "next" and args.next_folder is None and not args.on_air_code:
        parser.error("--mode next requires --next-folder for the qualified worker")
    with tempfile.TemporaryDirectory(prefix="ersatzrs-clip-change-") as work:
        exercise(args, Path(work))
