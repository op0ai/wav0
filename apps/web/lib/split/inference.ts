import { audioBuffer, sdr, separate, wer } from "@wav0/daw-sdk";
import type { Reply, RequestData, Result } from "./protocol";
import { fixture, model, revision } from "./protocol";

const send = (reply: Reply) => self.postMessage(reply);
const reference =
	"MISTER QUILTER IS THE APOSTLE OF THE MIDDLE CLASSES AND WE ARE GLAD TO WELCOME HIS GOSPEL";

const encode = (name: string, channels: Float32Array[], sampleRate: number) => {
	const pcm = audioBuffer.toWav(
		{
			length: channels[0].length,
			numberOfChannels: channels.length,
			sampleRate,
			getChannelData: (i) => channels[i] as Float32Array<ArrayBuffer>,
		},
		{ bitDepth: 24 },
	);
	return new File([pcm.buffer as ArrayBuffer], name, { type: "audio/wav" });
};

const run = async ({
	channels,
	rate,
	speech,
	benchmark,
}: RequestData): Promise<Result> => {
	const seconds = channels[0].length / rate;
	const voice = channels[0];
	// Benchmark the separator on a mix and ASR on the original clean clip.
	const input = benchmark
		? [
				voice.map((x, i) => {
					const t = i / rate;
					return (
						x +
						0.06 * Math.sin(2 * Math.PI * 220 * t) +
						0.04 * Math.sin(2 * Math.PI * 330 * t) +
						0.08 * Math.sin(2 * Math.PI * 90 * t) * Math.exp(-12 * (t % 0.5))
					);
				}),
			]
		: channels;
	const start = performance.now();
	const { vocals, accompaniment } = separate(input, rate, (fraction) =>
		send({ status: `Separating · CPU · ${Math.round(fraction * 100)}%` }),
	);
	const splitMs = performance.now() - start;
	const files = benchmark
		? []
		: [
				encode("Vocals.wav", [vocals], rate),
				encode("Accompaniment.wav", accompaniment, rate),
			];
	const recognize = async (device: "webgpu" | "wasm") => {
		// A failed GPU session can poison the runtime's backend cache.
		const url = `/split-runtime/transformers.min.js?${device}`;
		const { pipeline, env }: typeof import("@huggingface/transformers") =
			await import(url);
		env.allowLocalModels = false;
		const wasm = env.backends.onnx.wasm;
		if (wasm) {
			wasm.wasmPaths = `${self.location.origin}/split-runtime/`;
			wasm.numThreads = 1;
		}
		send({ status: `Loading Whisper · ${device}` });
		let lastUpdate = 0;
		const asr = await pipeline("automatic-speech-recognition", model, {
			revision,
			device,
			dtype: device === "webgpu" ? "fp32" : "q8",
			progress_callback: (p) => {
				if (p.status === "progress" && performance.now() - lastUpdate > 150) {
					lastUpdate = performance.now();
					send({
						status: `${device} · ${p.file.split("/").pop()} · ${Math.round(p.progress)}%`,
					});
				}
			},
		});
		const transcript: Result["transcript"] = [];
		const begin = performance.now();
		const size = 25 * 16000;
		for (let i = 0; i < speech.length; i += size) {
			send({
				status: `Transcribing · ${device} · ${1 + i / size} of ${Math.ceil(speech.length / size)}`,
			});
			const output = await asr(speech.subarray(i, i + size), {
				return_timestamps: true,
			});
			const result = Array.isArray(output) ? output[0] : output;
			const duration = Math.min(size, speech.length - i) / 16000;
			const cues = result.chunks?.length
				? result.chunks
				: [{ timestamp: [0, duration], text: result.text }];
			for (const {
				text,
				timestamp: [from, to],
			} of cues) {
				const startMs = (i / 16000 + (from ?? 0)) * 1000;
				const endMs = (i / 16000 + Math.min(duration, to ?? duration)) * 1000;
				if (text.trim() && endMs > startMs)
					transcript.push({ text: text.trim(), startMs, endMs });
			}
			send({
				status: `Transcribing · ${device}`,
				estimate:
					splitMs / 1000 / seconds +
					((performance.now() - begin) * 16) /
						Math.min(i + size, speech.length),
			});
		}
		return { device, transcript, asrMs: performance.now() - begin };
	};
	const adapter = await (
		navigator as Navigator & {
			gpu?: { requestAdapter: () => Promise<unknown> };
		}
	).gpu
		?.requestAdapter()
		.catch(() => null);
	const { device, transcript, asrMs } = await (adapter
		? recognize("webgpu").catch((error) => {
				console.warn("WebGPU unavailable, retrying on WASM", error);
				return recognize("wasm");
			})
		: recognize("wasm"));
	const record = (
		task: string,
		name: string,
		backend: string,
		ms: number,
		quality: object,
	) => ({
		schema: "jukki.media-bench/v1",
		timestamp: new Date().toISOString(),
		task,
		model: name,
		device: backend,
		runtime: navigator.userAgent,
		fixture,
		duration_s: seconds,
		elapsed_ms: ms,
		rtf: ms / 1000 / seconds,
		peak_rss_mb: null,
		quality,
	});
	const hypothesis = transcript.map((t) => t.text).join(" ");
	const records = benchmark
		? [
				record("separate", "wav0-spectral", "cpu", splitMs, {
					vocals_sdr_db: sdr(voice, vocals),
					accompaniment_sdr_db: sdr(
						input[0].map((x, i) => x - voice[i]),
						accompaniment[0],
					),
				}),
				record("transcribe", model, device, asrMs, {
					wer: wer(reference, hypothesis),
					hypothesis,
				}),
			]
		: [];
	return {
		files,
		device,
		transcript,
		records,
		rtf: (splitMs + asrMs) / 1000 / seconds,
	};
};

self.onmessage = ({ data }: MessageEvent<RequestData>) => {
	run(data)
		.then((result) => send({ result }))
		.catch((error) => send({ error: String(error) }));
};
