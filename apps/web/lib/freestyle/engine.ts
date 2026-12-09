/**
 * Freestyle mode: the loop engine.
 *
 * Plays a beat as separate stems in a loop and lets spoken commands reshape it
 * while it runs. Each stem goes through:
 *
 *   slices -> mute -> level -> high-pass -> low-pass -> HRTF panner -> master
 *                                                  \-> reverb send ------^
 *
 * Drums are scheduled as 16th-note slices so swing can move the off-beats.
 * Everything else plays in bar-long slices. Tempo changes swap in a
 * pitch-preserving stretched copy of each stem. Mutes land on the next beat and
 * "bring it back" lands on the next bar, so changes stay on the grid.
 *
 * The same class drives an OfflineAudioContext, which is how the tests check
 * what a command does to the sound.
 */

import type { Action, FilterMode, StemRole, Target } from "./commands";
import { sliceBuffer, stretchBuffer } from "./dsp";

export type StemInput = { role: StemRole; name: string; buffer: AudioBuffer };

export type StemState = {
	id: string;
	name: string;
	role: StemRole;
	muted: boolean;
	gainDb: number;
	pan: number;
	distance: number;
	height: number;
	behind: boolean;
	orbit: boolean;
	filter: FilterMode;
	reverb: number;
};

export type EngineState = {
	stems: StemState[];
	sourceBpm: number;
	bpm: number;
	swing: number;
	solo: string[] | null;
	cut: boolean;
};

export type LoopSpec = { bpm: number; startSec: number; bars: number };

const DRUM_ROLES: StemRole[] = ["kick", "snare", "hats", "perc"];
const LOOKAHEAD = 0.15;
const TICK_MS = 25;
const XFADE = 0.004;

const DEFAULTS: Record<
	StemRole,
	Pick<StemState, "pan" | "distance" | "height" | "reverb">
> = {
	kick: { pan: -0.06, distance: 2.2, height: -0.2, reverb: 0.05 },
	snare: { pan: 0.18, distance: 2.6, height: 0, reverb: 0.15 },
	hats: { pan: 0.55, distance: 2.8, height: 0.4, reverb: 0.1 },
	perc: { pan: -0.55, distance: 3, height: 0.2, reverb: 0.15 },
	bass: { pan: 0.04, distance: 1.2, height: -0.4, reverb: 0.02 },
	music: { pan: -0.35, distance: 3.6, height: 0.3, reverb: 0.25 },
	vocals: { pan: -0.1, distance: 4, height: 0.5, reverb: 0.2 },
};

export const STEM_COLORS: Record<StemRole, string> = {
	kick: "#ff5d3a",
	snare: "#ffd23f",
	hats: "#4fd1ff",
	perc: "#b388ff",
	bass: "#ff3d9a",
	music: "#7dff8a",
	vocals: "#ffffff",
};

const clamp = (v: number, lo: number, hi: number) =>
	Math.min(hi, Math.max(lo, v));
const dbToGain = (db: number) => 10 ** (db / 20);

const impulse = (ctx: BaseAudioContext, seconds: number, decay: number) => {
	const len = Math.floor(seconds * ctx.sampleRate);
	const b = ctx.createBuffer(2, len, ctx.sampleRate);
	let seed = 99;
	for (let c = 0; c < 2; c++) {
		const d = b.getChannelData(c);
		for (let i = 0; i < len; i++) {
			seed = (seed * 16807) % 2147483647;
			const r = (seed / 2147483647) * 2 - 1;
			d[i] = r * (1 - i / len) ** decay;
		}
	}
	return b;
};

type StemNodes = {
	input: GainNode;
	mute: GainNode;
	level: GainNode;
	hp: BiquadFilterNode;
	lp: BiquadFilterNode;
	panner: PannerNode;
	widen: StereoPannerNode;
	send: GainNode;
	analyser: AnalyserNode;
};

