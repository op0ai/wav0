# Freestyle mode

Open `/freestyle`. Loop a beat, rap over it, and reshape it by talking to it.
You hear every change on the next beat, and you see it: each part of the beat
is an orb placed in the room around you.

## Why this mode

Loopers, stem splitters, spatial mixers and voice assistants all exist. None of
them put the beat in your ears, your voice in charge, and the change in front of
your eyes at once, without stopping the flow. This mode does only that.

## How it works

1. **Beat in.** Start with the built-in demo beat, drop stems you already have,
   or drop one beat. With the local splitter running
   (`tooling/freestyle-splitter`), one beat becomes kick, snare, hats, toms,
   bass, music and vocals using open-weight models on your machine. Without it,
   you get a rough low / mid / high split.
2. **Loop.** Tempo is detected and four bars loop. If the tempo reads double or
   half, the ÷2 / ×2 buttons fix it.
3. **Talk.** Hold Space (or the round button) and say a command. Let go and it
   happens on the next beat; "bring it back" waits for the next bar. While you
   hold Space the beat ducks and your mic goes to the speech model only, so
   freestyle bars are never read as commands, and commands never land in your
   take.
4. **See and move.** The stage is top-down: you in the middle, front is up.
   Left/right is pan, distance from you is distance, a raised orb sits above
   you. Drag any orb to move the sound.
5. **Record.** "Record take" captures the beat plus your mic (minus commands).

## Voice commands

| You say | What happens |
| --- | --- |
| drop the hats / mute the kick / take out the 808 | that part stops on the next beat |
| bring the hats back | it comes back |
| just the drums / only kick and bass | everything else drops |
| cut it / kill the beat | the beat stops; say "bring it back" for the drop on the next bar |
| half-time / double-time / normal tempo | tempo changes, pitch stays |
| ninety bpm / tempo to 140 / a little faster / slow it down | set or nudge tempo |
| more swing / less swing / swing 62 percent / make it drunk like dilla / straight | moves the off-beat 16ths of the drums |
| push the bass left / hats hard right / snare in the middle | pan |
| push the bass further away / bring the snare closer / in my face | distance (quieter and wetter as it goes back) |
| hats behind me / keys above me | front/back and height (HRTF, best on headphones) |
| spin the hats around me / stop spinning the hats | the part orbits you every two bars |
| make the keys darker / muffle it / open it up / make it thin | low-pass, reset, high-pass |
| more reverb on the snare / dry | reverb send |
| kick louder / hats quieter | ±3 to ±8 dB |
| undo / reset | step back / start over |

Commands chain: "drop the hats and push the bass left and further away". A
clause with no part named acts on the part named before it.

## What runs where

All of it runs on your machine.

- **Speech:** Moonshine (base, MIT licence) via transformers.js in a Web Worker,
  WebGPU when available, WASM otherwise. Weights download once from the
  Hugging Face hub and are cached. Try another model with `?asr=<model id>`,
  for example `?asr=onnx-community/whisper-base.en`.
- **Commands:** a rule grammar (`commands.ts`), under a millisecond, with tests.
  It knows speech-to-text spellings ("high hats", "base", number words).
- **Audio:** Web Audio. Drums play as 16th-note slices (so swing can move the
  off-beats), everything else in bar slices. Tempo changes use a WSOLA stretch,
  so the pitch stays. Each part goes through mute, level, high-pass, low-pass,
  an HRTF panner, a stereo pan and a reverb send.
- **Splitting:** `tooling/freestyle-splitter`: htdemucs (MIT) for drums, bass, other and vocals. With `--drumsep` it also runs MDX23C DrumSep (aufr33 and jarredou) for kick, snare, toms and cymbals; that is off by default because the DrumSep weights state no licence.

## How well it hears you

`tooling/freestyle-asr-eval` speaks each command with open TTS voices, runs it
through the speech model, and checks what the grammar does with it. Last run
(Dec 9, 16 commands, three natural Kokoro voices, clean and with a beat 12 dB
under the voice, 4-core CPU):

| Model | Commands right | Median time to text |
| --- | --- | --- |
| Moonshine base (default) | 91 of 96 | 98 ms |
| Whisper base.en (`?asr=onnx-community/whisper-base.en`) | 94 of 96 | 693 ms |

The misses were all very short commands ("cut it", "undo"); the grammar now
repairs the mishearings that run produced. A robotic TTS voice scored far lower
(6 to 10 of 16), so a real room with a real voice still needs a check.

## Not done yet

- A wake word instead of push-to-talk.
- A small open-weight model behind the grammar for phrasings it does not know.
- Native (macOS) build of the same engine.
- Pick which four bars loop ("loop bars 5 to 8").
