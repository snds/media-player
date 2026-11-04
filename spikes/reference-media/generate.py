#!/usr/bin/env python3
"""Makes the synthetic rows of research/reference-media/manifest.csv.

Everything here is computer-generated: test patterns, sine tones and a few
subtitle cues. No third-party picture or sound. Files land in build/, which git
ignores. Each file is about 2 seconds at 720p unless the case needs otherwise.

Usage:
    generate.py            make every synthetic row
    generate.py ID [ID..]  make those rows only (manifest ids)

Tools: ffmpeg (Homebrew's GPL build, as the SRV-002 spike did; it only makes test
files and nothing ships). The Dolby Vision rows also need dovi_tool and mkvmerge
from ../server-media/scripts/get-dv-tools.sh, allowed as test-only by DR-51. A row
whose tool is missing is reported as "skipped".
"""
import csv
import json
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
MANIFEST = ROOT / "research/reference-media/manifest.csv"
BUILD = HERE / "build"
WORK = BUILD / "_work"
TOOLS = HERE.parent / "server-media/build/tools"
DOVI = TOOLS / "dovi_tool-src/target/release/dovi_tool"
MKVMERGE = TOOLS / "mkvtoolnix/MacOS/mkvmerge"
ASSETS = TOOLS / "dovi_tool-src/assets"
FONT = ASSETS / "NotoSans-Regular.ttf"

SECS = 2
FPS = "24000/1001"
FRAMES = 48
LOG = ["-y", "-v", "error"]
BT2020 = ["-color_primaries", "bt2020", "-colorspace", "bt2020nc"]
X265_QUIET = "log-level=error:keyint=24:min-keyint=24:scenecut=0:no-open-gop=1"
MASTER = ("master-display=G(13250,34500)B(7500,3000)R(34000,16000)WP(15635,16450)"
          "L(10000000,1):max-cll=1000,400")


class Missing(Exception):
    pass


def run(*args):
    subprocess.run([str(a) for a in args], check=True, capture_output=True, text=True)


def ffmpeg(*args):
    run("ffmpeg", *LOG, *args)


def video(size="1280x720", rate=FPS, secs=SECS):
    return ["-f", "lavfi", "-i", f"testsrc2=s={size}:r={rate}:d={secs}"]


def tone(layout="stereo", secs=SECS, rate=48000):
    return ["-f", "lavfi", "-i",
            f"sine=f=440:r={rate}:d={secs},aformat=channel_layouts={layout}"]


def v_h264(depth=8):
    pix = "yuv420p" if depth == 8 else "yuv420p10le"
    return ["-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", pix]


def v_hevc(depth=10, params=""):
    pix = "yuv420p" if depth == 8 else "yuv420p10le"
    x = X265_QUIET + (":" + params if params else "")
    return ["-c:v", "libx265", "-preset", "ultrafast", "-pix_fmt", pix, "-x265-params", x]


def plain_video(out, codec_args, extra=()):
    ffmpeg(*video(), *codec_args, *extra, out)


def audio_case(out, layout, codec_args):
    ffmpeg(*video(size="320x180"), *tone(layout), "-c:v", "libx264", "-preset", "ultrafast",
           "-pix_fmt", "yuv420p", *codec_args, out)


SRT = """1
00:00:00,200 --> 00:00:01,800
Reference media subtitle cue.

"""
VTT = """WEBVTT

00:00.200 --> 00:01.800
Reference media subtitle cue.

"""
ASS = """[Script Info]
ScriptType: v4.00+
PlayResX: 1280
PlayResY: 720

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Default,Noto Sans,48,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,0,2,10,10,10,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
Dialogue: 0,0:00:00.20,0:00:01.80,Default,,0,0,0,,{\\an8}Styled reference cue with an attached font.
"""
SCC = """Scenarist_SCC V1.0

00:00:00:12\t9420 9420 94ae 94ae 9470 9470 5245 4620 4d45 4449 4120 4345 4120 3630 382e 942f 942f

00:00:01:20\t942c 942c
"""


def sub_file(name, text):
    WORK.mkdir(parents=True, exist_ok=True)
    p = WORK / name
    p.write_text(text)
    return p


def base_av():
    return [*video(), *tone()]


def base_codecs():
    return [*v_h264(), "-c:a", "aac"]


def sub_mkv(out, name, text, *extra):
    s = sub_file(name, text)
    ffmpeg(*base_av(), "-i", s, "-map", "0", "-map", "1", "-map", "2", *base_codecs(),
           "-c:s", "copy", *extra, out)


