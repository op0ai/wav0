# Freestyle splitter

A small local server that splits one beat into parts for `/freestyle`.

```sh
uv run tooling/freestyle-splitter/splitter.py
# or
pip install "audio-separator[cpu]" soundfile audioread
python tooling/freestyle-splitter/splitter.py
```

It listens on `http://127.0.0.1:7869` (localhost only). When `/freestyle` finds
it, dropping one beat returns kick, snare, toms, hats, bass, music and vocals.
Near-silent parts are left out.

- Step 1: htdemucs (Demucs v4, MIT): drums, bass, other, vocals.
- Step 2: MDX23C DrumSep (aufr33 and jarredou): drums into kick, snare, toms,
  hi-hat, ride and crash. `--no-drumsep` skips it.

Models download once to `~/.cache/wav0-freestyle/models`. Audio stays on the
machine. On a 4-core Linux CPU a 25-second beat took about 2 minutes; Apple
Silicon and CUDA builds of audio-separator are much faster.
