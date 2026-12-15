import { describe, expect, it } from "vitest";
import { sdr, separate, wer } from "./split";

describe("local separation", () => {
	it("retains the original stereo mix and suppresses sustained backing", () => {
		const tone = Float32Array.from(
			{ length: 64000 },
			(_, i) => 0.3 * Math.sin(i * 0.1),
		);
		const channels = [tone, tone.map((x) => x * 0.7)];
		const { vocals, accompaniment } = separate(channels, 16000);
		expect(sdr(tone, accompaniment[0])).toBeGreaterThan(10);
		for (const [j, channel] of channels.entries()) {
			expect(
				sdr(
					channel,
					accompaniment[j].map((x, i) => x + vocals[i]),
				),
			).toBeGreaterThan(130);
		}
	});
	it("rejects invalid PCM before windowing", () => {
		expect(() => separate([new Float32Array(2)], 0)).toThrow(RangeError);
		expect(() => separate([], 44100)).toThrow(RangeError);
	});
	it("handles a mono fragment shorter than one window", () => {
		expect(separate([new Float32Array(17)], 44100).vocals).toEqual(
			new Float32Array(17),
		);
	});
	it("counts substitutions, insertions and deletions after normalization", () => {
		expect(wer("One, TWO three.", "One too three four")).toBe(2 / 3);
		expect(wer("one two", "two")).toBe(0.5);
	});
});
