# Split & transcribe

On `/daw`, drop one audio file on the timeline or choose **Import**. **Original** keeps the existing import path. **Split & transcribe** adds two editable 24-bit WAV tracks at the drop time. English cues sit inside Vocals and follow moves and trims. The browser stores audio in OPFS and track metadata locally. **Undo split** removes the latest group during this session. [Import](media/import.png) · [Playback](media/tracks.png) · [Silent screen recording](media/split.webm)

The worker estimates vocals from centered, changing spectral energy using 2,048-sample windows at 44.1 kHz. Each channel minus that estimate becomes the backing. This works best with stationary accompaniment. Drums can leak into vocals and sustained notes can disappear. Four stems await a suitable model. [Demucs weights remain on hold](MODELS.md).

Whisper tiny.en runs on the original mono downmix at 16 kHz, in independent 25-second windows. It uses WebGPU first and retries on single-threaded WASM. The device label refers to Whisper. Separation runs on CPU. Windows can cut words, cue times are approximate, and speech recognition can hallucinate over music. Input decoding and WAV creation need memory proportional to recording length.

## Measured on 2026-12-15

Linux AMD EPYC 7713, headless Chromium 143, Next dev with webpack polling, GPU disabled. Two separate browser launches with a 5.855 s clip. [First run](bench/runs/linux-chromium-first.jsonl) · [DAW run](bench/runs/linux-chromium.jsonl)

| Stage | RTF, first / DAW | Peak renderer MiB, first / DAW | Quality in both |
| --- | ---: | ---: | --- |
| CPU separation | 0.040 / 0.028 | 367 / 370 | 9.66 dB vocal SDR, 8.52 dB backing SDR |
| Whisper WASM Q8 | 0.927 / 0.770 | 1,362 / 1,325 | 5.88% WER, “Mr.” for “Mister” |

RTF divides stage wall time by audio duration. It excludes decoding, model loading, WAV encoding and storage. Peak RSS includes the DAW and loading, sampled every 20 ms from Linux renderer processes, taking the largest individual RSS. These are short-clip observations. WebGPU speed and quality remain unmeasured.

**Fixture and compatibility gap.** The hyperjam checkout lacked `lab/media` and fetching `claude/project-thread-uuntaj` returned “Repository not found”. The job and `jukki.media-bench/v1` fields are provisional. Verify both with the lab files before ingesting. The [fixture](MODELS.md) is LibriSpeech 1272-128104-0000. WER uses word edit distance on clean speech after lowercasing and stripping punctuation. For SDR we add 220 and 330 Hz sines at 0.06 and 0.04 amplitude plus a 90 Hz pulse at 0.08 with exponential decay every half second. SDR is 10 log10 of reference energy divided by squared error energy. This substitute mixture cannot establish a comparison with the lab’s Demucs result or real songs.

## Reproduce and place

Run `bun install`, `bun run --cwd packages/daw-sdk build`, `bun run --cwd packages/daw-react build`, then `bun run --cwd apps/web dev`. Dev and build prepare worker assets. Restart dev after worker edits. **Import → Benchmark** downloads JSONL without changing tracks. Browser RSS is null until measured externally. With Playwright Chromium installed, run `node apps/web/tests/split.mjs --capture` from the root on Linux. Use `--video` separately to record without affecting the saved benchmark. SDK tests run via `bun run --cwd packages/daw-sdk test run`.

Above 1× combined compute RTF, processing takes longer than playback. The last run or benchmark and completed windows inform the offer to **Run on my other machine / connected GPU**. Downloading the draft audio.json cancels local work. Transfer the source separately. No remote submission, billing or result polling is implemented.

**Apple silicon experiment.** Move Whisper’s encoder to Core ML and benchmark an MLX decoder with cached keys and values. On an M2, test ten warm runs of the same clip and a ten-minute speech file against the same Mac’s WASM path. We predict median ASR RTF falls by at least 50% with no more than one additional word error per 100 reference words. Report cold load and peak RSS separately.

The coding model was `gpt-6.3-astra`.
