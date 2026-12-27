# Roadmap rubberbandrs

Status per 2026-12-27. Versi workspace target awal `0.1.0` (pra-rilis).

Legenda:

- `[x]` selesai dan sudah diverifikasi
- `[ ]` belum selesai atau sengaja ditunda

## Fase 0: Fondasi, Kontrak ABI & Differential Test Harness

- [x] **Audit simbol C API sistem `librubberband.so.2`** : seluruh **31 simbol C `rubberband_*`** dari `/lib/x86_64-linux-gnu/librubberband.so.2` dikunci di [abi_symbols_lock.txt](abi_symbols_lock.txt). FFmpeg lokal terkonfirmasi built dengan `--enable-librubberband`.
- [x] **Dokumen arsitektur & desain** : [rubberband_pure_rust_engine.md](designs/rubberband_pure_rust_engine.md) memetakan trust boundary, phase vocoder STFT, eliminasi `libfftw3`/`libsamplerate`/`libstdc++`, dan rencana parity akustik.
- [x] **Skeleton workspace 4 crate inti** : `rubberbandrs-core` (`#![forbid(unsafe_code)]`), `rubberbandrs-capi` (`cdylib` + `rlib`, target `SONAME librubberband.so.2`), `rubberbandrs-diff-test`, dan facade `rubberbandrs`.
- [x] **Verifikasi enum option flags & probe `dlopen`** : konstanta `RubberBandOption*` diverifikasi terhadap `ffmpeg -h filter=rubberband` (`rubberband-c.h`) di `crates/rubberbandrs-core/src/options.rs` + [scripts/dlopen_probe.c](../scripts/dlopen_probe.c) (`/proc/self/maps`, terverifikasi tanpa `libfftw3`, `libsamplerate`, `libstdc++`).

## Fase 1: Engine Phase Vocoder Inti (`rubberbandrs-core`)

- [x] **Pure-Rust STFT & Overlap-Add (OLA)** : window Hann/BlackmanHarris, FFT radix-2 pure-Rust (`fft.rs`, zero `libfftw3`), phase unwrapping, instantaneous frequency estimation, dan channel phase-locking (laminar/independent).
- [x] **Transient detection & phase reset** : deteksi onset berbasis spectral flux (`Compound` / `Percussive` / `Soft`) untuk mencegah smearing drum/konsonan pada mode `TransientsCrisp` / `Mixed`.
- [x] **Pitch shifting & formant preservation** : kombinasi time-stretch + windowed-sinc resampler pure-Rust (`resampler.rs`, zero `libsamplerate`) serta cepstral spectral envelope liftering untuk `FormantPreserved`.
- [x] **Mode 2-pass offline (`study` -> `process`) dan real-time streaming** (`available` / `retrieve` / `get_latency` / `get_preferred_start_pad`).

## Fase 2: Drop-In `librubberband.so.2` & Validasi FFmpeg `LD_PRELOAD`

- [x] **Ekspor penuh 31 simbol C `rubberband_*`** di `crates/rubberbandrs-capi` (`SONAME librubberband.so.2`, seluruh `unsafe` terkarantina + `catch_unwind`, `DT_NEEDED` hanya `libgcc_s`/`libm`/`libc`/`ld-linux-x86-64`). Exact 31/31 match terhadap [abi_symbols_lock.txt](abi_symbols_lock.txt).
- [x] **Corpus parity akustik (`rubberbandrs-diff-test`)** : 12/12 kasus lulus (sine tone, harmonic chord, drum loop, vocal formant, sweep, offline 2-pass, rasio ekstrem `0.5x` s.d. `2.0x` tempo, `-12` s.d. `+12` semitone) dengan error durasi `+0` sampel dan error pitch `<= 1.1` cent.
- [x] **Laporan diff HTML interaktif** : `target/diff-report/report.json` + `target/diff-report/report.html` dengan ringkasan pitch-accuracy error (cent), duration error (sampel), crest factor, RMS, dan benchmark C vs Rust.
- [x] **Smoke test live FFmpeg `LD_PRELOAD`** : `LD_PRELOAD=./target/release/librubberband.so.2 ffmpeg -i /tmp/rb_in.wav -af "rubberband=tempo=1.25:pitch=1.0:formant=preserved" /tmp/rb_out_rust.wav` (`dur: 1.600000s` exact) serta uji `tempo=0.8:pitch=1.5:formant=preserved` (`dur: 2.500000s`).
- [x] **Hardening & edge cases** : 8/8 pemeriksaan C ABI lulus (null pointer di 31 fungsi, `channels = 0` / `999`, `sample_rate = 0`, rasio `NaN`/`Inf`/negatif, buffer kosong, double `reset`, `delete(NULL)`, tanpa panic).

## Fase 3: Performa CPU & Audio Real-Time

- [x] **Zero-allocation hot path** pada `rubberband_process` & `rubberband_retrieve` memakai ring buffer + scratch FFT + resampler yang dipra-alokasi saat `rubberband_new`.
- [x] **Benchmark throughput multi-channel** (3.0s @ 44100 Hz, tempo=1.25) melawan `/lib/x86_64-linux-gnu/librubberband.so.2`: `1ch` `67.1 ms (44.7x)` vs C `141.3 ms (21.2x)` (`2.10x`), `2ch` `112.8 ms (26.6x)` vs C `208.4 ms (14.4x)` (`1.85x`), `6ch` `358.7 ms (8.4x)` vs C `554.2 ms (5.4x)` (`1.54x`).

## Opsional & Rilis (`crates.io` / `nvm.web.id`)

- [x] **WASM Time-Stretch & Pitch Playground (`crates/rubberbandrs-web`, `web/`)** : drag audio file / built-in demo, geser tempo & semitone live di browser (`rubberbandrs_web_bg.wasm` hanya **74 KB**), dengan dual waveform, playback A/B, dan download WAV. Build via [build_wasm.sh](../scripts/build_wasm.sh).
- [ ] **CI & rilis lintas platform** : GitHub Actions, `cargo-deny`, biner prebuilt `librubberband.so.2`, publikasi **crates.io**.
- [ ] **Integrasi ke ekosistem NVM** : halaman `nvm.web.id/rubberbandrs/` dan pembaruan node `flt-rubberband` di `/notes/ffmpeg-rust-rewrite-map/` dari *True Blindspot* ke *NVM Lab Shipped [C-ABI Drop-In]*.