type Stem = {
	state: StemState;
	source: AudioBuffer;
	stretched: AudioBuffer;
	stretchedFor: number;
	nodes: StemNodes;
	/** Mute gain last scheduled (1 open, 0 closed) and its version. */
	muteTarget: number;
	muteSeq: number;
};

export class FreestyleEngine {
	readonly ctx: BaseAudioContext;
	readonly master: GainNode;
	/** Loudness match: split stems come out quiet, the demo comes out hot. */
	readonly trim: GainNode;
	readonly duck: GainNode;
	readonly output: AudioNode;
	private readonly reverb: ConvolverNode;
	private readonly compIn: AudioNode;
	private live = new Set<AudioBufferSourceNode>();
	private stems: Stem[] = [];
	private loop: LoopSpec = { bpm: 90, startSec: 0, bars: 4 };
	private swing = 50;
	private bpm = 90;
	private solo: string[] | null = null;
	private cut = false;
	private history: string[] = [];
	private initial = "";

	private timer: ReturnType<typeof setInterval> | null = null;
	private nextStep = 0;
	private nextStepTime = 0;
	private startTime = 0;
	private playing = false;
	private pending: Array<{
		grid: "beat" | "bar";
		run: (t: number) => void;
		tempo?: boolean;
	}> = [];
	/** A tempo change waiting for the next bar, so every stem switches at once. */
	private pendingBpm: number | null = null;
	private listeners = new Set<() => void>();

	constructor(ctx: BaseAudioContext) {
		this.ctx = ctx;
		const comp = ctx.createDynamicsCompressor();
		comp.threshold.value = -14;
		comp.ratio.value = 3;
		comp.attack.value = 0.005;
		comp.release.value = 0.15;
		this.master = ctx.createGain();
		this.master.gain.value = 0.9;
		this.duck = ctx.createGain();
		this.trim = ctx.createGain();
		this.reverb = ctx.createConvolver();
		this.reverb.buffer = impulse(ctx, 2.4, 2.6);
		const reverbReturn = ctx.createGain();
		reverbReturn.gain.value = 0.55;
		this.reverb.connect(reverbReturn).connect(comp);
		this.trim.connect(comp);
		comp.connect(this.master).connect(this.duck);
		this.output = this.duck;
		const l = ctx.listener;
		if (l.positionX) {
			l.positionX.value = 0;
			l.positionY.value = 0;
			l.positionZ.value = 0;
			l.forwardX.value = 0;
			l.forwardY.value = 0;
			l.forwardZ.value = -1;
			l.upX.value = 0;
			l.upY.value = 1;
			l.upZ.value = 0;
		}
		this.compIn = this.trim;
	}

	/* ------------------------------------------------------------------ */
	/* Loading                                                             */
	/* ------------------------------------------------------------------ */

	load(inputs: StemInput[], loop: LoopSpec) {
		this.stopTransport();
		for (const s of this.stems) {
			s.nodes.widen.disconnect();
			s.nodes.send.disconnect();
		}
		this.loop = loop;
		this.bpm = loop.bpm;
		this.pendingBpm = null;
		this.swing = 50;
		this.solo = null;
		this.cut = false;
		const loopDur = (60 / loop.bpm) * 4 * loop.bars;
		const counts = new Map<StemRole, number>();
		this.stems = inputs.map((inp) => {
			const n = (counts.get(inp.role) ?? 0) + 1;
			counts.set(inp.role, n);
			const source = sliceBuffer(this.ctx, inp.buffer, loop.startSec, loopDur);
			const state: StemState = {
				id: `${inp.role}-${n}`,
				name: inp.name,
				role: inp.role,
				muted: false,
				gainDb: 0,
				filter: "reset",
				behind: false,
				orbit: false,
				...DEFAULTS[inp.role],
				// A whole drum kit (no kick/snare/hats split) sits in the middle.
				...(inp.role === "perc" && /^drums?$/i.test(inp.name.trim())
					? { pan: 0, distance: 2.4, height: 0 }
					: {}),
			};
			return {
				state,
				source,
				stretched: source,
				stretchedFor: loop.bpm,
				nodes: this.buildNodes(),
				muteTarget: 1,
				muteSeq: 0,
			};
		});
		this.trim.gain.value = this.loudnessTrim();
		this.history = [];
		this.initial = this.serialize();
		this.applyAll(this.ctx.currentTime, true);
		this.emit();
	}

