/**
 * Freestyle mode: spoken command grammar.
 *
 * Turns a short utterance ("drop the hats and push the bass left") into a list
 * of actions the engine can apply. Rule-based on purpose: it runs in under a
 * millisecond, works offline, and its mistakes are predictable. A small
 * open-weight model can sit behind it later for phrasings it does not know.
 */

export type StemRole =
	| "kick"
	| "snare"
	| "hats"
	| "perc"
	| "bass"
	| "music"
	| "vocals";

/** What a command acts on: one role, the drum group, or every stem. */
export type Target = StemRole | "drums" | "all";

export type FilterMode = "dark" | "bright" | "thin" | "reset";

export type Action =
	| { type: "mute"; targets: Target[]; on: boolean }
	| { type: "solo"; targets: Target[] }
	| { type: "cut" }
	| { type: "restore" }
	| { type: "gain"; targets: Target[]; db: number }
	| { type: "pan"; targets: Target[]; to?: number; by?: number }
	| { type: "distance"; targets: Target[]; factor?: number; to?: number }
	| { type: "height"; targets: Target[]; to: number }
	| { type: "behind"; targets: Target[]; on: boolean }
	| { type: "orbit"; targets: Target[]; on: boolean }
	| { type: "filter"; targets: Target[]; mode: FilterMode }
	| { type: "reverb"; targets: Target[]; by: number }
	| {
			type: "tempo";
			mode: "half" | "double" | "normal" | "set" | "nudge";
			bpm?: number;
			by?: number;
	  }
	| { type: "swing"; to?: number; by?: number }
	| { type: "play" }
	| { type: "stop" }
	| { type: "reset" }
	| { type: "undo" };

export type ParseResult = {
	text: string;
	actions: Action[];
	/** Clauses that matched nothing, so the UI can say what it did not get. */
	unknown: string[];
};

/* ------------------------------------------------------------------------ */
/* Normalisation                                                             */
/* ------------------------------------------------------------------------ */

