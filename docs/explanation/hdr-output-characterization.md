# HDR output characterization

This note records how the `OutputDynamicRange` filter shapes in
`ersatzrs-ffmpeg::filter::hdr` were derived. They were measured against the
shipped FFmpeg 9 runtime, not taken from documentation, because ADR 0064
requires decoded-output evidence rather than command generation alone.

The evidence was produced with an FFmpeg 9 runtime from the first-party
`ErsatzRS-ffmpeg` package line. The fixture commands are self-contained and use
`lavfi`, so they do not require downloaded or committed media.

## Runtime under test

```
ffmpeg version n9.0-20260805
--enable-libx265 --enable-libplacebo --enable-vulkan --enable-libzimg
--enable-ffnvcodec --enable-vaapi --enable-amf --enable-opencl
```

## Fixtures

```bash
# HDR10: BT.2020/PQ 10-bit HEVC carrying ST 2086 + CTA-861.3 metadata
ffmpeg -f lavfi -i "testsrc2=size=640x360:duration=2:rate=25" \
  -vf "format=yuv420p10le,setparams=color_primaries=bt2020:color_trc=smpte2084:colorspace=bt2020nc:range=tv" \
  -c:v libx265 -profile:v main10 -pix_fmt yuv420p10le \
  -x265-params "master-display=G(13250,34500)B(7500,3000)R(34000,16000)WP(15635,16450)L(10000000,50):max-cll=1000,400:hdr-opt=1:repeat-headers=1" \
  -color_primaries bt2020 -color_trc smpte2084 -colorspace bt2020nc -color_range tv hdr10_src.mkv

# HLG: same picture, ARIB STD-B67 transfer
ffmpeg -f lavfi -i "testsrc2=size=640x360:duration=2:rate=25" \
  -vf "format=yuv420p10le,setparams=color_primaries=bt2020:color_trc=arib-std-b67:colorspace=bt2020nc:range=tv" \
  -c:v libx265 -profile:v main10 -pix_fmt yuv420p10le \
  -color_primaries bt2020 -color_trc arib-std-b67 -colorspace bt2020nc -color_range tv hlg_src.mkv

# SDR: tagged BT.709
ffmpeg -f lavfi -i "testsrc2=size=640x360:duration=2:rate=25" \
  -vf "format=yuv420p,setparams=range=tv:colorspace=bt709:color_trc=bt709:color_primaries=bt709" \
  -c:v libx264 -pix_fmt yuv420p sdr_tagged.mp4
```

## Finding 1: encoders propagate HDR10 static metadata automatically

Scaling `hdr10_src.mkv` with **no** metadata options, through either encoder,
preserves both metadata blocks and the BT.2020/PQ tags:

| Encoder | Mastering display | Content light | Stream tags |
|---|---|---|---|
| `libx265 -profile:v main10` | preserved | preserved (1000/400) | `bt2020nc / smpte2084 / bt2020` |
| `hevc_nvenc -profile:v main10` | preserved | preserved (1000/400) | `bt2020nc / smpte2084 / bt2020` |

This is why `preserve_hdr10_filter()` only pins the output tags for a PQ source
and deliberately emits **no** `-mastering_display` / `-content_light`: injecting
profile defaults there would overwrite the source's own, more accurate values.

## Finding 2: `setparams` is required; encoder `-color_*` options are not sufficient

Encoding an SDR source to HDR10 with `-color_primaries bt2020 -color_trc
smpte2084 -colorspace bt2020nc` as *output* options produced:

```
color_space=bt2020nc  color_transfer=unknown  color_primaries=unknown
```

The transfer and primaries did not survive, because the filtered frames still
carried the source tags. Appending
`setparams=range=tv:colorspace=bt2020nc:color_trc=smpte2084:color_primaries=bt2020`
produced correct signalling in every case. The SDR tonemap path in
`filter::tonemap` already used the same `setparams` tail, so the HDR10 path
follows the established shape.

## Finding 3: `-mastering_display` / `-content_light` work as input options