	/**
	 * Re-cut the same stems on a corrected loop grid (the tempo was read as
	 * half or double) and keep the mix, swing, solo, cut and undo history.
	 */
	regrid(inputs: StemInput[], loop: LoopSpec) {
		const factor = loop.bpm / this.loop.bpm;
		const scale = (json: string) => {
			const snap = JSON.parse(json) as { bpm: number };
			snap.bpm = Math.round(snap.bpm * factor * 10) / 10;
			return JSON.stringify(snap);
		};
		const mix = new Map(this.stems.map((s) => [s.state.id, { ...s.state }]));
		const history = this.history.map(scale);
		const initial = scale(this.initial);
		const { swing, solo, cut } = this;
		const bpm = (this.pendingBpm ?? this.bpm) * factor;
		this.load(inputs, loop);
		for (const s of this.stems) {
			const kept = mix.get(s.state.id);
			if (kept) s.state = { ...kept, name: s.state.name, role: s.state.role };
		}
		this.swing = swing;
		this.solo = solo;
		this.cut = cut;
		this.history = history;
		this.initial = initial;
		this.setBpm(bpm);
		this.applyAll(this.ctx.currentTime, true);
		this.emit();
	}

	/** Gain that brings the summed stems to about -16 dBFS RMS (max +18 dB). */
	private loudnessTrim() {
		if (this.stems.length === 0) return 1;
		const len = Math.max(...this.stems.map((s) => s.source.length));
		const sum = new Float32Array(len);
		for (const s of this.stems)
			for (let c = 0; c < s.source.numberOfChannels; c++) {
				const d = s.source.getChannelData(c);
				const k = 1 / s.source.numberOfChannels;
				for (let i = 0; i < d.length; i++) sum[i] += d[i] * k;
			}
		let e = 0;
		for (let i = 0; i < len; i += 2) e += sum[i] * sum[i];
		const rms = Math.sqrt(e / Math.max(1, len / 2));
		if (rms < 1e-5) return 1;
		return clamp(10 ** (-16 / 20) / rms, 0.25, 8);
	}

	private buildNodes(): StemNodes {
		const c = this.ctx;
		const input = c.createGain();
		const mute = c.createGain();
		const level = c.createGain();
		const hp = c.createBiquadFilter();
		hp.type = "highpass";
		hp.frequency.value = 20;
		const lp = c.createBiquadFilter();
		lp.type = "lowpass";
		lp.frequency.value = 20000;
		const panner = c.createPanner();
		panner.panningModel = "HRTF";
		panner.distanceModel = "inverse";
		panner.refDistance = 1.4;
		panner.rolloffFactor = 0.7;
		panner.maxDistance = 40;
		// HRTF alone barely moves low notes left or right (real heads work that
		// way), so a plain stereo pan after it makes "bass left" obvious.
		const widen = c.createStereoPanner();
		const send = c.createGain();
		const analyser = c.createAnalyser();
		analyser.fftSize = 512;
		input.connect(mute).connect(level).connect(hp).connect(lp);
		lp.connect(panner).connect(widen).connect(this.compIn);
		lp.connect(send).connect(this.reverb);
		mute.connect(analyser);
		return { input, mute, level, hp, lp, panner, widen, send, analyser };
	}

	/* ------------------------------------------------------------------ */
	/* State                                                               */
	/* ------------------------------------------------------------------ */

