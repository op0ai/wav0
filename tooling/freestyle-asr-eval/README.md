# Freestyle voice eval

Speaks each Freestyle command with an open TTS voice (MMS-TTS), runs it through
the speech model the page uses, parses it with the real grammar, and checks the
result. Runs clean and with a synthetic beat bleeding under the voice.

```sh
cd tooling/freestyle-asr-eval && npm install && npx tsx eval.ts
MODELS=onnx-community/moonshine-base-ONNX,onnx-community/whisper-base.en npx tsx eval.ts
```

A synthetic voice is easier than a real one, so treat a pass here as a floor
check, not proof it hears you in a loud room.
