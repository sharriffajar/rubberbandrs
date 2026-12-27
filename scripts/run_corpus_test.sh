#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
LIB="$(pwd)/target/release/librubberband.so.2"
if [ ! -e "$LIB" ]; then
  echo "Missing $LIB — run: cargo build --release -p rubberbandrs-capi && ln -sf librubberband.so target/release/librubberband.so.2" >&2
  exit 1
fi

python3 - <<'PY'
import os, re, subprocess, tempfile, time

LIB = os.path.abspath("target/release/librubberband.so.2")
DATA_DIR = os.path.abspath("tests/data")
files = [
    ("speech_44k_stereo", os.path.join(DATA_DIR, "speech_44k_stereo.wav")),
    ("car_horn_48k_mono", os.path.join(DATA_DIR, "car-horn.wav")),
    ("demo_mixed_44k", os.path.join(DATA_DIR, "demo_mixed_44k.wav")),
]
configs = [
    ("tempo_1.25", "rubberband=tempo=1.25:pitch=1.0:formant=preserved"),
    ("tempo_0.75", "rubberband=tempo=0.75:pitch=1.0:formant=preserved"),
    ("pitch_+4st_fmt", "rubberband=tempo=1.0:pitch=1.259921:formant=preserved"),
    ("pitch_-5st_fmt", "rubberband=tempo=1.0:pitch=0.749154:formant=preserved"),
    ("combo_1.5t_+2st", "rubberband=tempo=1.5:pitch=1.122462:transients=crisp:phase=laminar"),
]

def run_ffmpeg(inp, outp, af, preload=False):
    env = os.environ.copy()
    if preload:
        env["LD_PRELOAD"] = LIB
    t0 = time.perf_counter()
    p = subprocess.run(
        ["ffmpeg", "-y", "-i", inp, "-af", af, "-f", "wav", outp],
        env=env, capture_output=True, text=True,
    )
    dt = (time.perf_counter() - t0) * 1000.0
    if p.returncode != 0:
        raise RuntimeError(p.stderr[-400:])
    dur = float(subprocess.check_output(
        ["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", outp],
        text=True,
    ).strip())
    vd = subprocess.run(
        ["ffmpeg", "-i", outp, "-af", "volumedetect", "-f", "null", "-"],
        capture_output=True, text=True,
    ).stderr
    mean_m = re.search(r"mean_volume:\s*([-\d.]+)\s*dB", vd)
    max_m = re.search(r"max_volume:\s*([-\d.]+)\s*dB", vd)
    return dur, float(mean_m.group(1)), float(max_m.group(1)), dt

print(f"{'File':<19} {'Config':<16} {'Dur(C/R)':>15} {'RMS dB(C/R)':>15} {'Peak dB(C/R)':>14} {'ms(C/R)':>13}")
print("-" * 97)
ok = 0
total = 0
with tempfile.TemporaryDirectory(prefix="rb_corpus_") as tmp:
    for fname, fpath in files:
        for cname, af in configs:
            total += 1
            cd, cm, cp, ct = run_ffmpeg(fpath, os.path.join(tmp, f"{fname}_{cname}_c.wav"), af, False)
            rd, rm, rp, rt = run_ffmpeg(fpath, os.path.join(tmp, f"{fname}_{cname}_r.wav"), af, True)
            print(f"{fname:<19} {cname:<16} {cd:6.3f}/{rd:6.3f}s {cm:6.1f}/{rm:6.1f}  {cp:6.1f}/{rp:6.1f} {ct:5.0f}/{rt:5.0f}")
            if abs(cd - rd) < 0.05 and abs(cm - rm) < 3.5 and rp <= 0.1:
                ok += 1
print(f"\nREAL CORPUS MATRIX: {ok}/{total} PASSED")
if ok != total:
    raise SystemExit(1)
PY
