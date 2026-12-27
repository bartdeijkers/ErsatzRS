#!/usr/bin/env python3
"""Measure ADR 0064 HDR graph candidates on a single native NVIDIA GPU.

Run python scripts/bench/nvenc-hdr.py with FFmpeg 9, ffprobe and nvidia-smi
on PATH. ERSATZRS_FFMPEG and ERSATZRS_FFPROBE override the two tools. Keep
the GPU idle. No downloads or runtime settings changes are required.

Wall time and first nonempty TS write include device startup (20 ms polling).
CPU time sums FFmpeg user and system seconds. GPU utilization is device-wide
and sampled every 200 ms. The two paths move planar 8-bit 4:2:0 frames from
libplacebo to host and then to CUDA. Count 1.5 bytes/pixel per leg at input
size for CUDA scale and output size for fusion, excluding driver overhead.
"""

from datetime import datetime
import json
import os
from pathlib import Path
import re
from statistics import mean, median
import subprocess as sp
from tempfile import TemporaryDirectory, TemporaryFile
import time

FF = os.getenv("ERSATZRS_FFMPEG", "ffmpeg")
PROBE = os.getenv("ERSATZRS_FFPROBE", "ffprobe")
PREFIX = [FF, "-hide_banner", "-nostdin", "-nostats", "-y"]
VARIANTS = ("cuda-peak", "fused-peak", "fused-static", "cuda-static")


def checked(command):
    result = sp.run(command, capture_output=True, timeout=300, text=True)
    if result.returncode:
        raise RuntimeError(result.stderr[:1000])
    return result


def make_source(path, size):
    # Same ten seconds of HDR10 input as hdr-graph-bench.sh.
    checked(PREFIX + [
        "-f", "lavfi", "-i", f"testsrc2=size={size}:duration=10:rate=30",
        "-vf", "format=yuv420p10le,setparams=color_primaries=bt2020:"
        "color_trc=smpte2084:colorspace=bt2020nc:range=tv",
        "-c:v", "libx265", "-profile:v", "main10", "-preset", "ultrafast",
        "-x265-params", "master-display=G(13250,34500)B(7500,3000)R(34000,16000)"
        "WP(15635,16450)L(10000000,50):max-cll=1000,400:hdr-opt=1:"
        "repeat-headers=1:log-level=error", path,
    ])
    validate_source(path)


def validate_source(path):
    result = checked([
        PROBE, "-v", "error", "-select_streams", "v:0", "-read_intervals", "%+#12",
        "-show_frames", "-show_entries", "frame=pix_fmt,color_transfer,color_primaries,"
        "color_space:frame_side_data=side_data_type", "-of", "json", path,
    ])
    frames = json.loads(result.stdout)["frames"]
    expected = dict(pix_fmt="yuv420p10le", color_transfer="smpte2084",
                    color_primaries="bt2020", color_space="bt2020nc")
    if result.stderr or not frames or any(frames[0].get(k) != v for k, v in expected.items()):
        raise RuntimeError("Missing PQ/BT.2020 input")
    side = {s["side_data_type"] for s in frames[0].get("side_data_list", [])}
    if not {"Mastering display metadata", "Content light level metadata"} <= side:
        raise RuntimeError("Missing HDR10 static metadata")


def graph(variant, width, height):
    fused = variant.startswith("fused")
    peak = "true" if variant.endswith("peak") else "false"
    size = f":w={width}:h={height}" if fused else ""
    resize = "" if fused else f",scale_cuda={width}:{height}:format=nv12"
    strip = ",".join("sidedata=mode=delete:type=" + side for side in (
        "MASTERING_DISPLAY_METADATA", "CONTENT_LIGHT_LEVEL", "DOVI_RPU_BUFFER", "DOVI_METADATA"
    ))
    # The final CUDA format negotiation is required by overlay_cuda. On the
    # fused path it passes the already resized yuv420p surface through.
    return (
        f"[0:v]libplacebo=tonemapping=hable:peak_detect={peak}{size}:colorspace=bt709:"
        f"color_primaries=bt709:color_trc=bt709:format=yuv420p,{strip},format=yuv420p,"
        "setparams=range=tv:colorspace=bt709:color_trc=bt709:color_primaries=bt709,"
        f"hwupload_cuda{resize},setsar=1,scale_cuda=format=yuv420p[main];"
        "[1:v]format=yuva420p,hwupload_cuda[logo];"
        "[main][logo]overlay_cuda=x=10:y=10:shortest=1[v]"
    )


