import { describe, expect, test } from "bun:test";
import {
	type Action,
	normalise,
	parseCommand,
	wordsToNumbers,
} from "./commands";

const first = (text: string): Action | undefined =>
	parseCommand(text).actions[0];

describe("normalise", () => {
	test("fixes how speech-to-text spells drum words", () => {
		expect(normalise("Drop the high hats")).toBe("drop the hats");
		expect(normalise("drop the hi-hat")).toBe("drop the hats");
		expect(normalise("Turn up the bass drum")).toBe("turn up the kick");
		expect(normalise("half time")).toBe("halftime");
	});
	test("turns number words into digits", () => {
		expect(wordsToNumbers("set it to ninety five bpm")).toBe(
			"set it to 95 bpm",
		);
		expect(wordsToNumbers("a hundred and ten")).toBe("110");
		expect(wordsToNumbers("one forty")).toBe("140");
		expect(wordsToNumbers("eighty")).toBe("80");
	});
});

describe("arrangement", () => {
	test("drop a stem", () => {
		expect(first("drop the hi-hats")).toEqual({
			type: "mute",
			targets: ["hats"],
			on: true,
		});
		expect(first("mute the kick")).toEqual({
			type: "mute",
			targets: ["kick"],
			on: true,
		});
		expect(first("take out the 808")).toEqual({
			type: "mute",
			targets: ["bass"],
			on: true,
		});
		expect(first("stop the hats")).toEqual({
			type: "mute",
			targets: ["hats"],
			on: true,
		});
	});
	test("a bare stem after 'and' joins the action", () => {
		expect(parseCommand("drop the hats and the snare").actions).toEqual([
			{ type: "mute", targets: ["hats", "snare"], on: true },
		]);
	});
	test("bring a stem back", () => {
		expect(first("bring the bass back")).toEqual({
			type: "mute",
			targets: ["bass"],
			on: false,
		});
		expect(first("bring back the hats")).toEqual({
			type: "mute",
			targets: ["hats"],
			on: false,
		});
	});
	test("cut and restore the whole beat", () => {
		expect(first("cut it")).toEqual({ type: "cut" });
		expect(first("kill the beat")).toEqual({ type: "cut" });
		expect(first("bring it back")).toEqual({ type: "restore" });
		expect(first("drop it")).toEqual({ type: "restore" });
	});
	test("solo", () => {
		expect(first("just the drums")).toEqual({
			type: "solo",
			targets: ["drums"],
		});
		expect(first("only kick and bass")).toEqual({
			type: "solo",
			targets: ["kick", "bass"],
		});
	});
});

describe("tempo and feel", () => {
	test("half and double time", () => {
		expect(first("half-time")).toEqual({ type: "tempo", mode: "half" });
		expect(first("go double time")).toEqual({ type: "tempo", mode: "double" });
		expect(first("back to normal tempo")).toEqual({
			type: "tempo",
			mode: "normal",
		});
	});
	test("set bpm from words or digits", () => {
		expect(first("ninety bpm")).toEqual({
			type: "tempo",
			mode: "set",
			bpm: 90,
		});
		expect(first("tempo to 140")).toEqual({
			type: "tempo",
			mode: "set",
			bpm: 140,
		});
		expect(first("take it to eighty five")).toEqual({
			type: "tempo",
			mode: "set",
			bpm: 85,
		});
	});
	test("nudge", () => {
		expect(first("a little faster")).toEqual({
			type: "tempo",
			mode: "nudge",
			by: 3,
		});
		expect(first("slow it down")).toEqual({
			type: "tempo",
			mode: "nudge",
			by: -8,
		});
	});
	test("swing", () => {
		expect(first("more swing")).toEqual({ type: "swing", by: 6 });
		expect(first("less swing")).toEqual({ type: "swing", by: -6 });
		expect(first("swing 62 percent")).toEqual({ type: "swing", to: 62 });
		expect(parseCommand("Swing to 62 percent.").actions).toEqual([
			{ type: "swing", to: 62 },
		]);
		expect(first("make it drunk like dilla")).toEqual({
			type: "swing",
			to: 66,
		});
		expect(first("straight")).toEqual({ type: "swing", to: 50 });
	});
});

