# Real-World Audio Test Corpus

Small WAV fixtures (~2.3 MB total) used to verify `rubberbandrs` via live FFmpeg `LD_PRELOAD` differential testing against system `/lib/x86_64-linux-gnu/librubberband.so.2`.

| File | Format | Source |
| --- | --- | --- |
| `speech_44k_stereo.wav` | 44.1 kHz, 2ch, 5.0s | Trimmed from `voxserv/audio_quality_testing_samples` (`testaudio/44100/test01_20s.wav`) |
| `car-horn.wav` | 48 kHz, 1ch, 5.89s | CC0 (Public Domain) from `pdx-cs-sound/wavs` |
| `demo_mixed_44k.wav` | 44.1 kHz, 2ch, 5.0s | Local mixed audio fixture converted to WAV |

Run the 15-case differential matrix:

```bash
cargo build --release -p rubberbandrs-capi
ln -sf librubberband.so target/release/librubberband.so.2
./scripts/run_corpus_test.sh
```
