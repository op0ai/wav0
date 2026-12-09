/**
 * Freestyle mode: one mic, two jobs.
 *
 * While push-to-talk is held, the mic feeds the speech model and is gated out
 * of your take. The rest of the time it feeds the take, so bars you rap are
 * never read as commands and commands never land in the recording.
 */

export const DEFAULT_ASR_MODEL = "onnx-community/moonshine-base-ONNX";

export type VoiceStatus =
	| { kind: "off" }
	| { kind: "loading"; progress: number }
	| { kind: "ready"; device: string; model: string }
	| { kind: "listening" }
	| { kind: "thinking" }
	| { kind: "error"; message: string };

const CAPTURE_WORKLET = `
class FreestyleCapture extends AudioWorkletProcessor {
  constructor() { super(); this.on = false; this.port.onmessage = (e) => { this.on = e.data; }; }
  process(inputs) {
    const ch = inputs[0] && inputs[0][0];
    if (this.on && ch) this.port.postMessage(ch.slice(0));
    return true;
  }
}
registerProcessor("freestyle-capture", FreestyleCapture);
`;

export const resampleTo16k = async (
	chunks: Float32Array[],
	sampleRate: number,
) => {
	const total = chunks.reduce((n, c) => n + c.length, 0);
	if (total === 0) return new Float32Array(0);
	const joined = new Float32Array(total);
	let o = 0;
	for (const c of chunks) {
		joined.set(c, o);
		o += c.length;
	}
	if (sampleRate === 16000) return joined;
	const outLen = Math.ceil((total * 16000) / sampleRate);
	const off = new OfflineAudioContext(1, outLen, 16000);
	const b = off.createBuffer(1, total, sampleRate);
	b.copyToChannel(joined, 0);
	const src = off.createBufferSource();
	src.buffer = b;
	src.connect(off.destination);
	src.start();
	const r = await off.startRendering();
	return r.getChannelData(0).slice();
};

export class VoiceControl {
	private worker: Worker | null = null;
	private ctx: AudioContext | null = null;
	private capture: AudioWorkletNode | null = null;
	private chunks: Float32Array[] = [];
	private nextId = 1;
	private waiting = new Map<
		number,
		{ resolve: (t: string) => void; reject: (e: Error) => void }
	>();
	private listeners = new Set<(s: VoiceStatus) => void>();
	status: VoiceStatus = { kind: "off" };
	stream: MediaStream | null = null;
	/** Mic into the take recording; closed while a command is spoken. */
	takeGate: GainNode | null = null;
	lastTranscribeMs = 0;
	private ready: VoiceStatus | null = null;
	private disposed = false;
	private attaching: Promise<void> | null = null;
	/** True from release until the last captured audio has arrived. */
	private draining = false;

	constructor(private readonly model = DEFAULT_ASR_MODEL) {}

	onStatus(fn: (s: VoiceStatus) => void) {
		this.listeners.add(fn);
		return () => this.listeners.delete(fn);
	}

	private set(s: VoiceStatus) {
		this.status = s;
		for (const fn of this.listeners) fn(s);
	}

	/** Drop a worker that failed, so the next call starts a fresh one. */
	private failWorker(message: string) {
		this.worker?.terminate();
		this.worker = null;
		this.ready = null;
		for (const w of this.waiting.values()) w.reject(new Error(message));
		this.waiting.clear();
		this.set({ kind: "error", message });
	}

	/**
	 * Start the speech model download/compile. Safe to call more than once;
	 * after a failure it starts over with a new worker.
	 */
	loadModel(device?: "wasm") {
		if (this.worker || this.disposed) return;
		this.worker = new Worker(new URL("./voice.worker.ts", import.meta.url), {
			type: "module",
		});
		// A worker that fails to start reports here, not through messages.
		this.worker.onerror = (e) => {
			e.preventDefault?.();
			this.failWorker(e.message || "Speech worker failed to start");
		};
		this.set({ kind: "loading", progress: 0 });
		const progressByFile = new Map<string, number>();
		this.worker.onmessage = (e: MessageEvent) => {
			const m = e.data;
			if (m.type === "progress") {
				progressByFile.set(m.file ?? "?", m.progress ?? 0);
				const vals = [...progressByFile.values()];
				this.set({
					kind: "loading",
					progress: vals.reduce((a, b) => a + b, 0) / vals.length,
				});
			} else if (m.type === "ready") {
				this.ready = { kind: "ready", device: m.device, model: m.model };
				this.set(this.ready);
			} else if (m.type === "result") {
				this.lastTranscribeMs = m.ms;
				this.waiting.get(m.id)?.resolve(m.text);
				this.waiting.delete(m.id);
			} else if (m.type === "error") {
				if (m.id !== undefined && this.waiting.has(m.id)) {
					this.waiting.get(m.id)?.reject(new Error(m.message));
					this.waiting.delete(m.id);
					// A command caught by a WebGPU failure is dropped quietly; the
					// WASM retry below shows its own status.
					if (!m.retryWasm) this.set({ kind: "error", message: m.message });
				} else if (m.retryWasm && device !== "wasm") {
					// WebGPU could not run the model: start over on WASM in a
					// fresh worker.
					this.worker?.terminate();
					this.worker = null;
					this.loadModel("wasm");
				} else {
					// The model itself failed to load: let a retry start over.
					this.failWorker(m.message);
				}
			}
		};
		this.worker.postMessage({ type: "load", model: this.model, device });
	}

