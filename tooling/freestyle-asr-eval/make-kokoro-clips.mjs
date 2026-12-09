// Render the eval phrases with Kokoro (Apache-2.0) voices as 16 kHz float32.
// Install separately: npm i kokoro-js@1.2.1 (in its own folder).
import fs from "node:fs";
import { KokoroTTS } from "kokoro-js";

const out = process.argv[2] ?? "clips";
const phrases = JSON.parse(
	fs.readFileSync(new URL("./phrases.json", import.meta.url)),
);
const tts = await KokoroTTS.from_pretrained(
	"onnx-community/Kokoro-82M-v1.0-ONNX",
	{ dtype: "q8" },
);
for (const voice of ["am_michael", "af_heart", "bm_george"]) {
	fs.mkdirSync(`${out}/kokoro-${voice}`, { recursive: true });
	for (const [i, phrase] of phrases.entries()) {
		const o = await tts.generate(phrase, { voice });
		const sr = o.sampling_rate;
		const x = o.audio;
		const n = Math.floor((x.length * 16000) / sr);
		const y = new Float32Array(n);
		for (let k = 0; k < n; k++) {
			const p = (k * sr) / 16000;
			const j = Math.floor(p);
			y[k] = x[j] + ((x[j + 1] ?? x[j]) - x[j]) * (p - j);
		}
		fs.writeFileSync(`${out}/kokoro-${voice}/${i}.f32`, Buffer.from(y.buffer));
	}
	console.log("rendered", voice);
}
