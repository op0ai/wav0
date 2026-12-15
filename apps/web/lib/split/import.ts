import type { Track } from "@wav0/daw-sdk";
import { atom } from "jotai";
import {
	audioService,
	playbackAtom,
	playbackService,
	selectedClipIdAtom,
	selectedTrackIdAtom,
	tracksAtom,
} from "@/lib/daw-sdk";
import type { Result } from "./protocol";

export const importDialogAtom = atom<{
	file?: File;
	trackId?: string;
	startTime: number;
} | null>(null);
const historyAtom = atom<{ ids: string[]; sources: string[] }[]>([]);
export const canUndoSplitAtom = atom((get) => get(historyAtom).length > 0);

const removeSources = async (ids: string[]) => {
	await Promise.allSettled(
		ids.map((id) => audioService.deleteTrackFromOPFS(id)),
	);
};

export const insertSplitAtom = atom(
	null,
	async (
		get,
		set,
		{ result, startTime }: { result: Result; startTime: number },
	) => {
		const sources: string[] = [];
		const tracks: Track[] = [];
		try {
			for (const [i, file] of result.files.entries()) {
				const opfsFileId = crypto.randomUUID();
				sources.push(opfsFileId);
				const info = await audioService.loadAudioFile(file, opfsFileId);
				const duration = info.duration * 1000;
				const common = {
					name: file.name.replace(/\.wav$/, ""),
					color: i ? "#0d9488" : "#6366f1",
					trimStart: 0,
					trimEnd: duration,
					opfsFileId,
					audioFileName: file.name,
					audioFileType: file.type,
				};
				tracks.push({
					...common,
					id: crypto.randomUUID(),
					duration,
					startTime: 0,
					volume: 75,
					muted: false,
					soloed: false,
					clips: [
						{
							...common,
							id: crypto.randomUUID(),
							startTime,
							sourceDurationMs: duration,
							fadeInCurve: 0,
							fadeOutCurve: 0,
							transcript: i ? undefined : result.transcript,
						},
					],
				});
			}
		} catch (error) {
			await removeSources(sources);
			throw error;
		}
		// Publish only when both WAVs are ready. Keep edits made during inference.
		set(tracksAtom, [...get(tracksAtom), ...tracks]);
		set(historyAtom, [
			...get(historyAtom),
			{ ids: tracks.map((t) => t.id), sources },
		]);
		if (get(playbackAtom).isPlaying)
			playbackService.synchronizeTracks(get(tracksAtom)).catch(console.error);
	},
);

export const undoSplitAtom = atom(null, async (get, set) => {
	const history = get(historyAtom);
	const last = history.at(-1);
	if (!last) return;
	const tracks = get(tracksAtom).flatMap((track) => {
		const clips = track.clips?.filter(
			(c) => !last.sources.includes(c.opfsFileId),
		);
		if (last.ids.includes(track.id) && !clips?.length) return [];
		if (clips?.length === track.clips?.length) return [track];
		const first = clips?.[0];
		return [
			{
				...track,
				clips,
				opfsFileId: first?.opfsFileId,
				audioFileName: first?.audioFileName,
				audioFileType: first?.audioFileType,
			},
		];
	});
	set(historyAtom, history.slice(0, -1));
	set(tracksAtom, tracks);
	if (last.ids.includes(get(selectedTrackIdAtom) ?? ""))
		set(selectedTrackIdAtom, null);
	if (
		!tracks.some((t) => t.clips?.some((c) => c.id === get(selectedClipIdAtom)))
	)
		set(selectedClipIdAtom, null);
	await playbackService.synchronizeTracks(tracks).catch(console.error);
	await removeSources(last.sources);
});