def pgs_source():
    sup = WORK / "cue.sup"
    WORK.mkdir(parents=True, exist_ok=True)
    run(sys.executable, "-I", HERE / "make_pgs.py", sup, SECS)
    return sup


def need_dv_tools():
    for t in (DOVI, MKVMERGE):
        if not t.exists():
            raise Missing(f"{t.name} not built; run ../server-media/scripts/get-dv-tools.sh")


def hdr_base(name, trc="smpte2084", extra=MASTER):
    """A raw 10-bit HEVC base layer, flagged with the given transfer."""
    WORK.mkdir(parents=True, exist_ok=True)
    p = WORK / f"{name}.hevc"
    if not p.exists():
        cp = {"smpte2084": 9, "arib-std-b67": 9}[trc]
        tr = {"smpte2084": 16, "arib-std-b67": 18}[trc]
        ffmpeg(*video(), *v_hevc(10, f"colorprim={cp}:transfer={tr}:colormatrix=9:{extra}"
                                 if extra else f"colorprim={cp}:transfer={tr}:colormatrix=9"),
               "-f", "hevc", p)
    return p


def dv_generated(out, profile, base, mp4=False):
    need_dv_tools()
    cfg = WORK / f"gen_{profile}.json"
    cfg.write_text(json.dumps({
        "profile": profile, "cm_version": "V40", "length": FRAMES,
        "level6": {"max_display_mastering_luminance": 1000,
                   "min_display_mastering_luminance": 1,
                   "max_content_light_level": 1000,
                   "max_frame_average_light_level": 400}}))
    rpu = WORK / f"rpu_{profile}.bin"
    run(DOVI, "generate", "-j", cfg, "-o", rpu)
    inj = WORK / f"inj_{profile}.hevc"
    run(DOVI, "inject-rpu", "-i", base, "--rpu-in", rpu, "-o", inj)
    mkv = out if not mp4 else WORK / f"inj_{profile}.mkv"
    run(MKVMERGE, "-q", "-o", mkv, "--default-duration", f"0:{FPS}p", inj)
    if mp4:
        ffmpeg("-i", mkv, "-map", "0:v:0", "-c:v", "copy", "-tag:v", "hvc1",
               "-strict", "unofficial", out)


def dv_p7(out, kind):
    """Dual-layer P7 plumbing stream, built the way the SRV-003 spike built it.

    Not real P7: the enhancement layer is a test pattern and the metadata is one
    upstream sample repeated. A P7 player would not show a sensible picture.
    """
    need_dv_tools()
    base = hdr_base("hdr10_base")
    el = WORK / "el_quarter.hevc"
    if not el.exists():
        ffmpeg(*video(size="640x360"), *v_hevc(10), "-f", "hevc", el)
    sample = (ASSETS / f"tests/{kind}_orig.bin").read_bytes()
    rpu = WORK / f"{kind}_rpu.bin"
    rpu.write_bytes(sample * FRAMES)
    el_rpu = WORK / f"{kind}_el.hevc"
    run(DOVI, "inject-rpu", "-i", el, "--rpu-in", rpu, "-o", el_rpu)
    dual = WORK / f"{kind}_p7.hevc"
    run(DOVI, "mux", "--bl", base, "--el", el_rpu, "-o", dual)
    run(MKVMERGE, "-q", "-o", out, "--default-duration", f"0:{FPS}p", dual)


def hdr10plus(out):
    meta = ASSETS / "tests/hdr10plus_metadata.json"
    if not meta.exists():
        raise Missing("hdr10plus sample JSON not found; run get-dv-tools.sh")
    # Only build a file if this x265 was compiled with HDR10+ support.
    ffmpeg(*video(), *v_hevc(10, f"colorprim=9:transfer=16:colormatrix=9:{MASTER}:dhdr10-info={meta}"),
           out)


def broken_index_mp4(out):
    tmp = WORK / "whole.mp4"
    WORK.mkdir(parents=True, exist_ok=True)
    ffmpeg(*base_av(), *base_codecs(), tmp)
    data = bytearray(tmp.read_bytes())
    at = data.find(b"moov")
    data[at:at + 4] = b"xxxx"
    Path(out).write_bytes(bytes(data))


def truncated_mkv(out):
    tmp = WORK / "whole.mkv"
    WORK.mkdir(parents=True, exist_ok=True)
    ffmpeg(*base_av(), *base_codecs(), tmp)
    data = tmp.read_bytes()
    Path(out).write_bytes(data[: int(len(data) * 0.7)])