	getState(): EngineState {
		return {
			stems: this.stems.map((s) => ({ ...s.state })),
			sourceBpm: this.loop.bpm,
			bpm: this.pendingBpm ?? this.bpm,
			swing: this.swing,
			solo: this.solo ? [...this.solo] : null,
			cut: this.cut,
		};
	}

	get isPlaying() {
		return this.playing;
	}

	get loopSpec() {
		return { ...this.loop };
	}

	subscribe(fn: () => void) {
		this.listeners.add(fn);
		return () => this.listeners.delete(fn);
	}

	private emit() {
		for (const fn of this.listeners) fn();
	}

	private serialize() {
		return JSON.stringify({
			stems: this.stems.map((s) => s.state),
			bpm: this.pendingBpm ?? this.bpm,
			swing: this.swing,
			solo: this.solo,
			cut: this.cut,
		});
	}

	private restore(json: string) {
		const snap = JSON.parse(json) as {
			stems: StemState[];
			bpm: number;
			swing: number;
			solo: string[] | null;
			cut: boolean;
		};
		snap.stems.forEach((st, i) => {
			if (this.stems[i]) this.stems[i].state = { ...st };
		});
		this.swing = snap.swing;
		this.solo = snap.solo;
		this.cut = snap.cut;
		this.setBpm(snap.bpm);
	}

	/** Stems a target names. Falls back to similar roles when one is missing. */
	resolve(target: Target): Stem[] {
		if (target === "all") return this.stems;
		if (target === "drums")
			return this.stems.filter((s) => DRUM_ROLES.includes(s.state.role));
		const exact = this.stems.filter((s) => s.state.role === target);
		if (exact.length > 0) return exact;
		const near: Partial<Record<StemRole, StemRole[]>> = {
			perc: ["hats", "snare"],
			vocals: ["music"],
			snare: ["perc"],
			hats: ["perc"],
		};
		for (const r of near[target] ?? []) {
			const hit = this.stems.filter((s) => s.state.role === r);
			if (hit.length > 0) return hit;
		}
		return [];
	}

	private resolveAll(targets: Target[]): Stem[] {
		const set = new Set<Stem>();
		for (const t of targets) for (const s of this.resolve(t)) set.add(s);
		return [...set];
	}

	/** Apply parsed actions. Returns a note for anything it could not do. */
	apply(actions: Action[]): string[] {
		if (actions.length === 0) return [];
		const notes: string[] = [];
		const undoOnly = actions.every((a) => a.type === "undo");
		if (!undoOnly) this.history.push(this.serialize());
		if (this.history.length > 50) this.history.shift();

		for (const a of actions) {
			if ("targets" in a && this.resolveAll(a.targets).length === 0) {
				notes.push(`No ${a.targets.join("/")} in this beat`);
				continue;
			}
			this.applyOne(a);
		}
		this.applyAll(this.ctx.currentTime);
		this.emit();
		return notes;
	}

