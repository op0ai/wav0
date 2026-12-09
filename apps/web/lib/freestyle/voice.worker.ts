/// <reference lib="webworker" />
/**
 * Freestyle mode: local speech-to-text worker.
 *
 * Runs an open-weight speech model (Moonshine by default, MIT licence) inside
 * the browser with transformers.js. The weights download once from the
 * Hugging Face hub and are cached; audio never leaves the machine.
 */

import { env, pipeline } from "@huggingface/transformers";

type Req =
	| { type: "load"; model: string; device?: "wasm" }
	| { type: "transcribe"; id: number; audio: Float32Array };

type AsrFn = (
	audio: Float32Array,
	opts?: Record<string, unknown>,
) => Promise<unknown>;

env.allowLocalModels = false;

let asr: AsrFn | null = null;
let loading: Promise<void> | null = null;

const post = (msg: unknown) => (self as unknown as Worker).postMessage(msg);

/** WebGPU failed to build or warm the model; the page retries in a new worker. */
class GpuFailed extends Error {}

const load = async (model: string, forceWasm = false) => {
	const hasGpu =
		!forceWasm &&
		"gpu" in navigator &&
		!!(await (
			navigator as Navigator & {
				gpu?: { requestAdapter: () => Promise<unknown> };
			}
		).gpu
			?.requestAdapter()
			.catch(() => null));
	const started = performance.now();
	const build = async (device: "webgpu" | "wasm") => {
		const dtype =
			device === "webgpu"
				? { encoder_model: "fp32", decoder_model_merged: "q4" }
				: "q8";
		const fn = (await pipeline("automatic-speech-recognition", model, {
			device,
			// biome-ignore lint/suspicious/noExplicitAny: dtype is a union in the lib types
			dtype: dtype as any,
			progress_callback: (p: {
				status: string;
				file?: string;
				progress?: number;
			}) => {
				if (p.status === "progress")
					post({ type: "progress", file: p.file, progress: p.progress });
			},
		})) as unknown as AsrFn;
		// Warm up so the first real command is fast.
		await fn(new Float32Array(16000));
		return fn;
	};
	const device: "webgpu" | "wasm" = hasGpu ? "webgpu" : "wasm";
	let fn: AsrFn;
	try {
		fn = await build(device);
	} catch (err) {
		// A GPU adapter can exist and still fail to run the model. Let the page
		// start a clean worker on WASM rather than reuse this one.
		if (device === "webgpu")
			throw new GpuFailed(String((err as Error)?.message ?? err));
		throw err;
	}
	asr = fn;
	post({
		type: "ready",
		device,
		model,
		ms: Math.round(performance.now() - started),
	});
};

self.onmessage = async (e: MessageEvent<Req>) => {
	const msg = e.data;
	try {
		if (msg.type === "load") {
			loading ??= load(msg.model, msg.device === "wasm");
			await loading;
			return;
		}
		if (msg.type === "transcribe") {
			if (loading) await loading;
			if (!asr) throw new Error("Speech model is not loaded");
			const started = performance.now();
			const out = (await asr(msg.audio)) as
				| { text?: string }
				| Array<{ text?: string }>;
			const text = (Array.isArray(out) ? out[0]?.text : out.text) ?? "";
			post({
				type: "result",
				id: msg.id,
				text: text.trim(),
				ms: Math.round(performance.now() - started),
			});
		}
	} catch (err) {
		loading = null;
		post({
			type: "error",
			id: "id" in msg ? msg.id : undefined,
			message: String((err as Error)?.message ?? err),
			retryWasm: err instanceof GpuFailed,
		});
	}
};
