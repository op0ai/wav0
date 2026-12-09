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

	constructor(private readonly model = DEFAULT_ASR_MODEL) {}

	onStatus(fn: (s: VoiceStatus) => void) {
		this.listeners.add(fn);
		return () => this.listeners.delete(fn);
	}

	private set(s: VoiceStatus) {
		this.status = s;
		for (const fn of this.listeners) fn(s);
	}

	/** Start the speech model download/compile. Safe to call more than once. */
	loadModel() {
		if (this.worker) return;
		this.worker = new Worker(new URL("./voice.worker.ts", import.meta.url), {
			type: "module",
		});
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
				}
				this.set({ kind: "error", message: m.message });
			}
		};
		this.worker.postMessage({ type: "load", model: this.model });
	}

	/** Ask for the mic and wire it into the engine's context. */
	async attachMic(ctx: AudioContext) {
		if (this.stream) return;
		this.ctx = ctx;
		this.stream = await navigator.mediaDevices.getUserMedia({
			audio: {
				echoCancellation: true,
				noiseSuppression: true,
				autoGainControl: true,
			},
		});
		const url = URL.createObjectURL(
			new Blob([CAPTURE_WORKLET], { type: "text/javascript" }),
		);
		await ctx.audioWorklet.addModule(url);
		URL.revokeObjectURL(url);
		const mic = ctx.createMediaStreamSource(this.stream);
		this.capture = new AudioWorkletNode(ctx, "freestyle-capture");
		this.capture.port.onmessage = (e) =>
			this.chunks.push(e.data as Float32Array);
		const sink = ctx.createGain();
		sink.gain.value = 0;
		mic.connect(this.capture).connect(sink).connect(ctx.destination);
		this.takeGate = ctx.createGain();
		mic.connect(this.takeGate);
	}

	beginCommand() {
		if (!this.capture || !this.ctx) return false;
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
		await new Promise((r) => setTimeout(r, 60));
		const audio = await resampleTo16k(this.chunks, this.ctx.sampleRate);
		this.chunks = [];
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
		this.worker?.terminate();
		this.worker = null;
		for (const t of this.stream?.getTracks() ?? []) t.stop();
		this.stream = null;
	}
}
