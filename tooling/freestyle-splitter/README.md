# Freestyle splitter

A small local server that splits one beat into parts for `/freestyle`.

It needs FFmpeg on your `PATH` (`brew install ffmpeg`, `sudo apt install
ffmpeg`, or `winget install ffmpeg`); check with `ffmpeg -version`. The
splitter refuses to start without it.

```sh
uv run tooling/freestyle-splitter/splitter.py
# or
pip install "audio-separator[cpu]" soundfile audioread
python tooling/freestyle-splitter/splitter.py
```

It listens on `http://127.0.0.1:7869` (localhost only). When `/freestyle` finds
it, dropping one beat returns drums, bass, music and vocals. Near-silent
parts are left out.

- Step 1: htdemucs (Demucs v4, MIT): drums, bass, other, vocals.
- Step 2, off by default: `--drumsep` adds MDX23C DrumSep (aufr33 and
  jarredou), which splits the drums into kick, snare, toms, hi-hat, ride and
  crash. Its weights don't state a licence, so check the terms before you use
  it, and don't bundle them with anything you distribute.

Models download once to `~/.cache/wav0-freestyle/models`. Audio stays on the
machine. On a 4-core Linux CPU a 25-second beat took about 2 minutes; Apple
Silicon and CUDA builds of audio-separator are much faster.

Only pages on `localhost`, `127.0.0.1` and `wav0.app` can send it audio; any
other site is refused before its upload is read. To use it from another page,
such as your own preview, add `--allow-origin https://your.page`.