def no_cues_mkv(out):
    need_dv_tools()
    tmp = WORK / "for_nocues.mkv"
    WORK.mkdir(parents=True, exist_ok=True)
    ffmpeg(*base_av(), *base_codecs(), tmp)
    run(MKVMERGE, "-q", "-o", out, "--no-cues", tmp)


def high_bitrate(out):
    ffmpeg(*video(size="1920x1080", secs=1), "-vf", "noise=alls=100:allf=t",
           "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
           "-b:v", "120M", "-minrate", "120M", "-maxrate", "120M", "-bufsize", "120M",
           "-x264-params", "nal-hrd=cbr:force-cfr=1", "-c:a", "none", "-f", "mpegts", out)


def vfr(out):
    ffmpeg(*video(rate="24"), "-vf", "setpts='if(lt(N,24),N/24/TB,(N*2-24)/24/TB)'",
           "-fps_mode", "vfr", *v_h264(), out)


def fps(out, rate):
    ffmpeg(*video(rate=rate), *v_h264(), "-g", "24", out)


def sidecar(out, text):
    Path(out).write_text(text)


RECIPES = {
    # Video codecs
    "h264_8": lambda o: plain_video(o, v_h264(8)),
    "h264_10": lambda o: plain_video(o, v_h264(10)),
    "hevc_main": lambda o: plain_video(o, v_hevc(8)),
    "hevc_main10": lambda o: plain_video(o, v_hevc(10)),
    "av1_8": lambda o: plain_video(o, ["-c:v", "libsvtav1", "-preset", "12", "-pix_fmt", "yuv420p"]),
    "av1_10": lambda o: plain_video(o, ["-c:v", "libsvtav1", "-preset", "12", "-pix_fmt", "yuv420p10le"]),
    "vp9_p0": lambda o: plain_video(o, ["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-pix_fmt", "yuv420p"]),
    "vp9_p2": lambda o: plain_video(o, ["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-pix_fmt", "yuv420p10le", "-profile:v", "2"]),
    "mpeg2": lambda o: plain_video(o, ["-c:v", "mpeg2video", "-pix_fmt", "yuv420p", "-b:v", "4M"]),
    # HDR
    "hdr10": lambda o: ffmpeg(*video(), *v_hevc(10, f"colorprim=9:transfer=16:colormatrix=9:{MASTER}"), o),
    "hlg": lambda o: ffmpeg(*video(), *v_hevc(10, "colorprim=9:transfer=18:colormatrix=9"), o),
    "hdr10plus": hdr10plus,
    "dv_p5": lambda o: dv_generated(o, "5", hdr_base("p5_base", extra="")),
    "dv_p5_mp4": lambda o: dv_generated(o, "5", hdr_base("p5_base", extra=""), mp4=True),
    "dv_p81": lambda o: dv_generated(o, "8.1", hdr_base("hdr10_base")),
    "dv_p81_mp4": lambda o: dv_generated(o, "8.1", hdr_base("hdr10_base"), mp4=True),
    "dv_p84": lambda o: dv_generated(o, "8.4", hdr_base("hlg_base", trc="arib-std-b67", extra="")),
    "dv_p7_fel": lambda o: dv_p7(o, "fel"),
    "dv_p7_mel": lambda o: dv_p7(o, "mel"),
    # Audio
    "aac": lambda o: audio_case(o, "5.1", ["-c:a", "aac"]),
    "ac3": lambda o: audio_case(o, "5.1", ["-c:a", "ac3"]),
    "eac3": lambda o: audio_case(o, "5.1", ["-c:a", "eac3"]),
    "truehd": lambda o: audio_case(o, "5.1", ["-c:a", "truehd", "-strict", "experimental"]),
    "dts": lambda o: audio_case(o, "5.1", ["-c:a", "dca", "-strict", "experimental"]),
    "flac_mc": lambda o: audio_case(o, "7.1", ["-c:a", "flac"]),
    "opus_mc": lambda o: audio_case(o, "5.1", ["-c:a", "libopus", "-mapping_family", "1"]),
    "mp3": lambda o: audio_case(o, "stereo", ["-c:a", "libmp3lame"]),
    "pcm_71": lambda o: audio_case(o, "7.1", ["-c:a", "pcm_s24le"]),
    "alac": lambda o: audio_case(o, "stereo", ["-c:a", "alac"]),
    # Subtitles
    "srt": lambda o: sub_mkv(o, "cue.srt", SRT),
    "webvtt": lambda o: sub_mkv(o, "cue.vtt", VTT),
    "ass_font": lambda o: ass_with_font(o),
    "pgs": lambda o: pgs(o),
    "vobsub": lambda o: bitmap(o, "dvdsub", []),
    "dvb": lambda o: bitmap(o, "dvbsub", ["-f", "mpegts"]),
    "mov_text": lambda o: mov_text(o),
    "cea608_scc": lambda o: sidecar(o, SCC),
    "forced": lambda o: sub_mkv(o, "cue.srt", SRT, "-disposition:s:0", "forced"),
    "sdh": lambda o: sub_mkv(o, "cue.srt", SRT, "-disposition:s:0", "hearing_impaired"),
    # Containers and edge cases
    "mkv": lambda o: ffmpeg(*base_av(), *base_codecs(), o),
    "mp4": lambda o: ffmpeg(*base_av(), *base_codecs(), "-movflags", "+faststart", o),
    "ts": lambda o: ffmpeg(*base_av(), *v_h264(), "-c:a", "ac3", o),
    "fps_23976": lambda o: fps(o, "24000/1001"),
    "fps_24": lambda o: fps(o, "24"),
    "fps_25": lambda o: fps(o, "25"),
    "fps_2997": lambda o: fps(o, "30000/1001"),
    "fps_50": lambda o: fps(o, "50"),
    "fps_5994": lambda o: fps(o, "60000/1001"),
    "vfr": vfr,
    "broken_moov": broken_index_mp4,
    "truncated": truncated_mkv,
    "no_cues": no_cues_mkv,
    "high_bitrate": high_bitrate,
    "version_4k": lambda o: ffmpeg(*video(size="3840x2160", secs=1), *tone(secs=1), *v_hevc(10), "-c:a", "aac", o),
    "version_1080": lambda o: ffmpeg(*video(size="1920x1080", secs=1), *tone(secs=1), *v_h264(), "-c:a", "aac", o),
    "part_1": lambda o: ffmpeg(*base_av(), *base_codecs(), o),
    "part_2": lambda o: ffmpeg(*base_av(), *base_codecs(), o),
}