FFmpeg 9 exposes `-mastering_display[:<stream_spec>]` and
`-content_light[:<stream_spec>]`. Placing them before `-i` injects the metadata
into the encode, which is where ADR 0064 requires them (a per-stream input-side
description of the decoded source, not a generic output option).

```bash
ffmpeg -mastering_display "G(8500,39850)B(6550,2300)R(35400,14600)WP(15635,16450)L(10000000,1)" \
       -content_light "1000,400" -i sdr_tagged.mp4 ...
```

Verified present in the output as `Mastering display metadata` and
`Content light level metadata` frame side data.

## Finding 4: the SDR reference-white policy is 203 cd/m² and is exact

ITU-R BT.2408 defines HDR reference (diffuse) white as 203 cd/m². Feeding a
100% white BT.709 source through the generated `sdr_to_hdr10_filter()` chain:

```bash
ffmpeg -f lavfi -i "color=c=white:size=64x64:duration=0.2:rate=5" \
  -vf "format=yuv420p,setparams=range=tv:colorspace=bt709:color_trc=bt709:color_primaries=bt709" \
  -c:v libx264 -pix_fmt yuv420p white_sdr.mp4

ffmpeg -i white_sdr.mp4 -vf "zscale=t=linear:npl=203,zscale=p=bt2020,\
zscale=t=smpte2084:m=bt2020nc:r=tv:npl=203,format=yuv420p10le" \
  -frames:v 1 -f rawvideo white_pq.raw
```

The decoded 10-bit luma is **573** for every pixel. The PQ inverse-EOTF code
value for 203 cd/m² in 10-bit limited range is
`64 + 0.5806 × (940 − 64) ≈ 573`, so the mapping lands exactly on the standard
without inventing highlight detail above diffuse white.

`SDR_REFERENCE_WHITE_NITS` and the unit test
`sdr_to_hdr10_uses_the_documented_reference_white` pin this policy.

## Finding 5: signalling is stable across programme transitions

The three generated pipeline commands (PQ preserve, HLG→PQ, SDR→HDR10) were run
to real MPEG-TS and concatenated into one linear stream, imitating an HDR10
channel whose schedule mixes source dynamic ranges:

```bash
cat ts_sdr_to_hdr10.ts ts_pq_preserve.ts ts_hlg_to_pq.ts > mixed_channel.ts
ffprobe -select_streams v:0 -show_entries frame=color_primaries,color_transfer,color_space,color_range \
  -of csv=p=0 mixed_channel.ts | sort | uniq -c
```

Result — a single signalling class across all 75 frames, with no change at
either item boundary:

```
     75 tv,bt2020nc,bt2020,smpte2084,
```

Each individual output also carried both metadata blocks. This is the ADR 0064
"one stable output contract per stream" requirement proven from decoded frames.

## Finding 6: NVENC produces HDR10 for all three source types

Measured on an RTX 3080 Ti with `hevc_nvenc -profile:v main10`. All three cases
produced `hevc / yuv420p10le / bt2020nc / smpte2084 / bt2020` with mastering
display and MaxCLL/MaxFALL present:

| Source | Graph | GPU residency |
|---|---|---|
| PQ | `hwupload,setparams=…,scale_cuda=format=p010le` | stays on the GPU |
| HLG | software convert, then `format=p010le,hwupload_cuda,scale_cuda` | round trip |
| SDR | `hwdownload,format=<surface>,setparams(bt709),` convert, `hwupload_cuda` | round trip |

`setparams` works on CUDA surfaces, which is what lets the PQ case avoid a
download entirely.

Concatenating the three NVENC outputs into one stream again reports a single
signalling class across all 75 frames.

### Two hardware constraints the graphs must respect

- **`hwdownload` can only produce the surface's own software format.** An
  8-bit source in a CUDA surface must download as `nv12`; asking for `p010le`
  fails with `Invalid output format p010le for hwframe download`. A 10-bit
  source is the reverse. The format is therefore derived from the *source*
  pixel format, never from the profile's desired output depth.