	private applyOne(a: Action) {
		const each = (targets: Target[], fn: (s: StemState) => void) => {
			for (const s of this.resolveAll(targets)) fn(s.state);
		};
		switch (a.type) {
			case "mute":
				each(a.targets, (s) => {
					s.muted = a.on;
				});
				if (!a.on) this.cut = false;
				if (this.solo && !a.on) {
					for (const s of this.resolveAll(a.targets))
						if (!this.solo.includes(s.state.id)) this.solo.push(s.state.id);
				}
				break;
			case "solo":
				this.solo = this.resolveAll(a.targets).map((s) => s.state.id);
				this.cut = false;
				break;
			case "cut":
				this.cut = true;
				break;
			case "restore":
				this.cut = false;
				this.solo = null;
				for (const s of this.stems) s.state.muted = false;
				break;
			case "gain":
				each(a.targets, (s) => {
					s.gainDb = clamp(s.gainDb + a.db, -30, 12);
				});
				break;
			case "pan":
				each(a.targets, (s) => {
					s.pan = clamp(a.to ?? s.pan + (a.by ?? 0), -1, 1);
				});
				break;
			case "distance":
				each(a.targets, (s) => {
					s.distance = clamp(a.to ?? s.distance * (a.factor ?? 1), 0.5, 14);
				});
				break;
			case "height":
				each(a.targets, (s) => {
					s.height = a.to;
				});
				break;
			case "behind":
				each(a.targets, (s) => {
					s.behind = a.on;
				});
				break;
			case "orbit":
				each(a.targets, (s) => {
					s.orbit = a.on;
				});
				break;
			case "filter":
				each(a.targets, (s) => {
					s.filter = a.mode === "bright" ? "reset" : a.mode;
				});
				break;
			case "reverb":
				each(a.targets, (s) => {
					s.reverb = clamp(s.reverb + a.by, 0, 1);
				});
				break;
			case "tempo": {
				const base = this.loop.bpm;
				const now = this.pendingBpm ?? this.bpm;
				const next =
					a.mode === "half"
						? now / 2
						: a.mode === "double"
							? now * 2
							: a.mode === "normal"
								? base
								: a.mode === "set"
									? (a.bpm ?? base)
									: now + (a.by ?? 0);
				// Keep the stretch inside a range that still sounds like music.
				this.setBpm(clamp(next, base / 2.5, base * 2.2));
				break;
			}
			case "swing":
				this.swing = clamp(a.to ?? this.swing + (a.by ?? 0), 50, 75);
				break;
			case "play":
				this.start();
				break;
			case "stop":
				this.stopTransport();
				break;
			case "reset":
				this.restore(this.initial);
				break;
			case "undo": {
				const prev = this.history.pop();
				if (prev) this.restore(prev);
				break;
			}
		}
	}

	/**
	 * Change tempo, re-stretching stems so pitch stays put. While playing, the
	 * change lands on the next bar for every stem at once, so drums and the
	 * bar-long parts never drift apart.
	 */
	setBpm(bpm: number) {
		const target = Math.round(bpm * 10) / 10;
		if (target === (this.pendingBpm ?? this.bpm)) return;
		const ratio = this.loop.bpm / target;
		const next = this.stems.map((s) =>
			s.stretchedFor === target
				? s.stretched
				: stretchBuffer(this.ctx, s.source, ratio),
		);
		const commit = () => {
			this.stems.forEach((s, i) => {
				s.stretched = next[i];
				s.stretchedFor = target;
			});
			this.bpm = target;
			this.pendingBpm = null;
		};
		if (!this.playing) {
			commit();
			return;
		}
		this.pendingBpm = target;
		this.pending = this.pending.filter((p) => p.grid !== "bar" || !p.tempo);
		this.pending.push({ grid: "bar", run: commit, tempo: true });
	}

	/* ------------------------------------------------------------------ */
	/* Parameters -> nodes                                                 */
	/* ------------------------------------------------------------------ */

	private audible(s: StemState) {
		if (this.cut || s.muted) return false;
		if (this.solo) return this.solo.includes(s.id);
		return true;
	}

	/** Azimuth from pan: hard left/right sit at 80 degrees, behind mirrors it. */
	positionOf(
		s: StemState,
		time = this.ctx.currentTime,
	): { x: number; y: number; z: number } {
		let az = s.pan * (Math.PI * 0.44);
		if (s.behind) az = Math.PI - az;
		if (s.orbit) {
			const barDur = (60 / this.bpm) * 4;
			az += ((time - this.startTime) / (barDur * 2)) * Math.PI * 2;
		}
		return {
			x: Math.sin(az) * s.distance,
			y: s.height,
			z: -Math.cos(az) * s.distance,
		};
	}

