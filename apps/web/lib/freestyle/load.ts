/**
 * Freestyle mode: getting a beat in.
 *
 * Three ways, best first:
 * 1. Drop stems you already have (file names say which part is which).
 * 2. Drop one beat while the local splitter runs (tooling/freestyle-splitter):
 *    open-weight models split it into kick, snare, hats, bass and music.
 * 3. Drop one beat with no splitter: a rough low / mid / high split.
 */

import { findTargets, normalise, type StemRole } from "./commands";
import { detectTempo } from "./dsp";
import type { LoopSpec, StemInput } from "./engine";

export const SPLITTER_URL = "http://127.0.0.1:7869";

const ROLE_ORDER: StemRole[] = [
	"kick",
	"snare",
	"hats",
	"perc",
	"bass",
	"music",
	"vocals",
];

export const roleFromName = (fileName: string): StemRole => {
	const base = fileName
		.replace(/\.[a-z0-9]+$/i, "")
		.replace(/[_()[\].-]+/g, " ");
	const text = normalise(base);
	// Splitter outputs name the drum piece last ("Drums ... (hh)"), so prefer
	// the most specific role in the name.
	const targets = findTargets(text).filter(
		(t): t is StemRole => t !== "all" && t !== "drums",
	);
	if (/\b(crash|ride|cymbal)\b/.test(text)) return "hats";
	if (/\b(toms?)\b/.test(text)) return "perc";
	for (const r of ROLE_ORDER) if (targets.includes(r)) return r;
	if (/\bdrums?\b/.test(text)) return "perc";
	return "music";
};

const rmsDb = (b: AudioBuffer) => {
	let e = 0;
	let n = 0;
	for (let c = 0; c < b.numberOfChannels; c++) {
		const d = b.getChannelData(c);
		for (let i = 0; i < d.length; i += 4) {
			e += d[i] * d[i];
			n++;
		}
	}
	return 10 * Math.log10(e / Math.max(1, n) + 1e-12);
};

const prettyName = (role: StemRole, fileName: string) => {
	const fallback: Record<StemRole, string> = {
		kick: "Kick",
		snare: "Snare",
		hats: "Hats",
		perc: "Perc",
		bass: "Bass",
		music: "Music",
		vocals: "Vocals",
	};
	if (/\b(crash)\b/i.test(fileName)) return "Crash";
	if (/\b(ride)\b/i.test(fileName)) return "Ride";
	if (/\btoms?\b/i.test(fileName)) return "Toms";
	return fallback[role];
};

export const decode = async (ctx: BaseAudioContext, data: ArrayBuffer) =>
	ctx.decodeAudioData(data);

/** Several files: one stem each. Near-silent stems are dropped. */
export const stemsFromFiles = async (
	ctx: BaseAudioContext,
	files: File[],
): Promise<StemInput[]> => {
	const out: StemInput[] = [];
	for (const f of files) {
		const buffer = await decode(ctx, await f.arrayBuffer());
		if (rmsDb(buffer) < -58) continue;
		const role = roleFromName(f.name);
		out.push({ role, name: prettyName(role, f.name), buffer });
	}
	return sortStems(out);
};

export const sortStems = (stems: StemInput[]) =>
	[...stems].sort(
		(a, b) => ROLE_ORDER.indexOf(a.role) - ROLE_ORDER.indexOf(b.role),
	);

export const splitterAvailable = async (): Promise<boolean> => {
	try {
		const r = await fetch(`${SPLITTER_URL}/health`, {
			signal: AbortSignal.timeout(800),
		});
		return r.ok;
	} catch {
		return false;
	}
};

type SplitResponse = {
	stems: Array<{ name: string; role: StemRole; wav: string }>;
	seconds: number;
};

const b64ToBuffer = (b64: string) => {
	const bin = atob(b64);
	const out = new Uint8Array(bin.length);
	for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
	return out.buffer;
};

/** Send one beat to the local splitter and decode the stems it returns. */
export const splitWithLocalModels = async (
	ctx: BaseAudioContext,
	file: File,
): Promise<{ stems: StemInput[]; seconds: number }> => {
	const r = await fetch(`${SPLITTER_URL}/split`, {
		method: "POST",
		headers: {
			"content-type": "application/octet-stream",
			"x-file-name": encodeURIComponent(file.name),
		},
		body: await file.arrayBuffer(),
	});
	if (!r.ok) throw new Error(`Splitter said ${r.status}: ${await r.text()}`);
	const res = (await r.json()) as SplitResponse;
	const stems: StemInput[] = [];
	for (const s of res.stems) {
		const buffer = await decode(ctx, b64ToBuffer(s.wav));
		if (rmsDb(buffer) < -58) continue;
		stems.push({ role: s.role, name: s.name, buffer });
	}
	return { stems: sortStems(stems), seconds: res.seconds };
};

/** Mix stems down (for tempo detection). */
export const mixdown = (
	ctx: BaseAudioContext,
	stems: StemInput[],
	roles?: StemRole[],
) => {
	const pick = roles ? stems.filter((s) => roles.includes(s.role)) : stems;
	const use = pick.length > 0 ? pick : stems;
	const len = Math.max(...use.map((s) => s.buffer.length));
	const sr = use[0].buffer.sampleRate;
	const out = ctx.createBuffer(1, len, sr);
	const d = out.getChannelData(0);
	for (const s of use)
		for (let c = 0; c < s.buffer.numberOfChannels; c++) {
			const x = s.buffer.getChannelData(c);
			for (let i = 0; i < x.length; i++) d[i] += x[i];
		}
	return out;
};

/** Find tempo and a loop of 4 bars (or as many whole bars as fit). */
export const findLoop = (
	ctx: BaseAudioContext,
	stems: StemInput[],
	bpmHint?: number,
): LoopSpec => {
	const drums = mixdown(ctx, stems, ["kick", "snare", "hats", "perc"]);
	const est = detectTempo(drums);
	const bpm = bpmHint ?? est.bpm;
	const barDur = (60 / bpm) * 4;
	const usable = drums.duration - est.firstOnsetSec;
	const bars = Math.max(1, Math.min(4, Math.floor(usable / barDur)));
	return { bpm, startSec: est.firstOnsetSec, bars };
};