	/** Ask for the mic and wire it into the engine's context. */
	attachMic(ctx: AudioContext): Promise<void> {
		if (this.stream) return Promise.resolve();
		this.attaching ??= this.wireMic(ctx).finally(() => {
			this.attaching = null;
		});
		return this.attaching;
	}

	private async wireMic(ctx: AudioContext) {
		const stream = await navigator.mediaDevices.getUserMedia({
			audio: {
				echoCancellation: true,
				noiseSuppression: true,
				autoGainControl: true,
			},
		});
		const release = () => {
			for (const t of stream.getTracks()) t.stop();
		};
		// The page may have closed while the permission prompt was open.
		if (this.disposed || ctx.state === "closed") {
			release();
			throw new Error("Freestyle closed before the mic was ready");
		}
		try {
			const url = URL.createObjectURL(
				new Blob([CAPTURE_WORKLET], { type: "text/javascript" }),
			);
			await ctx.audioWorklet.addModule(url);
			URL.revokeObjectURL(url);
			if (this.disposed) throw new Error("Freestyle closed");
			const mic = ctx.createMediaStreamSource(stream);
			const capture = new AudioWorkletNode(ctx, "freestyle-capture");
			capture.port.onmessage = (e) => this.chunks.push(e.data as Float32Array);
			const sink = ctx.createGain();
			sink.gain.value = 0;
			mic.connect(capture).connect(sink).connect(ctx.destination);
			const gate = ctx.createGain();
			mic.connect(gate);
			this.ctx = ctx;
			this.stream = stream;
			this.capture = capture;
			this.takeGate = gate;
		} catch (err) {
			release();
			throw err;
		}
	}

	beginCommand() {
		// Wait for the last command's audio to drain before starting another.
		if (!this.capture || !this.ctx || this.draining) return false;
		this.chunks = [];
		this.capture.port.postMessage(true);
		this.takeGate?.gain.setTargetAtTime(0, this.ctx.currentTime, 0.01);
		this.set({ kind: "listening" });
		return true;
	}

	/** Stop listening and return what was said ("" for too short). */
	async endCommand(): Promise<string> {
		if (!this.capture || !this.ctx) return "";
		this.capture.port.postMessage(false);
		this.takeGate?.gain.setTargetAtTime(1, this.ctx.currentTime + 0.05, 0.02);
		// Let the last chunk arrive.
		this.draining = true;
		const chunks = await new Promise<Float32Array[]>((r) =>
			setTimeout(() => r(this.chunks), 60),
		);
		this.chunks = [];
		this.draining = false;
		const audio = await resampleTo16k(chunks, this.ctx.sampleRate);
		if (audio.length < 16000 * 0.25) {
			this.set(this.readyStatus());
			return "";
		}
		this.set({ kind: "thinking" });
		try {
			return await this.transcribe(audio);
		} finally {
			this.set(this.readyStatus());
		}
	}

	private readyStatus(): VoiceStatus {
		if (this.status.kind === "error") return this.status;
		return this.ready ?? { kind: "loading", progress: 0 };
	}

	transcribe(audio16k: Float32Array): Promise<string> {
		if (!this.worker) this.loadModel();
		const id = this.nextId++;
		return new Promise((resolve, reject) => {
			this.waiting.set(id, { resolve, reject });
			this.worker?.postMessage({ type: "transcribe", id, audio: audio16k }, [
				audio16k.buffer,
			]);
		});
	}

	dispose() {
		this.disposed = true;
		this.worker?.terminate();
		this.worker = null;
		for (const t of this.stream?.getTracks() ?? []) t.stop();
		this.stream = null;
	}
}
