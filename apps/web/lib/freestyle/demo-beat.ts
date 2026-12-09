/**
 * Freestyle mode: a built-in demo beat, synthesised in the browser.
 *
 * Four bars of boom-bap in F minor at 90 BPM, rendered stem by stem so every
 * part is clean and separate. It ships with the repo, so the mode works with
 * no files and no licences to worry about.
 */

import type { StemRole } from "./commands";

export const DEMO_BPM = 90;
export const DEMO_BARS = 4;
const SR = 44100;
const STEP = 60 / DEMO_BPM / 4;
const LEN = Math.ceil(STEP * 16 * DEMO_BARS * SR);

const midi = (n: number) => 440 * 2 ** ((n - 69) / 12);

// Two-bar drum patterns (16th-note steps), repeated.
const KICK = [
	[0, 7, 10],
	[0, 2, 10, 13],
];
const SNARE = [
	[4, 12],
	[4, 12, 15],
];
const HATS = [
	[0, 2, 4, 6, 8, 10, 12, 14],
	[0, 2, 4, 6, 8, 10, 12],
];
const OPEN_HAT = [[], [14]];
// Fm9, Dbmaj9, Bbm9, C7b9
const CHORDS = [
	[53, 56, 60, 63, 67],
	[49, 53, 56, 60, 63],
	[46, 49, 53, 56, 60],
	[48, 52, 55, 58, 61],
];
const ROOTS = [29, 25, 34, 24];

type Voice = (ctx: OfflineAudioContext, at: number, out: AudioNode) => void;

const noiseBuffer = (ctx: BaseAudioContext, seconds: number) => {
	const b = ctx.createBuffer(
		1,
		Math.ceil(seconds * ctx.sampleRate),
		ctx.sampleRate,
	);
	const d = b.getChannelData(0);
	let seed = 1234567;
	for (let i = 0; i < d.length; i++) {
		seed = (seed * 1103515245 + 12345) & 0x7fffffff;
		d[i] = (seed / 0x7fffffff) * 2 - 1;
	}
	return b;
};

const kick: Voice = (ctx, at, out) => {
	const o = ctx.createOscillator();
	const g = ctx.createGain();
	o.frequency.setValueAtTime(155, at);
	o.frequency.exponentialRampToValueAtTime(46, at + 0.11);
	g.gain.setValueAtTime(0.0001, at);
	g.gain.exponentialRampToValueAtTime(1, at + 0.004);
	g.gain.exponentialRampToValueAtTime(0.0001, at + 0.42);
	o.connect(g).connect(out);
	o.start(at);
	o.stop(at + 0.45);
};

const snare =
	(noise: AudioBuffer): Voice =>
	(ctx, at, out) => {
		const n = ctx.createBufferSource();
		n.buffer = noise;
		const bp = ctx.createBiquadFilter();
		bp.type = "bandpass";
		bp.frequency.value = 2200;
		bp.Q.value = 0.6;
		const ng = ctx.createGain();
		ng.gain.setValueAtTime(0.7, at);
		ng.gain.exponentialRampToValueAtTime(0.0001, at + 0.22);
		n.connect(bp).connect(ng).connect(out);
		n.start(at, Math.random() * 0.5, 0.3);
		const o = ctx.createOscillator();
		o.type = "triangle";
		o.frequency.setValueAtTime(210, at);
		o.frequency.exponentialRampToValueAtTime(160, at + 0.08);
		const og = ctx.createGain();
		og.gain.setValueAtTime(0.5, at);
		og.gain.exponentialRampToValueAtTime(0.0001, at + 0.12);
		o.connect(og).connect(out);
		o.start(at);
		o.stop(at + 0.15);
	};

const hat =
	(noise: AudioBuffer, open: boolean, vel: number): Voice =>
	(ctx, at, out) => {
		const n = ctx.createBufferSource();
		n.buffer = noise;
		const hp = ctx.createBiquadFilter();
		hp.type = "highpass";
		hp.frequency.value = 7500;
		const g = ctx.createGain();
		const len = open ? 0.28 : 0.045;
		g.gain.setValueAtTime(0.35 * vel, at);
		g.gain.exponentialRampToValueAtTime(0.0001, at + len);
		n.connect(hp).connect(g).connect(out);
		n.start(at, Math.random() * 0.5, len + 0.02);
	};