def gpu_load(samples, start, elapsed):
    # At 200 ms intervals, allow up to three ticks of startup/scheduling
    # jitter. A short burst or a stalled reader cannot represent a full run.
    samples.seek(0)
    times, values = [], []
    for line in samples:
        stamp, value = line.decode("ascii").strip().split(", ")
        if not value.isdigit() or not 0 <= int(value) <= 100:
            raise RuntimeError(f"Invalid GPU utilization {value!r}")
        times.append(datetime.strptime(stamp, "%Y/%m/%d %H:%M:%S.%f").timestamp() - start)
        values.append(int(value))
    if (len(times) < max(2, int(elapsed * 4)) or len(times) > elapsed * 6 + 2
            or not -0.2 <= times[0] <= 0.6 or not -0.2 <= elapsed - times[-1] <= 0.6
            or any(not 0 < b - a <= 0.6 for a, b in zip(times, times[1:]))):
        raise RuntimeError(f"Insufficient GPU coverage ({len(times)} samples over {elapsed:.2f} s)")
    return mean(values), len(values)


def measure(source, out, filters, device):
    command = PREFIX + [
        "-v", "verbose", "-benchmark", "-init_hw_device", "cuda=nv:0",
        "-init_hw_device", "vulkan=vk@nv", "-hwaccel", "none", "-c:v", "hevc",
        "-i", source, "-f", "lavfi", "-i",
        "color=c=red@0.5:size=200x60:rate=30:duration=10,format=yuva420p",
        "-filter_complex", filters, "-map", "[v]", "-c:v", "h264_nvenc",
        "-preset", "p4", "-b:v", "8M", "-maxrate", "8M", "-bufsize", "16M",
        "-bf", "0", "-flush_packets", "1", "-f", "mpegts", out,
    ]
    out.unlink(missing_ok=True)
    # A verbose negotiation failure can fill a pipe before any progress
    # arrives. Use files for both producers and bound the whole encode.
    with TemporaryFile() as logs, TemporaryFile() as samples, sp.Popen(
        ["nvidia-smi", "--query-gpu=timestamp,utilization.gpu", "--format=csv,noheader,nounits",
         "-lms", "200"], stdout=samples, stderr=sp.STDOUT
    ) as monitor:
        try:
            wall_start = time.time()
            start = time.monotonic()
            first = None
            with sp.Popen(command, stderr=logs) as encoder:
                try:
                    while encoder.poll() is None:
                        if monitor.poll() is not None:
                            raise RuntimeError("GPU monitor exited during the encode")
                        elapsed = time.monotonic() - start
                        if elapsed > 300:
                            raise TimeoutError("HDR graph exceeded 300 s")
                        if first is None and out.exists() and out.stat().st_size:
                            first = elapsed
                        time.sleep(0.02)
                    elapsed = time.monotonic() - start
                finally:
                    if encoder.poll() is None:
                        encoder.kill()
            if monitor.poll() is not None:
                raise RuntimeError("GPU monitor exited before measurement completed")
        finally:
            monitor.terminate()
            try:
                monitor.wait(timeout=5)
            except sp.TimeoutExpired:
                monitor.kill()
                monitor.wait(timeout=5)
        logs.seek(0)
        report = logs.read().decode(errors="replace")
        if encoder.returncode or first is None:
            raise RuntimeError("Missing complete encode " + report[-1000:])
        load, count = gpu_load(samples, wall_start, elapsed)
    if f"Device Name: {device}" not in report:
        raise RuntimeError("libplacebo did not confirm the measured NVIDIA device")
    cpu = re.search(r"bench: utime=([\d.]+)s stime=([\d.]+)s", report)
    if not cpu:
        raise RuntimeError("Missing FFmpeg benchmark")
    return elapsed, 300 / elapsed, first, sum(map(float, cpu.groups())), load, count


