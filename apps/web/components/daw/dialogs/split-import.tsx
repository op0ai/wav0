"use client";

import { useAtom, useAtomValue, useSetAtom } from "jotai";
import { AudioLines, LoaderCircle, Undo2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { loadAudioFileAtom } from "@/lib/daw-sdk";
import { processAudio } from "@/lib/split/client";
import {
	canUndoSplitAtom,
	importDialogAtom,
	insertSplitAtom,
	undoSplitAtom,
} from "@/lib/split/import";
import { fixture, placementJob, slowRTF } from "@/lib/split/protocol";

const download = (name: string, text: string) => {
	const link = document.createElement("a");
	link.download = name;
	link.href = URL.createObjectURL(
		new Blob([text], { type: "application/json" }),
	);
	link.click();
	setTimeout(() => URL.revokeObjectURL(link.href), 30000);
};

export const SplitImport = () => {
	const [request, setRequest] = useAtom(importDialogAtom);
	const insert = useSetAtom(insertSplitAtom);
	const load = useSetAtom(loadAudioFileAtom);
	const canUndo = useAtomValue(canUndoSplitAtom);
	const undo = useSetAtom(undoSplitAtom);
	const [status, setStatus] = useState("");
	const [error, setError] = useState("");
	const [busy, setBusy] = useState(false);
	const [saving, setSaving] = useState(false);
	const [estimate, setEstimate] = useState(0);
	useEffect(
		() => setEstimate(Number(localStorage.getItem("wav0-split-rtf")) || 0),
		[],
	);
	const abort = useRef<AbortController | null>(null);
	useEffect(() => () => abort.current?.abort(), []);
	const file = request?.file;
	const close = () => {
		abort.current?.abort();
		setRequest(null);
		setBusy(false);
		setError("");
		setStatus("");
	};
	const run = async (mode: "benchmark" | "split" | "original") => {
		if (!request || busy) return;
		const controller = new AbortController();
		abort.current = controller;
		const { signal } = controller;
		setBusy(true);
		setError("");
		setStatus("Reading audio…");
		try {
			if (mode === "original" && file) {
				setSaving(true);
				await load(file, request.trackId, { startTimeMs: request.startTime });
				close();
				return;
			}
			const bench = mode === "benchmark";
			const input = bench
				? await (await fetch(`/bench/${fixture}.flac`, { signal })).blob()
				: file;
			if (!input) throw new Error("Choose an audio file first.");
			const result = await processAudio(input, bench, signal, (label, rtf) => {
				setStatus(label);
				if (rtf !== undefined) setEstimate(rtf);
			});
			signal.throwIfAborted();
			const summary = `Whisper · ${result.device.toUpperCase()} · ${result.rtf.toFixed(2)}× RTF`;
			setEstimate(result.rtf);
			localStorage.setItem("wav0-split-rtf", String(result.rtf));
			if (bench) {
				setStatus(`${summary} · Benchmark saved`);
				download(
					"wav0-bench.jsonl",
					`${result.records.map((row) => JSON.stringify(row)).join("\n")}\n`,
				);
				return;
			}
			setSaving(true);
			setStatus("Saving stems…");
			await insert({ result, startTime: request.startTime });
			close();
			toast.success(summary, {
				description: result.transcript.length
					? "Added vocals, accompaniment and transcript."
					: "Added two stems. No speech detected.",
			});
		} catch (e) {
			if (!signal.aborted) {
				setStatus("");
				setError(
					e instanceof Error
						? e.message
						: "Import failed. Try another recording.",
				);
			}
		} finally {
			if (abort.current === controller) {
				setBusy(false);
				setSaving(false);
			}
		}
	};
	return (
		<>
			{canUndo && (
				<Button
					variant="ghost"
					size="sm"
					className="max-lg:order-first max-lg:h-11"
					onClick={() => undo()}
				>
					<Undo2 />
					Undo split
				</Button>
			)}
			<Dialog
				open={Boolean(request)}
				onOpenChange={(open) => {
					if (!open && !saving) close();
				}}
			>
				<DialogContent
					showCloseButton={!saving}
					className="max-h-[90dvh] overflow-y-auto overscroll-contain [&_button]:touch-manipulation max-sm:[&_button]:min-h-11"
				>
					<DialogHeader>
						<DialogTitle>Import audio</DialogTitle>
						<DialogDescription>
							Keep the original or create two editable tracks and an English
							transcript on this device.
						</DialogDescription>
					</DialogHeader>
					{file ? (
						<div className="flex items-center gap-3 rounded-md bg-muted p-3 text-sm">
							<AudioLines className="shrink-0" />
							<span className="truncate">{file.name}</span>
						</div>
					) : (
						<input
							aria-label="Audio file"
							type="file"
							accept="audio/*"
							disabled={busy}
							className="w-full cursor-pointer rounded-md border p-3 text-base"
							onChange={(e) => {
								const file = e.target.files?.[0];
								if (file) setRequest({ file, startTime: 0 });
							}}
						/>
					)}
					<div className="grid gap-1 text-sm">
						<strong>Vocals + accompaniment</strong>
						<p className="text-muted-foreground">
							Spectral separation works best with steady backing. Instruments
							can bleed into vocals. Demucs weights are excluded pending
							commercial license clearance.
						</p>
						<p className="mt-2 text-muted-foreground">
							Whisper downloads from Hugging Face (about 42 MB on WASM or 155 MB
							on WebGPU). Audio stays here.
						</p>
					</div>
					<div aria-live="polite" className="break-words text-sm tabular-nums">
						{status && (
							<p className="flex items-center gap-2">
								{busy && (
									<LoaderCircle className="size-4 shrink-0 motion-safe:animate-spin" />
								)}
								{status}
							</p>
						)}
						{error && <p className="text-destructive">{error}</p>}
					</div>
					{estimate > slowRTF && file && !saving && (
						<div className="grid gap-2 rounded-md border p-3 text-sm">
							<p>
								Estimated {estimate.toFixed(2)}× RTF exceeds real time. Download
								a draft job spec and bring the file separately. Nothing is sent.
							</p>
							<Button
								variant="secondary"
								className="h-auto whitespace-normal"
								onClick={() => {
									download(
										"audio.json",
										JSON.stringify(placementJob(file), null, 2),
									);
									close();
								}}
							>
								Run on my other machine / connected GPU
							</Button>
						</div>
					)}
					<div className="flex flex-wrap items-center justify-end gap-2">
						<Button
							className="mr-auto"
							variant="ghost"
							disabled={busy}
							onClick={() => run("benchmark")}
						>
							Benchmark
						</Button>
						{file && (
							<>
								<Button
									variant="outline"
									disabled={busy}
									onClick={() => run("original")}
								>
									Original
								</Button>
								<Button disabled={busy} onClick={() => run("split")}>
									Split &amp; transcribe
								</Button>
							</>
						)}
						{busy && !saving && (
							<Button variant="outline" onClick={close}>
								Cancel
							</Button>
						)}
					</div>
				</DialogContent>
			</Dialog>
		</>
	);
};