const bassNote =
	(note: number, dur: number): Voice =>
	(ctx, at, out) => {
		const o = ctx.createOscillator();
		o.type = "sine";
		o.frequency.setValueAtTime(midi(note + 12) * 1.04, at);
		o.frequency.exponentialRampToValueAtTime(midi(note + 12), at + 0.06);
		const sat = ctx.createWaveShaper();
		const curve = new Float32Array(256);
		for (let i = 0; i < 256; i++) {
			const x = (i / 255) * 2 - 1;
			curve[i] = Math.tanh(2.2 * x);
		}
		sat.curve = curve;
		const g = ctx.createGain();
		g.gain.setValueAtTime(0.0001, at);
		g.gain.exponentialRampToValueAtTime(0.55, at + 0.01);
		g.gain.setTargetAtTime(0.0001, at + dur * 0.85, 0.05);
		o.connect(sat).connect(g).connect(out);
		o.start(at);
		o.stop(at + dur + 0.3);
	};

const chord =
	(notes: number[], dur: number, level: number): Voice =>
	(ctx, at, out) => {
		const lp = ctx.createBiquadFilter();
		lp.type = "lowpass";
		lp.frequency.setValueAtTime(2600, at);
		lp.frequency.exponentialRampToValueAtTime(900, at + dur);
		const g = ctx.createGain();
		g.gain.setValueAtTime(0.0001, at);
		g.gain.exponentialRampToValueAtTime(level, at + 0.015);
		g.gain.exponentialRampToValueAtTime(level * 0.35, at + dur * 0.6);
		g.gain.setTargetAtTime(0.0001, at + dur, 0.08);
		lp.connect(g).connect(out);
		const trem = ctx.createOscillator();
		trem.frequency.value = 4.2;
		const tremDepth = ctx.createGain();
		tremDepth.gain.value = level * 0.12;
		trem.connect(tremDepth).connect(g.gain);
		trem.start(at);
		trem.stop(at + dur + 0.6);
		for (const n of notes) {
			for (const [type, mult, amp] of [
				["sine", 1, 0.16],
				["triangle", 2.0, 0.035],
				["sine", 4.0, 0.012],
			] as const) {
				const o = ctx.createOscillator();
				o.type = type;
				o.frequency.value = midi(n) * mult;
				o.detune.value = (Math.random() - 0.5) * 8;
				const og = ctx.createGain();
				og.gain.value = amp;
				o.connect(og).connect(lp);
				o.start(at);
				o.stop(at + dur + 0.6);
			}
		}
	};

const render = async (
	schedule: (ctx: OfflineAudioContext, out: AudioNode) => void,
) => {
	const ctx = new OfflineAudioContext(2, LEN, SR);
	const bus = ctx.createGain();
	bus.connect(ctx.destination);
	schedule(ctx, bus);
	return ctx.startRendering();
};

const at = (bar: number, step: number) => (bar * 16 + step) * STEP;

export type DemoStem = { role: StemRole; name: string; buffer: AudioBuffer };

export const renderDemoBeat = async (): Promise<DemoStem[]> => {
	const scratch = new OfflineAudioContext(1, SR, SR);
	const noise = noiseBuffer(scratch, 1.2);

	const [kickB, snareB, hatsB, bassB, keysB] = await Promise.all([
		render((ctx, out) => {
			for (let bar = 0; bar < DEMO_BARS; bar++)
				for (const s of KICK[bar % 2]) kick(ctx, at(bar, s), out);
		}),
		render((ctx, out) => {
			const v = snare(noise);
			for (let bar = 0; bar < DEMO_BARS; bar++)
				for (const s of SNARE[bar % 2]) {
					const g = ctx.createGain();
					g.gain.value = s === 15 ? 0.35 : 1;
					g.connect(out);
					v(ctx, at(bar, s), g);
				}
		}),
		render((ctx, out) => {
			for (let bar = 0; bar < DEMO_BARS; bar++) {
				for (const s of HATS[bar % 2])
					hat(noise, false, s % 4 === 0 ? 1 : 0.6)(ctx, at(bar, s), out);
				for (const s of OPEN_HAT[bar % 2])
					hat(noise, true, 0.8)(ctx, at(bar, s), out);
			}
		}),
		render((ctx, out) => {
			for (let bar = 0; bar < DEMO_BARS; bar++) {
				const root = ROOTS[bar];
				const hits = KICK[bar % 2];
				hits.forEach((s, i) => {
					const next = hits[i + 1] ?? 16;
					bassNote(root, (next - s) * STEP)(ctx, at(bar, s), out);
				});
			}
		}),
		render((ctx, out) => {
			for (let bar = 0; bar < DEMO_BARS; bar++) {
				chord(CHORDS[bar], STEP * 9, 0.5)(ctx, at(bar, 0), out);
				chord(CHORDS[bar].slice(1), STEP * 5, 0.3)(ctx, at(bar, 10), out);
			}
		}),
	]);

	return [
		{ role: "kick", name: "Kick", buffer: kickB },
		{ role: "snare", name: "Snare", buffer: snareB },
		{ role: "hats", name: "Hats", buffer: hatsB },
		{ role: "bass", name: "808", buffer: bassB },
		{ role: "music", name: "Keys", buffer: keysB },
	];
};