- **`zscale` cannot convert from an unknown colourspace.** An untagged source
  fails with `code 3074: no path between colorspaces`. Untagged files are
  common, so the SDR-to-HDR10 chain always asserts its input tags first,
  falling back to BT.709 for anything the source did not carry.

## Finding 7: HDR10 survives overlays, subtitles, and HLS

The acceptance for `p8a-01` requires more than a bare transcode, so the full
shape was run against `hdr10_src.mkv`:

| Output | Graph | Result |
|---|---|---|
| HLS (fMP4) | `setparams`, `scale`, alpha `overlay` | `bt2020nc / smpte2084 / bt2020` + both metadata blocks |
| MPEG-TS | `setparams`, `scale`, alpha `overlay`, burned `subtitles` | same |

The alpha overlay was confirmed to actually composite rather than being silently
dropped: a pixel inside the overlay region reads `(61, 5, 0)` without it and
`(252, 0, 0)` with it.

## Finding 8: no hardware HDR graph candidate could be adopted

Milestone `p8b-02` names four candidate optimizations. `scripts/bench/hdr-graph-bench.sh`
runs them all and reports the ones a machine cannot measure rather than skipping
them silently. On the maintainer's machine (RTX 3080 Ti under WSL2):

| Candidate | Outcome |
|---|---|
| Fused libplacebo tone-map + scale | Measurable only on **llvmpipe**, so not evidence about a GPU |
| libplacebo peak detection on vs off | Same; the 2–6% difference observed is software noise |
| VAAPI/OpenCL bridge vs native `tonemap_vaapi` | **Unavailable** — no VAAPI device |
| AMF colour conversion / hardware memory | **Unavailable** — `libamfrt64.so.1` absent, no AMD hardware |

Measured 1080p HDR10 → SDR 720p with an alpha overlay (10 s of content):

```
software zscale+tonemap, then scale     elapsed=3.95  cpu=985%
sw tonemap -> cuda scale -> nvenc       elapsed=3.41  cpu=905%
fused libplacebo, peak_detect=true      elapsed=12.03 cpu=1299%
fused libplacebo, peak_detect=false     elapsed=11.36 cpu=1269%
```

4K HDR10 → SDR 1080p: software 9.77 s at 1533% CPU, NVENC 11.89 s at 1137% CPU.

The [native NVIDIA comparison](../../scripts/bench/nvenc-hdr.py) subsequently
measured both Vulkan candidates on Windows. The same Hable operator, overlay
and encoder ran in each case. Fusing tone mapping and scaling reduced elapsed
time on that adapter, with smaller gains at 720p and a measurable difference
between decoded pictures. Synthetic material alone cannot establish consistent
tone mapping across programmes. The current defaults stand. See milestone
`p8b-02` for the measurements. The AMD VAAPI and AMF comparisons remain
unmeasured and were removed from the required scope on 2026-12-27.

## Finding 9: SDR output was leaking stale HDR static metadata

Characterizing a real Dolby Vision file exposed a defect in the *existing*
HDR-to-SDR path, unrelated to Dolby Vision itself.

After tone-mapping an HDR source to BT.709, the mastering-display and
content-light side data survived the conversion and was written onto the SDR
output — measured identically for `libx264`, `libx265`, and `hevc_nvenc`. The
stream tags were correct (`bt709/bt709/bt709`) while the attached metadata still
claimed a 1000-nit BT.2020 grade, so a display would be told to expect HDR for
pictures that are not. ADR 0064 forbids exactly this: "A pipeline must never copy
source HDR metadata onto transformed SDR frames."

The fix is the `sidedata` filter rather than encoder-specific options such as
x264's `mastering-display=none`, because the metadata must be gone for hardware
encoders that have no equivalent option:

```
sidedata=mode=delete:type=MASTERING_DISPLAY_METADATA,
sidedata=mode=delete:type=CONTENT_LIGHT_LEVEL,
sidedata=mode=delete:type=DOVI_RPU_BUFFER,
sidedata=mode=delete:type=DOVI_METADATA
```

