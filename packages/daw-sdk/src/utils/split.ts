import FFT from "fft.js";

// Estimate the stationary backing spectrum in short blocks. A soft mask
// rejects sustained bins and off-centre energy from the foreground.
export const separate = (
	channels: Float32Array[],
	rate: number,
	progress = (_fraction: number) => {},
) => {
	if (
		!Number.isFinite(rate) ||
		rate < 1000 ||
		!channels.length ||
		channels.length > 2 ||
		channels.some((c) => c.length !== channels[0].length)
	) {
		throw new RangeError(
			"Expected mono or stereo PCM with a valid sample rate",
		);
	}
	const [left, right = left] = channels;
	const n = 2048;
	const hop = n / 4;
	const fft = new FFT(n);
	const window = Float32Array.from({ length: n }, (_, i) =>
		Math.sin((Math.PI * i) / n),
	);
	const vocals = new Float32Array(left.length);
	const frame = new Float32Array(n);
	const mid = new Float32Array(n * 2);
	const side = new Float32Array(n * 2);
	const out = new Float32Array(n * 2);
	const spectrum = (start: number, sign: number, target: Float32Array) => {
		for (let i = 0; i < n; i++)
			frame[i] =
				(window[i] *
					((left[start + i] ?? 0) + sign * (right[start + i] ?? 0))) /
				2;
		fft.realTransform(target, frame);
	};
	const block = Math.round((3 * rate) / hop) * hop;
	const bins = n / 2 + 1;
	const floor = (start: number) => {
		const samples = Array.from({ length: bins }, () => new Float32Array(31));
		let count = 0;
		for (let i = 0; i < 31; i++) {
			const offset = start + Math.floor((block * i) / 31);
			if (offset + n > left.length) break;
			spectrum(offset, 1, mid);
			for (let k = 0; k < bins; k++)
				samples[k][count] = mid[k * 2] ** 2 + mid[k * 2 + 1] ** 2;
			count++;
		}
		return Float32Array.from(samples, (values) =>
			count < 5
				? 0
				: values.subarray(0, count).sort()[Math.floor(count * 0.45)],
		);
	};
	let previous = floor(0);
	for (let base = 0; base < left.length; base += block) {
		const next =
			base + block / 2 < left.length - n ? floor(base + block / 2) : previous;
		for (
			let pos = base === 0 ? -n + hop : base;
			pos < Math.min(base + block, left.length);
			pos += hop
		) {
			spectrum(pos, 1, mid);
			if (left !== right) spectrum(pos, -1, side);
			const t = Math.max(0, (pos - base) / block);
			for (let k = 0; k < bins; k++) {
				const j = 2 * k;
				const power = mid[j] ** 2 + mid[j + 1] ** 2;
				const backing = previous[k] * (1 - t) + next[k] * t;
				const hz = (k * rate) / n;
				const gain =
					hz < 75 || hz > 11000
						? 0
						: power /
							(power +
								5 * backing +
								4 * (side[j] ** 2 + side[j + 1] ** 2) +
								1e-12);
				mid[j] *= gain;
				mid[j + 1] *= gain;
			}
			fft.completeSpectrum(mid);
			fft.inverseTransform(out, mid);
			// Four overlapping squared sine windows sum to two.
			for (let i = Math.max(0, -pos); i < n && pos + i < left.length; i++)
				vocals[pos + i] += (out[2 * i] * window[i]) / 2;
		}
		previous = next;
		progress(Math.min(1, (base + block) / left.length));
	}
	return {
		vocals,
		accompaniment: channels.map((channel) =>
			channel.map((x, i) => x - vocals[i]),
		),
	};
};

export const sdr = (reference: Float32Array, estimate: Float32Array) => {
	let signal = 0;
	let error = 0;
	for (let i = 0; i < reference.length; i++) {
		signal += reference[i] ** 2;
		error += (estimate[i] - reference[i]) ** 2;
	}
	return 10 * Math.log10(signal / error);
};

export const wer = (reference: string, hypothesis: string) => {
	const words = (s: string) =>
		s.toLowerCase().match(/[a-z]+(?:'[a-z]+)*/g) ?? [];
	const a = words(reference);
	const b = words(hypothesis);
	let row = Array.from({ length: b.length + 1 }, (_, i) => i);
	for (const word of a) {
		const next = [row[0] + 1];
		for (let j = 0; j < b.length; j++)
			next.push(
				Math.min(next[j] + 1, row[j + 1] + 1, row[j] + Number(word !== b[j])),
			);
		row = next;
	}
	return row[b.length] / Math.max(1, a.length);
};
