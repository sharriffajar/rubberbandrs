# Design Docs

Index dokumen desain untuk `rubberbandrs` (pure-Rust drop-in `librubberband.so.2` audio time-stretch & pitch-shift engine):

- [rubberband_pure_rust_engine.md](rubberband_pure_rust_engine.md): Arsitektur workspace 4 crate (`rubberbandrs-core`, `rubberbandrs-capi`, `rubberbandrs-diff-test`, facade `rubberbandrs`), audit 31 simbol C ABI `librubberband.so.2` (mengeliminasi `libfftw3`, `libsamplerate`, dan `libstdc++`), desain phase vocoder STFT dengan transient detection & formant preservation, rencana backend `wgpu`/SIMD, dan validasi `LD_PRELOAD` ke FFmpeg `af_rubberband`.
