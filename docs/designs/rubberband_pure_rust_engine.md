# Desain Arsitektur `rubberbandrs`: Pure-Rust Drop-In `librubberband.so.2`

Status: **Draft Awal (2026-12-27)**
Target SONAME: **`librubberband.so.2`**
Konsumen utama: FFmpeg (`libavfilter/af_rubberband.c`, `--enable-librubberband`), editor podcast, DAW, dan pipeline video speed-ramping.

## 1. Tujuan & Nilai Strategis

`librubberband` adalah salah satu **True Blindspot** di ekosistem audio Rust: pustaka C++ yang dipakai luas di FFmpeg untuk time-stretching dan pitch-shifting, sekaligus membawa **tiga dependensi berat sekaligus**:

- `libfftw3.so.3` (FFT C)
- `libsamplerate.so.0` (resampler C)
- `libstdc++.so.6` (runtime C++)

`rubberbandrs` menggantikan antarmuka C `librubberband.so.2` secara drop-in (`LD_PRELOAD`), menyisakan hanya `libc`, `libm`, dan `libgcc_s` di `DT_NEEDED`, dengan seluruh inti DSP berada di `#![forbid(unsafe_code)]`.

## 2. Struktur Workspace (4 Crate)

| Crate | Trust Boundary | Tanggung Jawab |
| --- | --- | --- |
| `crates/rubberbandrs` | `#![forbid(unsafe_code)]` | Facade publik Rust yang idiomatik. |
| `crates/rubberbandrs-core` | `#![forbid(unsafe_code)]` | STFT phase vocoder, onset/transient detector, phase-locking, formant envelope preservation, dan resampler pure-Rust. |
| `crates/rubberbandrs-capi` | `unsafe` terkarantina | `cdylib` + `rlib` (`SONAME librubberband.so.2`), seluruh 31 simbol C `rubberband_*`, dan panic boundary `catch_unwind`. |
| `crates/rubberbandrs-diff-test` | Dev-only CLI | Differential acoustic harness melawan `/lib/x86_64-linux-gnu/librubberband.so.2` + `report.html`. |

## 3. Kontrak ABI & 31 Simbol Terkunci

Audit langsung `/lib/x86_64-linux-gnu/librubberband.so.2` di VPS menemukan tepat **31 simbol C `rubberband_*`** (`399` total termasuk mangled C++ yang tidak dipakai FFmpeg):

1. **Lifecycle & Reset (5):** `rubberband_new`, `rubberband_delete`, `rubberband_reset`, `rubberband_get_engine_version`, `rubberband_get_channel_count`
2. **Study & Processing (9):** `rubberband_study`, `rubberband_process`, `rubberband_available`, `rubberband_retrieve`, `rubberband_get_samples_required`, `rubberband_get_latency`, `rubberband_get_start_delay`, `rubberband_get_preferred_start_pad`, `rubberband_calculate_stretch`
3. **Ratio, Pitch & Map (10):** `rubberband_set_time_ratio`, `rubberband_get_time_ratio`, `rubberband_set_pitch_scale`, `rubberband_get_pitch_scale`, `rubberband_set_formant_scale`, `rubberband_get_formant_scale`, `rubberband_set_expected_input_duration`, `rubberband_set_max_process_size`, `rubberband_get_process_size_limit`, `rubberband_set_key_frame_map`
4. **DSP Options (5):** `rubberband_set_transients_option`, `rubberband_set_detector_option`, `rubberband_set_phase_option`, `rubberband_set_formant_option`, `rubberband_set_pitch_option`
5. **Logging (2):** `rubberband_set_debug_level`, `rubberband_set_default_debug_level`

## 4. Pipeline DSP Inti

1. **Analysis STFT:** Hann window dengan analisis hop dinamis mengikuti `time_ratio` dan `pitch_scale`.
2. **Transient Detection:** Spectral flux + high-frequency energy delta untuk memicu phase reset bersih pada serangan drum/konsonan.
3. **Phase Propagation & Identity Locking:** Menghitung frekuensi sesaat dan mengunci fase bin sekitar puncak spektral untuk mengurangi efek *phasiness* (laminar phase).
4. **Formant Envelope Preservation (opsional):** Estimasi spectral envelope (cepstral liftering) agar vokal tetap natural saat pitch digeser.
5. **Synthesis IFFT + Resampling:** Overlap-add kembali ke domain waktu, lalu resampling pure-Rust (selaras dengan `soxrrs-core`) jika `pitch_scale != 1.0`.

## 5. Smoke Test Live FFmpeg `LD_PRELOAD`

```bash
LD_PRELOAD=./target/release/librubberband.so.2 ffmpeg -y -i input.wav \
  -af "rubberband=tempo=1.25:pitch=1.0:formant=preserved" /tmp/rb_out.wav
```
