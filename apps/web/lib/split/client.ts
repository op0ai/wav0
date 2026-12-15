import type { Reply, RequestData, Result } from "./protocol";

export const processAudio = async (
	file: Blob,
	benchmark: boolean,
	signal: AbortSignal,
	progress: (status: string, estimate?: number) => void,
) => {
	const rate = 44100;
	const decoded = await new OfflineAudioContext(1, 1, rate).decodeAudioData(
		await file.arrayBuffer(),
	);
	signal.throwIfAborted();
	const ctx = new OfflineAudioContext(
		1,
		Math.ceil(decoded.duration * 16000),
		16000,
	);
	const src = ctx.createBufferSource();
	src.buffer = decoded;
	src.connect(ctx.destination);
	src.start();
	const speech = (await ctx.startRendering()).getChannelData(0);
	signal.throwIfAborted();
	const channels = Array.from(
		{ length: Math.min(2, decoded.numberOfChannels) },
		(_, i) => decoded.getChannelData(i),
	);
	const request: RequestData = { channels, rate, speech, benchmark };
	const worker = new Worker("/split-runtime/inference.js", { type: "module" });
	try {
		return await new Promise<Result>((resolve, reject) => {
			signal.addEventListener("abort", () => reject(signal.reason), {
				once: true,
			});
			worker.onerror = (e) =>
				reject(new Error(e.message || "Worker failed to start"));
			worker.onmessage = ({ data }: MessageEvent<Reply>) => {
				if ("error" in data) reject(new Error(data.error));
				else if ("result" in data) resolve(data.result);
				else progress(data.status, data.estimate);
			};
			worker.postMessage(
				request,
				[...channels, speech].map((c) => c.buffer),
			);
		});
	} finally {
		worker.terminate();
	}
};