def validate(out, width, height):
    result = checked([
        PROBE, "-v", "error", "-select_streams", "v:0", "-show_frames", "-show_streams",
        "-show_entries", "stream=codec_name:frame=width,height,pix_fmt,color_range,"
        "color_space,color_transfer,color_primaries:frame_side_data=side_data_type:"
        "stream_side_data=side_data_type",
        "-of", "json", out,
    ])
    data = json.loads(result.stdout)
    expected = dict(width=width, height=height, pix_fmt="yuv420p", color_range="tv",
                    color_space="bt709", color_transfer="bt709", color_primaries="bt709")
    if result.stderr or data["streams"][0]["codec_name"] != "h264" or len(data["frames"]) != 300:
        raise RuntimeError("Expected 300 clean H.264 frames")
    for frame in data["frames"]:
        if any(frame.get(k) != v for k, v in expected.items()):
            raise RuntimeError(f"Unexpected SDR frame {frame}")
    for record in data["streams"] + data["frames"]:
        for side in record.get("side_data_list", []):
            if re.search("mastering|content light|dovi|dolby|hdr", side["side_data_type"], re.I):
                raise RuntimeError(f"Unexpected SDR side data {side}")


def similarity(reference, candidate):
    # SSIM is relative to the encoded CUDA/peak baseline. It measures
    # differences, not artistic quality or correctness of the HDR grade.
    result = checked(PREFIX + [
        "-xerror", "-i", reference, "-i", candidate, "-lavfi",
        "[0:v]setpts=PTS-STARTPTS[a];[1:v]setpts=PTS-STARTPTS[b];[a][b]ssim",
        "-f", "null", "-",
    ])
    match = re.search(r"All:([\d.]+)", result.stderr)
    if not match:
        raise RuntimeError("Missing decoded SSIM result")
    return float(match.group(1))


def main():
    devices = checked(["nvidia-smi", "--query-gpu=name,driver_version",
                       "--format=csv,noheader"]).stdout.splitlines()
    if len(devices) != 1:
        raise RuntimeError("This benchmark requires exactly one NVIDIA GPU")
    print(devices[0], checked([FF, "-version"]).stdout.splitlines()[0])
    device = devices[0].split(",")[0].strip()
    print("input variant elapsed_s fps first_write_s cpu_s gpu_pct samples ssim_vs_cuda_peak")
    for size, w, h in [("1920x1080", 1280, 720), ("3840x2160", 1920, 1080)]:
        with TemporaryDirectory() as work:
            source = Path(work) / "hdr.mkv"
            make_source(source, size)
            runs = {variant: [] for variant in VARIANTS}
            for i in range(len(VARIANTS)):
                # Each variant takes each position once.
                for variant in VARIANTS[i:] + VARIANTS[:i]:
                    out = Path(work) / f"{variant}.ts"
                    runs[variant].append(measure(source, out, graph(variant, w, h), device))
                    validate(out, w, h)
                reference = Path(work) / "cuda-peak.ts"
                for variant in VARIANTS:
                    score = similarity(reference, Path(work) / f"{variant}.ts")
                    runs[variant][-1] += (score,)
                    print(size, variant, *(round(x, 5) for x in runs[variant][-1]), flush=True)
            for variant, values in runs.items():
                print("median", size, variant, *(round(median(v), 5) for v in zip(*values)))


if __name__ == "__main__":
    main()