Verified to leave no HDR or Dolby Vision side data on the output for all three
encoders, and applied to every SDR tone-map path (software, CUDA/libplacebo,
VAAPI, QSV).

## Finding 10: Dolby Vision profile 8.1 behaves as the policy predicts

Characterized against a real 4K profile 8.1 HEVC file (a commercial recording,
so it is not committed; the gate takes its path from
`ERSATZRS_DOLBY_VISION_FIXTURE`).

ffprobe reports, and the ErsatzRS parser reproduces exactly:

```
dv_profile 8   dv_bl_signal_compatibility_id 1   rpu_present 1
el_present 0   bl_present 1   dv_level 6
```

Compatibility id 1 means the base layer is a conforming HDR10 signal, which the
stream confirms: `bt2020nc / smpte2084 / bt2020` with mastering-display and
MaxCLL/MaxFALL present. Both output contracts behave as ADR 0064 requires:

| Output | Result |
|---|---|
| SDR (`SdrBt709`) | `bt709/bt709/bt709`, no HDR side data, no DOVI record |
| HDR10 (`Hdr10Bt2020Pq`) | `bt2020nc/smpte2084/bt2020` with metadata kept, no DOVI record |

The Dolby Vision configuration record is absent from both outputs, which is
correct: neither output is Dolby Vision, so retaining its signalling would
describe a stream that no longer exists.

## Finding 11: Dolby Vision 8.1 with overlays, subtitles, seeking, and HLS

Run against the real profile 8.1 file, seeking 3 s in so the decode does not
start at a keyframe boundary:

| Output | Graph | Result |
|---|---|---|
| HDR10 MPEG-TS | seek, `setparams`, DV strip, scale, alpha overlay, burned subtitles | `bt2020nc/smpte2084/bt2020`, HDR10 metadata kept, no DOVI record, 69 frames |
| SDR MPEG-TS | seek, tonemap, SDR strip, scale, alpha overlay, burned subtitles | `bt709/bt709/bt709`, no HDR or DV side data at all |
| HDR10 HLS (fMP4) | `setparams`, DV strip, scale | `bt2020nc/smpte2084/bt2020`, no DOVI record |

The SDR case is the one worth noting: both strips apply, so a tone-mapped
Dolby Vision source carries neither its HDR10 static metadata nor its Dolby
Vision record — which is what ADR 0064 requires of an SDR output.

## Finding 12: Dolby Vision profile 7 can decode the base layer directly

A real dual-layer profile 7 HEVC file was used through the ignored
`real_profile_7_fixture_*` gates. The fixture is operator-supplied through
`ERSATZRS_DOLBY_VISION_PROFILE7_FIXTURE` and is never committed. The active
FFmpeg 9 runtime advertises `dovi_split`, and a one-frame decode first proved
that `-bsf:0 dovi_split=mode=bl` exposes the HDR10 base layer. A direct software
decode of the same exact HEVC Main 10/yuv420p10le input produced the same stable
base-layer output, so `dovi_split` is retained as a characterization oracle
rather than made an optional production dependency.

The production command builder accepts only compatibility id 6 with a complete
BL+EL+RPU record and exact progressive HEVC Main 10/yuv420p10le stream metadata.
Profile 7 decode is forced to software; hardware encode may still be used after
decode and upload. A missing flag, an older database row not yet rescanned, or
an imprecisely identified input stays visibly rejected.

Bounded runtime results with a 3-second seek, 1080p scaling, a drawvg overlay,
and a burned PGS subtitle:

| Output | Result |
|---|---|
| SDR MPEG-TS | `bt709/bt709/bt709`, no HDR or DOVI side data |
| HDR10 MPEG-TS | `bt2020nc/smpte2084/bt2020`, no DOVI record |
| HDR10 HLS (MPEG-TS segments) | `bt2020nc/smpte2084/bt2020`, no DOVI record |

The HLS gate writes six seconds to a temporary directory, probes the generated
playlist, and deletes the directory when the test ends.

