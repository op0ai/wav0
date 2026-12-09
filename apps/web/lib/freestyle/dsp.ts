/**
 * Freestyle mode: small DSP helpers that run on the main thread.
 *
 * - `stretchBuffer`: pitch-preserving time stretch (WSOLA), so "half-time" and
 *   "90 bpm" change the tempo without turning the beat into chipmunks or mud.
 * - `detectTempo`: onset-envelope autocorrelation, good enough to lock a loop.
 * - `quickSplit`: a rough three-band split for a full beat when no real stem
 *   splitter is running. It is honest about being rough.
 */

const hann = (n: number): Float32Array => {
	const w = new Float32Array(n);
	for (let i = 0; i < n; i++)
		w[i] = 0.5 - 0.5 * Math.cos((2 * Math.PI * i) / n);
	return w;
};

const FRAME = 2048;
const HOP_OUT = FRAME / 2;
const SEARCH = 512;
const CORR_LEN = 1024;
const DECIMATE = 4;

/**
 * WSOLA time stretch. `ratio` is output duration / input duration
 * (2 = half-time, 0.5 = double-time). Positions are searched on the mono sum
 * and applied to every channel so the stereo image stays intact.
 */
export const stretchChannels = (
	channels: Float32Array[],
	ratio: number,
): Float32Array[] => {
	if (Math.abs(ratio - 1) < 1e-3) return channels.map((c) => c.slice());
	const inLen = channels[0].length;
	const outLen = Math.round(inLen * ratio);
	const win = hann(FRAME);
	const hopIn = HOP_OUT / ratio;

	const mono = new Float32Array(inLen);
	for (const c of channels) for (let i = 0; i < inLen; i++) mono[i] += c[i];

	const outs = channels.map(() => new Float32Array(outLen + FRAME));
	const norm = new Float32Array(outLen + FRAME);

	let prev = 0;
	for (let k = 0; k * HOP_OUT < outLen; k++) {
		const nominal = Math.round(k * hopIn);
		let pos = nominal;
		if (k > 0) {
			const natural = prev + HOP_OUT;
			let best = -Infinity;
			const lo = Math.max(0, nominal - SEARCH);
			const hi = Math.min(inLen - FRAME - 1, nominal + SEARCH);
			for (let cand = lo; cand <= hi; cand += 2) {
				let s = 0;
				for (let j = 0; j < CORR_LEN; j += DECIMATE) {
					const a = natural + j;
					if (a >= inLen) break;
					s += mono[cand + j] * mono[a];
				}
				if (s > best) {
					best = s;
					pos = cand;
				}
			}
			if (hi < lo) pos = Math.max(0, Math.min(nominal, inLen - FRAME - 1));
		}
		const outAt = k * HOP_OUT;
		for (let ch = 0; ch < channels.length; ch++) {
			const src = channels[ch];
			const dst = outs[ch];
			for (let j = 0; j < FRAME; j++) {
				const si = pos + j;
				if (si >= inLen) break;
				dst[outAt + j] += src[si] * win[j];
			}
		}
		for (let j = 0; j < FRAME; j++) norm[outAt + j] += win[j];
		prev = pos;
	}
	return outs.map((o) => {
		const r = new Float32Array(outLen);
		for (let i = 0; i < outLen; i++) r[i] = norm[i] > 1e-3 ? o[i] / norm[i] : 0;
		return r;
	});
};

export const stretchBuffer = (
	ctx: BaseAudioContext,
	buffer: AudioBuffer,
	ratio: number,
): AudioBuffer => {
	const chans: Float32Array[] = [];
	for (let c = 0; c < buffer.numberOfChannels; c++)
		chans.push(buffer.getChannelData(c));
	const out = stretchChannels(chans, ratio);
	const b = ctx.createBuffer(out.length, out[0].length, buffer.sampleRate);
	for (let c = 0; c < out.length; c++)
		b.copyToChannel(out[c] as Float32Array<ArrayBuffer>, c);
	return b;
};

/** Copy a time range of a buffer, looping from the start if it runs short. */
export const sliceBuffer = (
	ctx: BaseAudioContext,
	buffer: AudioBuffer,
	startSec: number,
	durSec: number,
): AudioBuffer => {
	const sr = buffer.sampleRate;
	const start = Math.max(0, Math.round(startSec * sr));
	const len = Math.max(1, Math.round(durSec * sr));
	const out = ctx.createBuffer(buffer.numberOfChannels, len, sr);
	for (let c = 0; c < buffer.numberOfChannels; c++) {
		const src = buffer.getChannelData(c);
		const dst = out.getChannelData(c);
		for (let i = 0; i < len; i++) {
			const si = start + i;
			dst[i] = si < src.length ? src[si] : 0;
		}
	}
	return out;
};

/* ------------------------------------------------------------------------ */
/* Tempo                                                                     */
/* ------------------------------------------------------------------------ */