	private applyAll(t: number, immediate = false) {
		const tc = immediate ? 0.001 : 0.04;
		for (const stem of this.stems) {
			const s = stem.state;
			const n = stem.nodes;
			n.level.gain.setTargetAtTime(dbToGain(s.gainDb), t, tc);
			const lpHz = s.filter === "dark" ? 650 : 20000;
			const hpHz = s.filter === "thin" ? 900 : 20;
			n.lp.frequency.setTargetAtTime(lpHz, t, tc * 2);
			n.hp.frequency.setTargetAtTime(hpHz, t, tc * 2);
			n.send.gain.setTargetAtTime(
				clamp(s.reverb + s.distance * 0.04, 0, 1.2),
				t,
				tc,
			);
			n.widen.pan.setTargetAtTime(s.orbit ? 0 : s.pan * 0.6, t, tc * 2);
			if (!s.orbit) {
				const p = this.positionOf(s, t);
				n.panner.positionX.setTargetAtTime(p.x, t, tc * 2);
				n.panner.positionY.setTargetAtTime(p.y, t, tc * 2);
				n.panner.positionZ.setTargetAtTime(p.z, t, tc * 2);
			}
		}
		// Mutes, solo and cut wait for the grid so the groove never trips:
		// a part drops on the next beat and comes back on the next bar. Each
		// change carries its own target, and a later change to the same stem
		// cancels an earlier one that has not landed yet.
		for (const stem of this.stems) {
			const want = this.audible(stem.state) ? 1 : 0;
			if (!immediate && this.playing && want === stem.muteTarget) continue;
			stem.muteTarget = want;
			const seq = ++stem.muteSeq;
			const land = (at: number) => {
				if (stem.muteSeq === seq)
					stem.nodes.mute.gain.setTargetAtTime(want, at, 0.006);
			};
			if (immediate || !this.playing) land(t);
			else this.pending.push({ grid: want === 1 ? "bar" : "beat", run: land });
		}
	}

	/* ------------------------------------------------------------------ */
	/* Transport                                                           */
	/* ------------------------------------------------------------------ */

	private get stepDur() {
		return 60 / this.bpm / 4;
	}

	private get totalSteps() {
		return this.loop.bars * 16;
	}

	/** Current loop position in 16th steps (fractional), for visuals. */
	playhead(): number {
		if (!this.playing) return 0;
		const behind = (this.nextStepTime - this.ctx.currentTime) / this.stepDur;
		return (
			(((this.nextStep - behind) % this.totalSteps) + this.totalSteps) %
			this.totalSteps
		);
	}

	start() {
		if (this.playing || !(this.ctx instanceof AudioContext)) return;
		const ctx = this.ctx;
		void ctx.resume();
		this.playing = true;
		this.nextStep = 0;
		this.nextStepTime = ctx.currentTime + 0.08;
		this.startTime = this.nextStepTime;
		this.timer = setInterval(() => this.tick(), TICK_MS);
		this.tick();
		this.emit();
	}

	private stopTransport() {
		if (this.timer) clearInterval(this.timer);
		this.timer = null;
		if (this.playing) {
			this.playing = false;
			const t = this.ctx.currentTime;
			for (const src of this.live) {
				try {
					src.stop(t + 0.01);
				} catch {
					// already ended
				}
			}
			this.live.clear();
			// A tempo change still waiting for its bar applies now.
			for (const p of this.pending) if (p.tempo) p.run(t);
			this.pending = [];
			this.applyAll(t, true);
		}
		this.emit();
	}

	stop() {
		this.stopTransport();
	}

	private tick() {
		const horizon = this.ctx.currentTime + LOOKAHEAD;
		while (this.nextStepTime < horizon) {
			this.scheduleStep(this.nextStep, this.nextStepTime);
			this.nextStepTime += this.stepDur;
			this.nextStep++;
		}
	}