## Finding 13: Profile 5 needs an output-specific RPU-aware operation

A public Profile 5 sample was characterized on native Windows with an RTX 3080
Ti. Profile 5 has no conventional HDR10 base layer: interpreting its decoded
P010 frames as ordinary BT.2020/PQ produces wrong colour. The working graph is
therefore an explicit conversion, not a generic HDR fallback:

1. Decode progressive HEVC Main 10/yuv420p10le on CUDA device zero.
2. Download P010, upload it to the Vulkan device derived from that same CUDA
   adapter, and let libplacebo consume the Dolby Vision RPU.
3. Read back RGBA for SDR or RGBA64 for HDR10. Use an explicit full-range RGB
   to limited-range BT.709 or BT.2020/PQ matrix and delete Dolby Vision side
   data. Tagging an implicit conversion as BT.709 can leave BT.601 samples
   in the picture. For example, solid red should encode as Y/Cb/Cr 63/102/240
   in 8-bit limited BT.709. The implicit conversion gave 81/90/240.
4. Encode the selected stable output contract with H.264 or HEVC NVENC.

Both outputs decoded with the expected signalling and no surviving Dolby Vision
record at sustained realtime speed on that one machine. ErsatzRS now models the
SDR/H.264 and HDR10/HEVC shapes as separate functional graph operations. Command
selection requires a positive proof of the exact operation for the selected
runtime identity and refuses the source when the operation is missing or
denied. A classified live graph failure is learned once and cannot trigger an
unproven wrong-colour respawn.

The persisted video stream must supply the HEVC profile alongside the Dolby
Vision record. Otherwise a file that passed the scanner's Main 10 check can
fail playback admission. On the HDR10 path, filtered audio runs in a separate
FFmpeg graph. When audio arrives first on a shared graph, FFmpeg 9 can skip
the video link's static metadata at encoder initialization. The HEVC stream
then reports the expected colour tags but lacks mastering and content light
records. The production check therefore inspects decoded frame side data as
well as the stream tags.

To reproduce the fixture, start with the public Dolby Vision OSS Media Kit
1080p24 Profile 5 colour pattern identified by digest in milestone `p8a-02`.
Keep the media outside the checkout. Repeat the compressed video and add an
audio track to exercise both filter outputs.

```bash
ffmpeg -stream_loop 17 -i pattern.mp4 -f lavfi -i anullsrc=r=48000:cl=stereo \
  -map 0:v -map 1:a -c:v copy -strict unofficial -c:a aac -t 180 input.mkv
```

Scan it in a disposable local movie library. Schedule the movie on the native
engine, with 720p NVENC H.264 SDR and HEVC Main 10 HDR10 in turn. Use
`mode=ts-legacy` and `mode=segmenter` on the respective channel URLs.
After opening the segmenter master, probe the session media playlist.
Run the [transport gate](../../scripts/e2e/README.md) with a long enough
capture to distinguish initial segment buffering from sustained delivery.

```bash
scripts/e2e/tsduck-playback-gate.sh --keep url "$STREAM_URL" 120
ffprobe -v error -select_streams v:0 -show_streams -show_frames -of json "$CAPTURE"
```

Check colour tags and side data throughout. Compare flat patches on decoded
frames to an independent software decode followed by RPU-aware libplacebo RGB
readback. Use BT.709 or BT.2020 coefficients for the limited-range reference.
See `p8a-02` for the native Windows results and their hardware boundary.

## What is not yet characterized

- Hardware HDR10 output remains unverified on QSV, VAAPI, AMF, VideoToolbox,
  RKMPP and V4L2M2M. All six use software HDR10 encoding and trigger an
  `Output Dynamic Range` health warning. Under
  [ADR 0064](../adr/0064-hdr-and-dolby-vision-input-output-contract.md),
  only VideoToolbox, RKMPP and V4L2M2M remain in the qualification plan.
- Dolby Vision passthrough and portable Profile 5 support beyond the measured
  NVIDIA configuration remain unproven.
