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

For natural voices, render clips with Kokoro in a separate folder (it bundles
its own onnxruntime), then point the eval at them:

```sh
mkdir /tmp/k && cp make-kokoro-clips.mjs phrases.json /tmp/k && cd /tmp/k && npm i kokoro-js@1.2.1
node make-kokoro-clips.mjs /tmp/clips
CLIPS=/tmp/clips bun tooling/freestyle-asr-eval/eval.ts
```
