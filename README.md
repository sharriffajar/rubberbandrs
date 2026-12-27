# rubberbandrs

**Pure-Rust audio time-stretching and pitch-shifting engine** targeting drop-in `librubberband.so.2` C ABI compatibility for FFmpeg (`af_rubberband`), DAWs, and podcast/video pipelines, eliminating `libfftw3.so.3`, `libsamplerate.so.0`, and `libstdc++.so.6`.

- **Design Doc:** [docs/designs/rubberband_pure_rust_engine.md](docs/designs/rubberband_pure_rust_engine.md)
- **Roadmap:** [docs/ROADMAP.md](docs/ROADMAP.md)
- **Locked ABI Symbols:** [docs/abi_symbols_lock.txt](docs/abi_symbols_lock.txt) (31 `rubberband_*` C symbols audited from `/lib/x86_64-linux-gnu/librubberband.so.2`)
- **License:** Dual-licensed under MIT or Apache-2.0.

## Workspace Structure

- **`crates/rubberbandrs`**: Public facade crate (`#![forbid(unsafe_code)]`).
- **`crates/rubberbandrs-core`**: Pure-Rust STFT phase vocoder, transient detector, formant preservation, and resampler (`#![forbid(unsafe_code)]`).
- **`crates/rubberbandrs-capi`**: Drop-in `librubberband.so.2` C ABI layer (`cdylib` + `rlib`, `SONAME librubberband.so.2`). All `unsafe` code is isolated here.
- **`crates/rubberbandrs-diff-test`**: Dev-only differential harness comparing `rubberbandrs` against system `librubberband.so.2`.
