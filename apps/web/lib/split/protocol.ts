import type { Clip } from "@wav0/daw-sdk";

export type RequestData = {
	channels: Float32Array[];
	rate: number;
	speech: Float32Array;
	benchmark: boolean;
};
export type Result = {
	files: File[];
	transcript: NonNullable<Clip["transcript"]>;
	device: string;
	rtf: number;
	records: object[];
};
export type Reply =
	| { status: string; estimate?: number }
	| { error: string }
	| { result: Result };

export const fixture = "1272-128104-0000";
export const model = "Xenova/whisper-tiny.en";
export const revision = "79fb389fc764e7c395bd330e9531d9d32ada7049";
export const slowRTF = 1;

export const placementJob = (file: File) => ({
	id: crypto.randomUUID(),
	type: "audio",
	input: { file: file.name, bytes: file.size },
	placement: "connected-gpu",
	steps: [
		{
			task: "separate",
			model: "wav0-spectral",
			outputs: ["vocals.wav", "accompaniment.wav"],
		},
		{
			task: "transcribe",
			model,
			revision,
			language: "en",
			timestamps: true,
			output: "transcript.json",
		},
	],
});