	/** Schedule one 16th step of every stem at time t. Public for offline use. */
	scheduleStep(step: number, t: number) {
		const li = step % this.totalSteps;

		if (li % 4 === 0 && this.pending.length > 0) {
			const isBar = li % 16 === 0;
			const keep: typeof this.pending = [];
			for (const p of this.pending) {
				if (p.grid === "beat" || isBar) p.run(t);
				else keep.push(p);
			}
			this.pending = keep;
		}
		// Read the step length after a queued tempo change has landed.
		const sd = this.stepDur;

		for (const stem of this.stems) {
			const s = stem.state;
			if (s.orbit) {
				const p = this.positionOf(s, t + sd);
				stem.nodes.panner.positionX.linearRampToValueAtTime(p.x, t + sd);
				stem.nodes.panner.positionY.linearRampToValueAtTime(p.y, t + sd);
				stem.nodes.panner.positionZ.linearRampToValueAtTime(p.z, t + sd);
			}
			const buf = stem.stretched;
			if (DRUM_ROLES.includes(s.role)) {
				const delay = li % 2 === 1 ? ((this.swing / 100) * 2 - 1) * sd : 0;
				this.playSlice(stem, buf, t + delay, li * sd, sd - delay);
			} else if (li % 16 === 0) {
				const barDur = sd * 16;
				this.playSlice(stem, buf, t, (li / 16) * barDur, barDur);
			}
		}
	}

	private playSlice(
		stem: Stem,
		buf: AudioBuffer,
		at: number,
		offset: number,
		dur: number,
	) {
		if (offset >= buf.duration) return;
		const src = this.ctx.createBufferSource();
		src.buffer = buf;
		const env = this.ctx.createGain();
		env.gain.setValueAtTime(0, at);
		env.gain.linearRampToValueAtTime(1, at + XFADE);
		env.gain.setValueAtTime(1, at + dur);
		env.gain.linearRampToValueAtTime(0, at + dur + XFADE);
		src.connect(env).connect(stem.nodes.input);
		src.start(at, offset, Math.min(dur + XFADE * 2, buf.duration - offset));
		this.live.add(src);
		src.onended = () => {
			env.disconnect();
			this.live.delete(src);
		};
	}

	/** Schedule whole bars from time 0 (offline rendering and tests). */
	scheduleBars(bars: number, from = 0) {
		this.startTime = from;
		this.playing = true;
		for (let i = 0; i < bars * 16; i++)
			this.scheduleStep(i, from + i * this.stepDur);
		this.playing = false;
	}

	/** Per-stem loudness 0..1 for the stage visuals. */
	levels(): number[] {
		const buf = new Float32Array(512);
		return this.stems.map((s) => {
			s.nodes.analyser.getFloatTimeDomainData(buf);
			let e = 0;
			for (let i = 0; i < buf.length; i++) e += buf[i] * buf[i];
			return clamp(Math.sqrt(e / buf.length) * 4, 0, 1);
		});
	}

	isAudible(id: string) {
		const s = this.stems.find((x) => x.state.id === id);
		return s ? this.audible(s.state) : false;
	}

	/** Save an undo point (the stage calls this when a drag starts). */
	snapshot() {
		this.history.push(this.serialize());
	}

	/** Drag on the stage: set a stem's place directly. */
	place(id: string, pan: number, distance: number, behind: boolean) {
		const s = this.stems.find((x) => x.state.id === id);
		if (!s) return;
		s.state.pan = clamp(pan, -1, 1);
		s.state.distance = clamp(distance, 0.5, 14);
		s.state.behind = behind;
		s.state.orbit = false;
		this.applyAll(this.ctx.currentTime);
		this.emit();
	}

	/** Lower the beat while you speak a command. */
	setDucked(on: boolean) {
		this.duck.gain.setTargetAtTime(on ? 0.3 : 1, this.ctx.currentTime, 0.03);
	}

	dispose() {
		this.stopTransport();
		this.listeners.clear();
	}
}
