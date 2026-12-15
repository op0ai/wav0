# Split & transcribe model inventory

Reviewed 2026-12-15. The default pipeline downloads only Whisper. Model requests go to Hugging Face and its file CDN. The browser sends no recording or transcript with them.

| Component | Code | Weights and use |
| --- | --- | --- |
| wav0 spectral separator | [wav0 AGPL-3.0-only](../LICENSE), [fft.js MIT](https://github.com/indutny/fft.js/blob/master/README.md#license) | No learned parameters. Local CPU signal processing. |
| Whisper tiny.en | [OpenAI MIT](https://github.com/openai/whisper/blob/main/LICENSE), [Transformers.js Apache-2.0](https://github.com/huggingface/transformers.js/blob/3.8.1/LICENSE), [ONNX Runtime MIT](https://github.com/microsoft/onnxruntime/blob/main/LICENSE) | OpenAI [explicitly includes weights under MIT](https://github.com/openai/whisper#license). The [pinned Xenova ONNX conversion](https://huggingface.co/Xenova/whisper-tiny.en/tree/79fb389fc764e7c395bd330e9531d9d32ada7049) carries an [Apache-2.0 model card](https://huggingface.co/Xenova/whisper-tiny.en/blob/79fb389fc764e7c395bd330e9531d9d32ada7049/README.md). FP32 on WebGPU, Q8 on WASM. Retain upstream notices if redistributing. |
| HTDemucs, excluded | [Demucs MIT](https://github.com/facebookresearch/demucs/blob/main/LICENSE) | [Pretrained checkpoints](https://github.com/facebookresearch/demucs/tree/main/remote) on hold for commercial clearance per the sibling lab. No separate commercial grant verified for the proposed checkpoint. Neither downloaded nor offered in jobs. |

The [benchmark clip](../apps/web/public/bench/1272-128104-0000.flac) is LibriSpeech dev-clean utterance 1272-128104-0000 by V. Panayotov, G. Chen, D. Povey and S. Khudanpur, [OpenSLR 12](https://www.openslr.org/12/), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Extracted unchanged from [the first validation row](https://huggingface.co/datasets/hf-internal-testing/librispeech_asr_dummy/tree/5be91486e11a2d616f4ec5db8d3fd248585ac07a/clean). The benchmark adds synthetic backing in memory for separation only.