describe("space", () => {
	test("pan", () => {
		expect(first("push the bass left")).toEqual({
			type: "pan",
			targets: ["bass"],
			by: -0.5,
		});
		expect(first("hats hard right")).toEqual({
			type: "pan",
			targets: ["hats"],
			to: 1,
		});
		expect(first("put the snare in the middle")).toEqual({
			type: "pan",
			targets: ["snare"],
			to: 0,
		});
	});
	test("distance", () => {
		expect(first("push the bass further away")).toEqual({
			type: "distance",
			targets: ["bass"],
			factor: 1.8,
		});
		expect(first("bring the snare closer")).toEqual({
			type: "distance",
			targets: ["snare"],
			factor: 1 / 1.8,
		});
	});
	test("compound spatial command", () => {
		expect(parseCommand("push the bass left and further away").actions).toEqual(
			[
				{ type: "pan", targets: ["bass"], by: -0.5 },
				{ type: "distance", targets: ["bass"], factor: 1.8 },
			],
		);
	});
	test("orbit and behind", () => {
		expect(first("spin the hats around me")).toEqual({
			type: "orbit",
			targets: ["hats"],
			on: true,
		});
		expect(first("stop spinning the hats")).toEqual({
			type: "orbit",
			targets: ["hats"],
			on: false,
		});
		expect(first("put the music behind me")).toEqual({
			type: "behind",
			targets: ["music"],
			on: true,
		});
	});
});

describe("tone and level", () => {
	test("filter", () => {
		expect(first("make the beat darker")).toEqual({
			type: "filter",
			targets: ["all"],
			mode: "dark",
		});
		expect(first("muffle the keys")).toEqual({
			type: "filter",
			targets: ["music"],
			mode: "dark",
		});
		expect(first("open it up")).toEqual({
			type: "filter",
			targets: ["all"],
			mode: "bright",
		});
	});
	test("reverb", () => {
		expect(first("more reverb on the snare")).toEqual({
			type: "reverb",
			targets: ["snare"],
			by: 0.35,
		});
	});
	test("gain", () => {
		expect(first("turn up the kick")).toEqual({
			type: "gain",
			targets: ["kick"],
			db: 3,
		});
		expect(first("hats quieter")).toEqual({
			type: "gain",
			targets: ["hats"],
			db: -4,
		});
	});
});

describe("unknown speech stays unknown", () => {
	test("freestyle lyrics are not commands", () => {
		const r = parseCommand(
			"yeah I came from the bottom with a dream in my pocket",
		);
		// "bottom" names the bass, but nothing tells us what to do with it.
		expect(r.actions).toEqual([]);
		expect(r.unknown.length).toBeGreaterThan(0);
	});
});

describe("misheard speech", () => {
	// Real outputs from Moonshine and Whisper on spoken commands (eval run).
	const cases: Array<[string, string]> = [
		["What's the best left?", "pan"],
		["Push the bass lift", "pan"],
		["Have time.", "tempo"],
		["Just the grums.", "solo"],
		["Make the kids darker.", "filter"],
		["More river bonacere.", "reverb"],
		["Caught in", "cut"],
		["Codied", "cut"],
		["And you", "undo"],
		["And you.", "undo"],
	];
	for (const [heard, type] of cases) {
		test(heard, () => {
			expect(parseCommand(heard).actions[0]?.type).toBe(type as Action["type"]);
		});
	}
});

describe("clause breaks from punctuation", () => {
	test("a comma separates two commands", () => {
		expect(parseCommand("Mute the hats, solo the bass").actions).toEqual([
			{ type: "mute", targets: ["hats"], on: true },
			{ type: "solo", targets: ["bass"] },
		]);
	});
	test("a decimal stays one number", () => {
		expect(normalise("tempo 92.5")).toBe("tempo 92.5");
		expect(parseCommand("Tempo 92.5").actions).toEqual([
			{ type: "tempo", mode: "set", bpm: 92.5 },
		]);
		expect(parseCommand("Tempo 92.5").unknown).toEqual([]);
	});
	test("a dotted abbreviation is not a clause break", () => {
		expect(parseCommand("90 b.p.m.").actions).toEqual([
			{ type: "tempo", mode: "set", bpm: 90 },
		]);
		expect(parseCommand("90 b.p.m. Drop the hats").actions).toEqual([
			{ type: "tempo", mode: "set", bpm: 90 },
			{ type: "mute", targets: ["hats"], on: true },
		]);
		expect(parseCommand("Ninety b.p.m, then drop the hats").actions).toEqual([
			{ type: "tempo", mode: "set", bpm: 90 },
			{ type: "mute", targets: ["hats"], on: true },
		]);
	});
	test("a trailing full stop adds no clause", () => {
		expect(parseCommand("Undo.").actions).toEqual([{ type: "undo" }]);
		expect(parseCommand("Undo.").unknown).toEqual([]);
	});
});