const onsetEnvelope = (
	buffer: AudioBuffer,
	hop = 512,
): { env: Float32Array; rate: number } => {
	const sr = buffer.sampleRate;
	const data = new Float32Array(buffer.length);
	for (let c = 0; c < buffer.numberOfChannels; c++) {
		const d = buffer.getChannelData(c);
		for (let i = 0; i < d.length; i++) data[i] += d[i];
	}
	const frames = Math.floor(data.length / hop);
	const energy = new Float32Array(frames);
	for (let f = 0; f < frames; f++) {
		let e = 0;
		for (let j = 0; j < hop; j++) {
			const v = data[f * hop + j];
			e += v * v;
		}
		energy[f] = Math.log(1e-6 + e);
	}
	const env = new Float32Array(frames);
	for (let f = 1; f < frames; f++)
		env[f] = Math.max(0, energy[f] - energy[f - 1]);
	return { env, rate: sr / hop };
};

export type TempoEstimate = {
	bpm: number;
	firstOnsetSec: number;
	confidence: number;
};

/**
 * Autocorrelate the onset envelope over 70-160 BPM. Rap tempos sit there, and
 * the range keeps the estimate from flipping to half or double.
 */
export const detectTempo = (buffer: AudioBuffer): TempoEstimate => {
	const { env, rate } = onsetEnvelope(buffer);
	const mean = env.reduce((a, b) => a + b, 0) / Math.max(1, env.length);
	const x = env.map((v) => v - mean);
	let bestLag = 0;
	let best = -Infinity;
	let total = 0;
	const minLag = Math.floor((60 / 160) * rate);
	const maxLag = Math.ceil((60 / 70) * rate);
	const scores: number[] = [];
	for (let lag = minLag; lag <= maxLag; lag++) {
		let s = 0;
		for (let i = 0; i + lag < x.length; i++) s += x[i] * x[i + lag];
		// Reward lags whose double is also strong (bar-level periodicity).
		let s2 = 0;
		for (let i = 0; i + 2 * lag < x.length; i++) s2 += x[i] * x[i + 2 * lag];
		const score = s + 0.5 * s2;
		scores.push(score);
		total += Math.abs(score);
		if (score > best) {
			best = score;
			bestLag = lag;
		}
	}
	// Parabolic interpolation around the peak for sub-frame precision.
	const i = bestLag - minLag;
	let lag = bestLag;
	if (i > 0 && i < scores.length - 1) {
		const a = scores[i - 1];
		const b = scores[i];
		const c = scores[i + 1];
		const d = a - 2 * b + c;
		if (d !== 0) lag = bestLag + (0.5 * (a - c)) / d;
	}
	const bpm = Math.round(((60 * rate) / lag) * 10) / 10;

	let peak = 0;
	for (const v of env) peak = Math.max(peak, v);
	let first = 0;
	for (let f = 0; f < env.length; f++) {
		if (env[f] > peak * 0.35) {
			first = f;
			break;
		}
	}
	return {
		bpm,
		firstOnsetSec: Math.max(0, first / rate - 0.01),
		confidence: total > 0 ? best / (total / scores.length) : 0,
	};
};

/* ------------------------------------------------------------------------ */
/* Rough split                                                               */
/* ------------------------------------------------------------------------ */

const renderFiltered = async (
	buffer: AudioBuffer,
	build: (ctx: OfflineAudioContext, src: AudioNode) => AudioNode,
): Promise<AudioBuffer> => {
	const ctx = new OfflineAudioContext(
		buffer.numberOfChannels,
		buffer.length,
		buffer.sampleRate,
	);
	const src = ctx.createBufferSource();
	src.buffer = buffer;
	build(ctx, src).connect(ctx.destination);
	src.start();
	return ctx.startRendering();
};

const biquads = (
	ctx: BaseAudioContext,
	input: AudioNode,
	type: BiquadFilterType,
	freq: number,
	count = 2,
): AudioNode => {
	let node = input;
	for (let i = 0; i < count; i++) {
		const f = ctx.createBiquadFilter();
		f.type = type;
		f.frequency.value = freq;
		f.Q.value = Math.SQRT1_2;
		node.connect(f);
		node = f;
	}
	return node;
};

/** Low (kick + bass), mid (music, snare body) and high (hats, air). */
export const quickSplit = async (buffer: AudioBuffer) => {
	const [low, mid, high] = await Promise.all([
		renderFiltered(buffer, (ctx, src) => biquads(ctx, src, "lowpass", 160)),
		renderFiltered(buffer, (ctx, src) =>
			biquads(ctx, biquads(ctx, src, "highpass", 160), "lowpass", 5500),
		),
		renderFiltered(buffer, (ctx, src) => biquads(ctx, src, "highpass", 5500)),
	]);
	return { low, mid, high };
};
