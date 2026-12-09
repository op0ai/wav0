# Freestyle voice eval

Speaks each Freestyle command with an open TTS voice (MMS-TTS), runs it through
the speech model the page uses, parses it with the real grammar, and checks the
result. Runs clean and with a synthetic beat bleeding under the voice.

```sh
bun install            # from the repo root; this folder is a workspace
bun tooling/freestyle-asr-eval/eval.ts
MODELS=onnx-community/moonshine-base-ONNX,onnx-community/whisper-base.en bun tooling/freestyle-asr-eval/eval.ts
```

A synthetic voice is easier than a real one, so treat a pass here as a floor
check, not proof it hears you in a loud room.