const SPELLING_FIXES: Array<[RegExp, string]> = [
	// Speech-to-text spellings of drum words.
	[/\b(high|hi|hai|hit|hy)[\s-]?hats?\b/g, "hats"],
	[/\bhigh[\s-]?hat\b/g, "hats"],
	[/\bhihats?\b/g, "hats"],
	[/\bhh\b/g, "hats"],
	[/\bbass[\s-]?drum\b/g, "kick"],
	[/\bkick[\s-]?drum\b/g, "kick"],
	[/\beight[\s-]?oh[\s-]?eight\b/g, "808"],
	[/\bbase\b/g, "bass"],
	[/\bbeat'?s\b/g, "beat"],
	[/\bhalf[\s-]time\b/g, "halftime"],
	[/\bdouble[\s-]time\b/g, "doubletime"],
	[/\bb\.?p\.?m\.?\b/g, "bpm"],
	[/\bper ?cent\b/g, "%"],
	[/\bin to\b/g, "into"],
];

const UNITS: Record<string, number> = {
	zero: 0,
	one: 1,
	two: 2,
	three: 3,
	four: 4,
	five: 5,
	six: 6,
	seven: 7,
	eight: 8,
	nine: 9,
	ten: 10,
	eleven: 11,
	twelve: 12,
	thirteen: 13,
	fourteen: 14,
	fifteen: 15,
	sixteen: 16,
	seventeen: 17,
	eighteen: 18,
	nineteen: 19,
};
const TENS: Record<string, number> = {
	twenty: 20,
	thirty: 30,
	forty: 40,
	fifty: 50,
	sixty: 60,
	seventy: 70,
	eighty: 80,
	ninety: 90,
};

/** "ninety five" -> "95", "a hundred and ten" -> "110", "one forty" -> "140". */
export const wordsToNumbers = (input: string): string => {
	const tokens = input.split(/\s+/);
	const out: string[] = [];
	let i = 0;
	const readBelowHundred = (start: number): [number, number] | null => {
		const t = tokens[start];
		if (t === undefined) return null;
		if (t in TENS) {
			const next = tokens[start + 1];
			if (
				next !== undefined &&
				next in UNITS &&
				UNITS[next] < 10 &&
				UNITS[next] > 0
			) {
				return [TENS[t] + UNITS[next], 2];
			}
			return [TENS[t], 1];
		}
		if (t in UNITS) return [UNITS[t], 1];
		return null;
	};
	while (i < tokens.length) {
		const t = tokens[i];
		// "a hundred (and) twenty", "one hundred", "hundred"
		const hundredAt =
			t === "hundred"
				? i
				: (t === "a" || t === "one") && tokens[i + 1] === "hundred"
					? i + 1
					: -1;
		if (hundredAt >= 0) {
			let j = hundredAt + 1;
			if (tokens[j] === "and") j++;
			const rest = readBelowHundred(j);
			if (rest) {
				out.push(String(100 + rest[0]));
				i = j + rest[1];
			} else {
				out.push("100");
				i = hundredAt + 1;
			}
			continue;
		}
		// "one forty" style tempo ("one twenty", "one sixty five")
		if (t === "one" && tokens[i + 1] && tokens[i + 1] in TENS) {
			const rest = readBelowHundred(i + 1);
			if (rest) {
				out.push(String(100 + rest[0]));
				i = i + 1 + rest[1];
				continue;
			}
		}
		const below = readBelowHundred(i);
		if (below) {
			out.push(String(below[0]));
			i += below[1];
			continue;
		}
		out.push(t);
		i++;
	}
	return out.join(" ");
};

/* ------------------------------------------------------------------------ */
/* Fuzzy repair                                                              */
/* ------------------------------------------------------------------------ */

/**
 * Words the grammar listens for. Speech models mishear short command words
 * ("lift" for left, "grums" for drums, "river" for reverb), so any unknown
 * word close to one of these is snapped to it. Push-to-talk means everything
 * said is meant as a command, so leaning towards a command is the right bias.
 */
// Built from the grammar itself (every word its patterns know), so lyrics
// and other speech words are left alone unless they are one slip away.
let vocabCache: string[] | null = null;
const vocab = (): string[] => {
	if (vocabCache) return vocabCache;
	const words = new Set<string>();
	const sources = [
		...TARGET_WORDS.map(([re]) => re.source),
		...RULES.map((r) => r.test.source),
		...SPELLING_FIXES.map(([, rep]) => rep),
	];
	for (const src of sources)
		for (const w of src.replace(/\\[a-z]/gi, " ").match(/[a-z]{3,}/g) ?? [])
			words.add(w);
	// Inflections the patterns spell as optional suffixes.
	for (const w of [
		"spinning",
		"orbiting",
		"circling",
		"rotating",
		"swinging",
		"dropping",
		"muting",
		"bringing",
		"pushing",
		"panning",
		"filtering",
		"turning",
		"darker",
		"louder",
		"quieter",
		"brighter",
		"warmer",
		"thinner",
		"wetter",
		"drier",
		"faster",
		"slower",
		"further",
		"farther",
		"closer",
		"higher",
		"lower",
		"percent",
		"hats",
		"keys",
		"drums",
		"kicks",
		"snares",
	])
		words.add(w);
	vocabCache = [...words];
	return vocabCache;
};
// Short words are only snapped onto these, where a slip is likely and costly.
const SHORT_TARGETS = [
	"left",
	"kick",
	"hats",
	"bass",
	"keys",
	"drop",
	"more",
	"less",
	"kill",
	"mute",
	"undo",
];

const editDistance = (a: string, b: string): number => {
	const m = a.length;
	const n = b.length;
	let prev = Array.from({ length: n + 1 }, (_, j) => j);
	for (let i = 1; i <= m; i++) {
		const cur = [i];
		for (let j = 1; j <= n; j++) {
			cur[j] = Math.min(
				prev[j] + 1,
				cur[j - 1] + 1,
				prev[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1),
			);
		}
		prev = cur;
	}
	return prev[n];
};

// Common words that must never be "repaired" into a command word.
const KEEP = new Set([
	"the",
	"a",
	"an",
	"it",
	"and",
	"then",
	"to",
	"on",
	"of",
	"in",
	"me",
	"my",
	"them",
	"that",
	"this",
	"bit",
	"little",
	"way",
	"all",
	"with",
	"make",
	"put",
	"give",
	"take",
	"out",
	"off",
	"set",
	"get",
	"let",
	"can",
	"you",
	"yo",
	"is",
	"no",
	"not",
	"lot",
	"much",
	"real",
	"too",
	"go",
	"so",
	"now",
	"like",
	"be",
]);

const repairWord = (w: string): string => {
	const words = vocab();
	if (w.length < 3 || words.includes(w) || KEEP.has(w) || /\d/.test(w))
		return w;
	const pool = w.length <= 4 ? SHORT_TARGETS : words;
	let best = w;
	let bestD = Number.POSITIVE_INFINITY;
	for (const v of pool) {
		if (Math.abs(v.length - w.length) > 2) continue;
		const d = editDistance(w, v);
		if (d < bestD) {
			bestD = d;
			best = v;
		}
	}
	const limit = w.length <= 4 ? 1 : 2;
	return bestD <= limit ? best : w;
};

// Whole short utterances that speech models often garble.
const SHORT_COMMANDS = [
	"cut it",
	"undo",
	"reset",
	"halftime",
	"doubletime",
	"bring it back",
	"drop it",
	"more swing",
	"less swing",
	"straight",
];

const PHRASE_FIXES: Array<[RegExp, string]> = [
	[/\b(have|half|haf|hab|hav) ?(a )?time\b/g, "halftime"],
	[/\b(double|devil|dubble) ?time\b/g, "doubletime"],
	[/\bhay ?hats?\b/g, "hats"],
	[/\b(river|rivers|rever|revere|revert)( ?b)?\b/g, "reverb"],
	[/\bthe keys\b|\bthe kids\b/g, "the keys"],
	// Short commands the eval saw misheard (tooling/freestyle-asr-eval).
	[/^ ?(caught|cot|cud|cod) (in|it|id)\b|^ ?codied\b|^ ?cut in\b/g, " cut it"],
	[/^ ?(and|an|on|in) (you|do|due)\s*$/g, " undo"],
];

export const normalise = (text: string): string => {
	let s = ` ${text.toLowerCase()} `;
	// Abbreviations with dots ("b.p.m.") first; a dot after one still ends the
	// sentence.
	s = s.replace(/\bb\.p\.m\b/g, "bpm");
	// Drop end-of-sentence punctuation so anchored repairs ("and you.") still
	// see the end of the phrase.
	s = s.replace(/[\s,;.!?]+$/, " ");
	// Keep clause breaks ("mute the hats, solo the bass") as a word the clause
	// splitter knows, but leave decimals ("92.5") alone.
	s = s.replace(/[,;]|(?<!\d)\.|\.(?!\d)/g, " then ");
	s = s.replace(/[“”"!?:]/g, " ");
	for (const [re, rep] of SPELLING_FIXES) s = s.replace(re, rep);
	for (const [re, rep] of PHRASE_FIXES) s = s.replace(re, rep);
	s = wordsToNumbers(s.replace(/\s+/g, " ").trim());
	s = s
		.split(" ")
		.map((w) => repairWord(w.replace(/'s$/, "")))
		.join(" ")
		.replace(/^(then )+|( then)+$/g, "")
		.replace(/( then)+/g, " then");
	// Snap a garbled one-to-three word utterance to the nearest short command.
	const words = s.split(" ");
	if (words.length <= 3 && !words.some((w) => vocab().includes(w))) {
		let best = s;
		let bestD = Number.POSITIVE_INFINITY;
		for (const c of SHORT_COMMANDS) {
			const d = editDistance(s.replace(/ /g, ""), c.replace(/ /g, ""));
			if (d < bestD) {
				bestD = d;
				best = c;
			}
		}
		if (bestD <= Math.max(2, Math.floor(s.length / 3))) s = best;
	}
	return s;
};

/* ------------------------------------------------------------------------ */
/* Targets                                                                   */
/* ------------------------------------------------------------------------ */

const TARGET_WORDS: Array<[RegExp, Target]> = [
	[/\b(kicks?|boom)\b/, "kick"],
	[/\b(snares?|claps?|backbeat|rim ?shots?)\b/, "snare"],
	[/\b(hats|cymbals?|shakers?|ride)\b/, "hats"],
	[/\b(percs?|percussion|toms?|congas?|bongos?)\b/, "perc"],
	[/\b(bass(line)?|808s?|sub|low end|bottom)\b/, "bass"],
	[
		/\b(keys|chords?|melody|melodies|piano|sample|synths?|pads?|strings?|guitar|music|instrumental|loop|other)\b/,
		"music",
	],
	[/\b(vocals?|vox|voice|singer|singing|chops?)\b/, "vocals"],
	[/\b(drums?|drum kit|kit|percs and kick|groove)\b/, "drums"],
	[
		/\b(everything|all|whole thing|whole beat|beat|track|mix|it|instrumentals?)\b/,
		"all",
	],
];

/** Every target named in a clause, in order of appearance. */
export const findTargets = (clause: string): Target[] => {
	const hits: Array<{ at: number; target: Target }> = [];
	for (const [re, target] of TARGET_WORDS) {
		const global = new RegExp(re.source, "g");
		for (let m = global.exec(clause); m; m = global.exec(clause)) {
			// "kick drum" and "drum kit" already normalised; avoid "drums" double hit
			if (target === "all" && m[0] === "it" && hits.length > 0) continue;
			hits.push({ at: m.index, target });
		}
	}
	hits.sort((a, b) => a.at - b.at);
	const seen = new Set<Target>();
	const out: Target[] = [];
	for (const h of hits) {
		if (!seen.has(h.target)) {
			seen.add(h.target);
			out.push(h.target);
		}
	}
	// A specific stem beats a generic "it/beat" in the same clause.
	if (out.length > 1 && out.includes("all")) {
		return out.filter((t) => t !== "all");
	}
	return out;
};

/* ------------------------------------------------------------------------ */
/* Clause rules                                                              */
/* ------------------------------------------------------------------------ */

const num = (clause: string, re: RegExp): number | undefined => {
	const m = clause.match(re);
	if (!m) return undefined;
	const n = Number.parseFloat(m[1]);
	return Number.isFinite(n) ? n : undefined;
};

type Rule = {
	test: RegExp;
	build: (clause: string, targets: Target[]) => Action | Action[] | null;
};

const orAll = (targets: Target[]): Target[] =>
	targets.length > 0 ? targets : ["all"];

const RULES: Rule[] = [
	// Session control first so "stop" never reads as a mute.
	{
		test: /\b(undo|go back|take that back|never ?mind)\b/,
		build: () => ({ type: "undo" }),
	},
	{
		test: /\b(reset|start over|back to (the )?original|default)\b/,
		build: () => ({ type: "reset" }),
	},
	{
		test: /\b(cut it|cut the (beat|music)|kill it|kill the beat|stop the beat|pause the beat|silence|beat out|cut everything|drop out)\b/,
		build: () => ({ type: "cut" }),
	},
	{
		test: /\b(bring it (back|in)|bring the beat back|back in|let it ride|drop it|let it drop|run it back|everything back|bring everything back|bring all back|full beat)\b/,
		build: (_c, t) =>
			t.length > 0 && !t.includes("all")
				? { type: "mute", targets: t, on: false }
				: { type: "restore" },
	},
	{
		test: /^(play|go|start|hit it|run it)( it| the beat| playing)?$/,
		build: () => ({ type: "play" }),
	},
	{
		test: /^(stop|pause)( it| playing| playback| the music| everything)?$/,
		build: () => ({ type: "stop" }),
	},

	// Tempo and feel.
	{ test: /\bhalftime\b/, build: () => ({ type: "tempo", mode: "half" }) },
	{ test: /\bdoubletime\b/, build: () => ({ type: "tempo", mode: "double" }) },
	{
		test: /\b(normal|original) (time|tempo|speed)\b/,
		build: () => ({ type: "tempo", mode: "normal" }),
	},
	{
		test: /\b(\d{2,3}(?:\.\d)?) ?bpm\b|\btempo (to )?\d{2,3}\b|\b(at|to) \d{2,3}\b/,
		build: (c) => {
			const bpm =
				num(c, /\b(\d{2,3}(?:\.\d)?) ?bpm\b/) ??
				num(c, /\btempo (?:to )?(\d{2,3}(?:\.\d)?)\b/) ??
				num(c, /\b(?:at|to) (\d{2,3}(?:\.\d)?)\b/);
			// "swing to 62 percent" is a swing amount, not a tempo.
			if (/\b(swing|shuffle|swung)\b/.test(c) && !/\bbpm\b/.test(c))
				return null;
			return bpm ? { type: "tempo", mode: "set", bpm } : null;
		},
	},
	{
		test: /\b(faster|speed (it )?up|pick (it|the tempo) up|quicker)\b/,
		build: (c) => ({
			type: "tempo",
			mode: "nudge",
			by: /\blittle|bit|touch\b/.test(c) ? 3 : 8,
		}),
	},
	{
		test: /\b(slower|slow (it )?down|bring (it|the tempo) down)\b/,
		build: (c) => ({
			type: "tempo",
			mode: "nudge",
			by: /\blittle|bit|touch\b/.test(c) ? -3 : -8,
		}),
	},
	{
		test: /\b(swing|shuffle|bounce|groove|lazy|drunk|dilla|swung)\b/,
		build: (c) => {
			const pct =
				num(c, /\b(\d{1,3}) ?%/) ?? num(c, /swing (?:to )?(\d{1,3})\b/);
			if (pct !== undefined)
				return { type: "swing", to: Math.min(75, Math.max(50, pct)) };
			if (/\b(no|less|remove|straight|kill)\b/.test(c) && !/\bmore\b/.test(c)) {
				return /\b(no|remove|straight|kill)\b/.test(c)
					? { type: "swing", to: 50 }
					: { type: "swing", by: -6 };
			}
			if (/\b(drunk|dilla|lazy|heavy|lot)\b/.test(c))
				return { type: "swing", to: 66 };
			return { type: "swing", by: 6 };
		},
	},
	{ test: /\bstraight(en)?\b/, build: () => ({ type: "swing", to: 50 }) },

	// Space.
	{
		test: /\b(orbit(ing)?|spin(ning)?|circl(e|ing)|rotat(e|ing)|around (me|my head|the room)|go around)\b/,
		build: (c, t) => ({
			type: "orbit",
			targets: orAll(t),
			on: !/\b(stop|no|don't|quit)\b/.test(c),
		}),
	},
	{
		test: /\bbehind( me)?\b/,
		build: (c, t) => ({
			type: "behind",
			targets: orAll(t),
			on: !/\bnot\b/.test(c),
		}),
	},
	{
		test: /\b(in front|front of me)\b/,
		build: (_c, t) => ({ type: "behind", targets: orAll(t), on: false }),
	},
	{
		test: /\b(above|overhead|up high|higher|ceiling|on top)\b/,
		build: (_c, t) => ({ type: "height", targets: orAll(t), to: 2 }),
	},
	{
		test: /\b(below|underneath|under me|lower it|floor|ground)\b/,
		build: (_c, t) => ({ type: "height", targets: orAll(t), to: -1.5 }),
	},
	{
		test: /\b(further|farther|far away|distant|back off|in the back|push (it|them)? ?back|away)\b/,
		build: (c, t) => ({
			type: "distance",
			targets: orAll(t),
			factor: /\b(way|really|much|very)\b/.test(c) ? 3 : 1.8,
		}),
	},
	{
		test: /\b(closer|close up|in my face|up front|right here|bring (it|them) (in|near)|nearer|intimate)\b/,
		build: (c, t) => ({
			type: "distance",
			targets: orAll(t),
			factor: /\b(way|really|much|very|in my face)\b/.test(c) ? 1 / 3 : 1 / 1.8,
		}),
	},
	{
		test: /\b(hard left|all the way left|full left)\b/,
		build: (_c, t) => ({ type: "pan", targets: orAll(t), to: -1 }),
	},
	{
		test: /\b(hard right|all the way right|full right)\b/,
		build: (_c, t) => ({ type: "pan", targets: orAll(t), to: 1 }),
	},
	{
		test: /\b(center|centre|middle|mono)\b/,
		build: (_c, t) => ({ type: "pan", targets: orAll(t), to: 0 }),
	},
	{
		test: /\bleft\b/,
		build: (c, t) => ({
			type: "pan",
			targets: orAll(t),
			by: /\b(little|bit|touch)\b/.test(c) ? -0.2 : -0.5,
		}),
	},
	{
		test: /\bright\b(?! (here|now|there))/,
		build: (c, t) => ({
			type: "pan",
			targets: orAll(t),
			by: /\b(little|bit|touch)\b/.test(c) ? 0.2 : 0.5,
		}),
	},
	{
		test: /\b(wide|wider|spread)\b/,
		build: () => [
			{ type: "pan", targets: ["hats"], to: 0.8 },
			{ type: "pan", targets: ["perc"], to: -0.8 },
			{ type: "pan", targets: ["music"], to: -0.5 },
		],
	},

	// Tone.
	{
		test: /\b(dark(er)?|muffle[d]?|muddy|underwater|low ?pass|warm(er)?|filter|behind a wall|next room|lo-?fi)\b/,
		build: (c, t) => ({
			type: "filter",
			targets: orAll(t),
			mode: /\b(remove|no|off|open|unfilter)\b/.test(c) ? "reset" : "dark",
		}),
	},
	{
		test: /\b(thin(ner)?|tinny|telephone|radio|high ?pass)\b/,
		build: (_c, t) => ({ type: "filter", targets: orAll(t), mode: "thin" }),
	},
	{
		test: /\b(bright(er)?|open (it|them)? ?up|crisp(er)?|clear(er)?|unfilter|remove the filter)\b/,
		build: (_c, t) => ({ type: "filter", targets: orAll(t), mode: "bright" }),
	},
	{
		test: /\b(reverb|wet(ter)?|echo|roomy|room|space|spacious|cave|hall)\b/,
		build: (c, t) => ({
			type: "reverb",
			targets: orAll(t),
			by: /\b(less|no|dry|remove|kill)\b/.test(c) ? -0.4 : 0.35,
		}),
	},
	{
		test: /\b(dry|drier)\b/,
		build: (_c, t) => ({ type: "reverb", targets: orAll(t), by: -1 }),
	},

	// Level.
	{
		test: /\b(louder|turn (it|them|that)? ?up|boost|more|pump|crank|up)\b/,
		build: (c, t) => {
			if (t.length === 0) return null;
			return {
				type: "gain",
				targets: t,
				db: /\b(lot|way|much|crank)\b/.test(c) ? 6 : 3,
			};
		},
	},
	{
		test: /\b(quieter|softer|turn (it|them|that)? ?down|lower|less|down|tame)\b/,
		build: (c, t) => {
			if (t.length === 0) return null;
			return {
				type: "gain",
				targets: t,
				db: /\b(lot|way|much)\b/.test(c) ? -8 : -4,
			};
		},
	},

	// Arrangement.
	{
		test: /\b(just|only|solo|nothing but)\b/,
		build: (_c, t) => (t.length > 0 ? { type: "solo", targets: t } : null),
	},
	{
		test: /\b(drop|mute|kill|lose|remove|take out|pull out|cut|no more|without|get rid of|turn off|switch off|stop)\b/,
		build: (_c, t) =>
			t.length > 0 ? { type: "mute", targets: t, on: true } : null,
	},
	{
		test: /\b(bring\b.*\b(back|in)|add( back)?|unmute|put\b.*\bback|give me|turn on|switch on|let\b.*\b(in|back))\b/,
		build: (_c, t) =>
			t.length > 0 ? { type: "mute", targets: t, on: false } : null,
	},
];

/** Clauses that only name stems join the action before them. */
const actionTargets = (a: Action): Target[] | null =>
	"targets" in a ? a.targets : null;

const splitClauses = (s: string): string[] =>
	s
		.split(/\s*(?:,|;|\band then\b|\bthen\b|\band\b|\balso\b|\bplus\b)\s*/)
		.map((c) => c.trim())
		.filter((c) => c.length > 0);

export const parseCommand = (text: string): ParseResult => {
	const norm = normalise(text);
	const clauses = splitClauses(norm);
	const actions: Action[] = [];
	const unknown: string[] = [];

	for (const clause of clauses) {
		const named = findTargets(clause);
		// "push the bass left and further away": the second clause means the bass.
		const prev = actions.at(-1);
		const inherited = prev ? actionTargets(prev) : null;
		const targets = named.length === 0 && inherited ? [...inherited] : named;
		let matched = false;
		for (const rule of RULES) {
			if (!rule.test.test(clause)) continue;
			const built = rule.build(clause, targets);
			if (!built) continue;
			actions.push(...(Array.isArray(built) ? built : [built]));
			matched = true;
			break;
		}
		if (matched) continue;
		// "drop the hats and the snare": second clause names a stem only.
		const prevTargets = prev ? actionTargets(prev) : null;
		if (prevTargets && named.length > 0 && !named.includes("all")) {
			for (const t of named) if (!prevTargets.includes(t)) prevTargets.push(t);
			continue;
		}
		unknown.push(clause);
	}
	return { text, actions, unknown };
};

/* ------------------------------------------------------------------------ */
/* Human-readable echo                                                       */
/* ------------------------------------------------------------------------ */

const TARGET_LABEL: Record<Target, string> = {
	kick: "kick",
	snare: "snare",
	hats: "hats",
	perc: "perc",
	bass: "bass",
	music: "music",
	vocals: "vocals",
	drums: "drums",
	all: "beat",
};

const list = (t: Target[]) => t.map((x) => TARGET_LABEL[x]).join(" + ");

export const describeAction = (a: Action): string => {
	switch (a.type) {
		case "mute":
			return a.on ? `drop ${list(a.targets)}` : `bring back ${list(a.targets)}`;
		case "solo":
			return `only ${list(a.targets)}`;
		case "cut":
			return "cut the beat";
		case "restore":
			return "bring it all back";
		case "gain":
			return `${list(a.targets)} ${a.db > 0 ? "+" : ""}${a.db} dB`;
		case "pan":
			return a.to !== undefined
				? `${list(a.targets)} ${a.to === 0 ? "center" : a.to < 0 ? "hard left" : "hard right"}`
				: `${list(a.targets)} ${(a.by ?? 0) < 0 ? "left" : "right"}`;
		case "distance":
			return `${list(a.targets)} ${(a.factor ?? 1) > 1 ? "further" : "closer"}`;
		case "height":
			return `${list(a.targets)} ${a.to > 0 ? "above you" : "below you"}`;
		case "behind":
			return `${list(a.targets)} ${a.on ? "behind you" : "in front"}`;
		case "orbit":
			return a.on
				? `orbit ${list(a.targets)}`
				: `stop orbit ${list(a.targets)}`;
		case "filter":
			return `${list(a.targets)} ${a.mode === "reset" ? "unfiltered" : a.mode}`;
		case "reverb":
			return `${list(a.targets)} ${a.by > 0 ? "wetter" : "drier"}`;
		case "tempo":
			if (a.mode === "set") return `${a.bpm} bpm`;
			if (a.mode === "nudge") return `${(a.by ?? 0) > 0 ? "+" : ""}${a.by} bpm`;
			return a.mode === "half"
				? "half-time"
				: a.mode === "double"
					? "double-time"
					: "original tempo";
		case "swing":
			return a.to !== undefined
				? `swing ${a.to}%`
				: `swing ${(a.by ?? 0) > 0 ? "more" : "less"}`;
		case "play":
			return "play";
		case "stop":
			return "stop";
		case "reset":
			return "reset";
		case "undo":
			return "undo";
	}
};
