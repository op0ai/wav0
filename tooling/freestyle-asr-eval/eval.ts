// Freestyle voice eval: TTS -> speech model -> grammar. See README.md.

import fs from "node:fs";
import { env, pipeline } from "@huggingface/transformers";
import {
	describeAction,
	parseCommand,
} from "../../apps/web/lib/freestyle/commands.ts";

env.allowLocalModels = false;
const CASES: Array<[string, string]> = [
	["drop the hi-hats", "drop hats"],
	["bring the hats back", "bring back hats"],
	["push the bass left", "bass left"],
	["half time", "half-time"],
	["more swing", "swing more"],
	["cut it", "cut the beat"],
	["bring it back", "bring it all back"],
	["just the drums", "only drums"],
	["make the keys darker", "music dark"],
	["spin the hats around me", "orbit hats"],
	["push the bass further away", "bass further"],
	["ninety bpm", "90 bpm"],
	["more reverb on the snare", "snare wetter"],
	["turn up the kick", "kick +3 dB"],
	["put the snare behind me", "snare behind you"],
	["undo", "undo"],
];
// Synthetic 90 bpm beat (kick, hats, bass) standing in for bleed from speakers.
const beat = new Float32Array(16000 * 20);
{
	const step = (16000 * 60) / 90 / 4;
	let seed = 7;
	for (let k = 0; k * step < beat.length; k++) {
		const t0 = Math.floor(k * step);
		for (let i = 0; i < 1600 && t0 + i < beat.length; i++) {
			const tt = i / 16000;
			if (k % 8 === 0 || k % 16 === 10)
				beat[t0 + i] +=
					Math.sin(2 * Math.PI * (50 + 100 * Math.exp(-tt * 30)) * tt) *
					Math.exp(-tt * 8);
			if (k % 2 === 0 && i < 600) {
				seed = (seed * 16807) % 2147483647;
				beat[t0 + i] +=
					((seed / 2147483647) * 2 - 1) * 0.3 * Math.exp(-tt * 60);
			}
			if (k % 4 === 0)
				beat[t0 + i] += Math.sin((2 * Math.PI * 87 * (t0 + i)) / 16000) * 0.3;
		}
	}
	let p = 0;
	for (const v of beat) p = Math.max(p, Math.abs(v));
	for (let i = 0; i < beat.length; i++) beat[i] /= p * 2;
}
// Two open TTS voices: MMS (rough) and SpeechT5 (closer to a person).
const SPEAKER =
	"https://huggingface.co/datasets/Xenova/transformers.js-docs/resolve/main/speaker_embeddings.bin";
const voices: Array<[string, (t: string) => Promise<any>]> = [];
{
	const mms: any = await pipeline("text-to-speech", "Xenova/mms-tts-eng", {
		dtype: "fp32",
	});
	voices.push(["mms", (t) => mms(t)]);
	const t5: any = await pipeline("text-to-speech", "Xenova/speecht5_tts", {
		dtype: "fp32",
	});
	voices.push(["speecht5", (t) => t5(t, { speaker_embeddings: SPEAKER })]);
}
const results: any[] = [];
for (const model of (
	process.env.MODELS ?? "onnx-community/moonshine-base-ONNX"
).split(",")) {
	const t0 = Date.now();
	const asr: any = await pipeline("automatic-speech-recognition", model, {
		dtype: "q8",
	});
	const loadMs = Date.now() - t0;
	for (const [voice, tts] of voices)
		for (const bleedDb of [-99, -12]) {
			let ok = 0;
			for (const [phrase, expect] of CASES) {
				const sp: any = await tts(phrase);
				const audio: Float32Array = sp.audio;
				if (sp.sampling_rate !== 16000)
					throw new Error("sr " + sp.sampling_rate);
				// pad 0.2s each side, mix the beat under it (ducked beat bleeding into the mic)
				const pad = 3200;
				const a = new Float32Array(audio.length + pad * 2);
				a.set(audio, pad);
				const g = 10 ** (bleedDb / 20);
				const off = Math.floor(Math.random() * (beat.length - a.length));
				let peak = 0;
				for (let i = 0; i < a.length; i++)
					peak = Math.max(peak, Math.abs(a[i]));
				for (let i = 0; i < a.length; i++)
					a[i] = (a[i] / (peak || 1)) * 0.5 + beat[off + i] * g * 2;
				const s = Date.now();
				const out = await asr(a);
				const ms = Date.now() - s;
				const text = (out.text ?? "").trim();
				const got = parseCommand(text).actions.map(describeAction).join(" | ");
				const pass = got === expect;
				if (pass) ok++;
				results.push({
					model,
					voice,
					bleedDb,
					phrase,
					heard: text,
					got,
					pass,
					ms,
				});
				console.log(
					JSON.stringify({
						model: model.split("/")[1],
						voice,
						bleedDb,
						phrase,
						heard: text,
						got,
						pass,
						ms,
					}),
				);
			}
			console.log(
				`SUMMARY ${model} bleed ${bleedDb}dB: ${ok}/${CASES.length} load ${loadMs}ms`,
			);
		}
}
fs.writeFileSync("results.json", JSON.stringify(results, null, 2));
