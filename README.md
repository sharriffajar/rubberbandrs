# rubberbandrs

**Pure-Rust audio time-stretching and pitch-shifting engine** targeting drop-in `librubberband.so.2` C ABI compatibility for FFmpeg (`af_rubberband`), DAWs, and podcast/video pipelines — eliminating `libfftw3.so.3`, `libsamplerate.so.0`, and `libstdc++.so.6`.

- **Design Doc:** [docs/designs/rubberband_pure_rust_engine.md](docs/designs/rubberband_pure_rust_engine.md)
- **Roadmap:** [docs/ROADMAP.md](docs/ROADMAP.md)
- **Locked ABI Symbols:** [docs/abi_symbols_lock.txt](docs/abi_symbols_lock.txt) (31/31 `rubberband_*` C symbols)
- **License:** Dual-licensed under MIT or Apache-2.0.

## Highlights (`v0.1.0`)

- **Drop-in `librubberband.so.2`**: Exact 31/31 C symbol lock, `DT_NEEDED` only `libgcc_s`, `libm`, `libc`, `ld-linux-x86-64`.
- **Pure-Rust DSP (`#![forbid(unsafe_code)]`)**: `f64` split-even/odd Real FFT (`RealFftPlan`), 75% overlap Hann/Blackman-Harris STFT, Laroche-Dolson peak-based identity phase locking (`Laminar`/`Independent`), scale-invariant spectral-flux transient detection, 2-pass offline onset map (`study` → `process`), `SmoothingOn`, `EngineFiner` (`4096` FFT), in-place cepstral formant preservation (`0.856` vs `0.611` envelope correlation on +4st vocal), and pre-allocated windowed-sinc resampler.
- **Throughput vs System C `/lib/x86_64-linux-gnu/librubberband.so.2`** (3.0s @ 44100 Hz, `tempo=1.25`):
  - `1ch`: **`70.1 ms (42.8× RT)`** vs `112.6 ms (26.6×)` (**`1.61×` faster**)
  - `2ch`: **`131.2 ms (22.9× RT)`** vs `195.0 ms (15.4×)` (**`1.49×` faster**)
  - `6ch`: **`389.9 ms (7.7× RT)`** vs `541.2 ms (5.5×)` (**`1.39×` faster**)
- **Accuracy**: `12/12` differential parity cases pass (`+0` sample duration error, `<= 1.1 cent` pitch error, `1.42` sine crest factor), `8/8` C ABI hardening checks pass.
- **Tiny WASM Playground**: `rubberbandrs_web_bg.wasm` is **`74 KB`** with drag & drop audio, live streaming playback, A/B comparison, dual waveforms, and WAV export (`web/index.html`).

## Quick Start

### Drop-in FFmpeg `LD_PRELOAD`

```bash
cargo build --release -p rubberbandrs-capi
ln -sf librubberband.so target/release/librubberband.so.2
LD_PRELOAD=./target/release/librubberband.so.2 ffmpeg -y -i input.wav \
  -af "rubberband=tempo=1.25:pitch=1.0:formant=preserved" output.wav
```

### Build WASM Studio Playground

```bash
./scripts/build_wasm.sh
python3 -m http.server 8080 -d web
```

### Run Differential Parity & Benchmarks

```bash
cargo test --workspace
cargo run --release -p rubberbandrs-diff-test
```

## Workspace Structure

- **`crates/rubberbandrs`**: Public facade crate (`#![forbid(unsafe_code)]`).
- **`crates/rubberbandrs-core`**: Pure-Rust STFT phase vocoder, RFFT, transient detector, formant preservation, and resampler (`#![forbid(unsafe_code)]`).
- **`crates/rubberbandrs-capi`**: Drop-in `librubberband.so.2` C ABI layer (`cdylib` + `rlib`, `SONAME librubberband.so.2`). All `unsafe` code is isolated here with `catch_unwind` and null-pointer guards.
- **`crates/rubberbandrs-web`**: `wasm-bindgen` bindings and live streaming stretcher (`#![forbid(unsafe_code)]`).
- **`crates/rubberbandrs-diff-test`**: Dev-only differential harness comparing `rubberbandrs` against system `librubberband.so.2` (`target/diff-report/report.html`).