def ass_with_font(out):
    s = sub_file("cue.ass", ASS)
    if not FONT.exists():
        raise Missing("attachment font not found; run get-dv-tools.sh")
    ffmpeg(*base_av(), "-i", s, "-map", "0", "-map", "1", "-map", "2", *base_codecs(),
           "-c:s", "copy", "-attach", FONT, "-metadata:s:t", "mimetype=font/ttf", out)


def pgs(out):
    sup = pgs_source()
    ffmpeg(*base_av(), "-i", sup, "-map", "0", "-map", "1", "-map", "2", *base_codecs(),
           "-c:s", "copy", out)


def bitmap(out, encoder, extra):
    sup = pgs_source()
    ffmpeg(*base_av(), "-i", sup, "-map", "0", "-map", "1", "-map", "2", *base_codecs(),
           "-c:s", encoder, *extra, out)


def mov_text(out):
    s = sub_file("cue.srt", SRT)
    ffmpeg(*base_av(), "-i", s, "-map", "0", "-map", "1", "-map", "2", *base_codecs(),
           "-c:s", "mov_text", out)


def main():
    wanted = set(sys.argv[1:])
    if not shutil.which("ffmpeg"):
        sys.exit("ffmpeg is not on PATH")
    BUILD.mkdir(exist_ok=True)
    WORK.mkdir(exist_ok=True)
    rows = list(csv.DictReader(MANIFEST.open(newline="")))
    made = skipped = failed = 0
    for row in rows:
        recipe = row["recipe"]
        if not recipe or (wanted and row["id"] not in wanted):
            continue
        out = BUILD / row["file"]
        out.parent.mkdir(parents=True, exist_ok=True)
        try:
            RECIPES[recipe](out)
            print(f"made     {row['id']}  {row['file']}  {out.stat().st_size // 1024} KB")
            made += 1
        except Missing as e:
            print(f"skipped  {row['id']}: {e}")
            skipped += 1
        except subprocess.CalledProcessError as e:
            msg = (e.stderr or "").strip().splitlines()
            print(f"FAILED   {row['id']}: {msg[-1] if msg else e}")
            failed += 1
    print(f"made {made}, skipped {skipped}, failed {failed}")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
