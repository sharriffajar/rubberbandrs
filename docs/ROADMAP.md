# Roadmap rubberbandrs

Status per 2026-12-27. Versi workspace target awal `0.1.0` (pra-rilis).

Legenda:

- `[x]` selesai dan sudah diverifikasi
- `[ ]` belum selesai atau sengaja ditunda

## Fase 0: Fondasi, Kontrak ABI & Differential Test Harness

- [x] **Audit simbol C API sistem `librubberband.so.2`** : seluruh **31 simbol C `rubberband_*`** dari `/lib/x86_64-linux-gnu/librubberband.so.2` dikunci di [abi_symbols_lock.txt](abi_symbols_lock.txt). FFmpeg lokal terkonfirmasi built dengan `--enable-librubberband`.
- [x] **Dokumen arsitektur & desain** : [rubberband_pure_rust_engine.md](designs/rubberband_pure_rust_engine.md) memetakan trust boundary, phase vocoder STFT, eliminasi `libfftw3`/`libsamplerate`/`libstdc++`, dan rencana parity akustik.
- [x] **Skeleton workspace 4 crate inti** : `rubberbandrs-core` (`#![forbid(unsafe_code)]`), `rubberbandrs-capi` (`cdylib` + `rlib`, target `SONAME librubberband.so.2`), `rubberbandrs-diff-test`, dan facade `rubberbandrs`.
- [ ] **Verifikasi enum option flags & probe `dlopen`** : kunci konstanta `RubberBandOption*` (`ProcessRealTime`, `TransientsCrisp`, `DetectorCompound`, `PhaseLaminar`, `FormantPreserved`, `PitchHighQuality`, dll.) terhadap header `rubberband-c.h` + `scripts/dlopen_probe.c` (`/proc/self/maps`, tanpa `libfftw3`, `libsamplerate`, `libstdc++`).

## Fase 1: Engine Phase Vocoder Inti (`rubberbandrs-core`)

- [ ] **Pure-Rust STFT & Overlap-Add (OLA)** : window Hann/BlackmanHarris, FFT pure-Rust (zero `libfftw3`), phase unwrapping, instantaneous frequency estimation, dan channel phase-locking (laminar/independent).
- [ ] **Transient detection & phase reset** : deteksi onset berbasis spectral flux (`Compound` / `Percussive` / `Soft`) untuk mencegah smearing drum/konsonan pada mode `TransientsCrisp` / `Mixed`.
- [ ] **Pitch shifting & formant preservation** : kombinasi time-stretch + pure-Rust resampling (sinergi dengan `soxrrs-core`, zero `libsamplerate`) serta cepstral spectral envelope flattening untuk `FormantPreserved`.
- [ ] **Mode 2-pass offline (`study` -> `process`) dan real-time streaming** (`available` / `retrieve` / `get_latency` / `get_preferred_start_pad`).

## Fase 2: Drop-In `librubberband.so.2` & Validasi FFmpeg `LD_PRELOAD`

- [ ] **Ekspor penuh 31 simbol C `rubberband_*`** di `crates/rubberbandrs-capi` (`SONAME librubberband.so.2`, seluruh `unsafe` terkarantina, `DT_NEEDED` hanya `libc`/`libm`/`libgcc_s`).
- [ ] **Corpus parity akustik (`rubberbandrs-diff-test`)** : sine tone, harmonic chord, drum loop (transient sharpness), vocal speech (formant shift), sweep, dan rasio ekstrem (`0.5x` s.d. `2.0x` tempo, `-12` s.d. `+12` semitone).
- [ ] **Laporan diff HTML interaktif** : `report.json` + `report.html` dengan spectrogram, pitch-accuracy error (cent), duration error (sampel), dan transient crest factor C vs Rust.
- [ ] **Smoke test live FFmpeg `LD_PRELOAD`** : `LD_PRELOAD=./target/release/librubberband.so.2 ffmpeg -i in.wav -af "rubberband=tempo=1.25:pitch=1.0:formant=preserved" out.wav`.
- [ ] **Hardening & fuzzing** : rasio ekstrem, `channels = 0` / besar, null pointer seluruh fungsi C ABI, buffer kosong, double `delete`/`reset`, tanpa panic/OOM.

## Fase 3: Performa CPU & Audio Real-Time

- [ ] **Zero-allocation hot path** pada `rubberband_process` & `rubberband_retrieve` memakai ring buffer + scratch FFT yang dipra-alokasi saat `rubberband_new`.
- [ ] **Benchmark throughput multi-channel** (`1ch`, `2ch`, `6ch`) pada mode real-time & offline dibandingkan langsung terhadap `/lib/x86_64-linux-gnu/librubberband.so.2`.

## Opsional & Rilis (`crates.io` / `nvm.web.id`)

- [ ] **WASM Time-Stretch & Pitch Playground (`crates/rubberbandrs-web`, `web/`)** : drag audio file, geser tempo & semitone live di browser di `https://nvm.web.id/rubberbandrs/studio/`.
- [ ] **CI & rilis lintas platform** : GitHub Actions, `cargo-deny`, biner prebuilt `librubberband.so.2`, publikasi **crates.io**.
- [ ] **Integrasi ke ekosistem NVM** : halaman `nvm.web.id/rubberbandrs/` dan pembaruan node `flt-rubberband` di `/notes/ffmpeg-rust-rewrite-map/` dari *True Blindspot* ke *NVM Lab Shipped [C-ABI Drop-In]*.
