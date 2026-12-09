"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { Stage } from "@/components/freestyle/stage";
import { describeAction, parseCommand } from "@/lib/freestyle/commands";
import { DEMO_BARS, DEMO_BPM, renderDemoBeat } from "@/lib/freestyle/demo-beat";
import { quickSplit } from "@/lib/freestyle/dsp";
import {
	type EngineState,
	FreestyleEngine,
	type StemInput,
} from "@/lib/freestyle/engine";
import {
	decode,
	findLoop,
	splitterAvailable,
	splitWithLocalModels,
	stemsFromFiles,
} from "@/lib/freestyle/load";
import { VoiceControl, type VoiceStatus } from "@/lib/freestyle/voice";

type LogEntry = {
	id: number;
	said: string;
	understood: string[];
	missed: string[];
	notes: string[];
	via: "voice" | "typed";
	ms?: number;
};

const CHEATSHEET: Array<[string, string[]]> = [
	[
		"Parts",
		[
			"drop the hats",
			"bring the hats back",
			"just the drums",
			"cut it / bring it back",
		],
	],
	[
		"Time",
		["half-time", "double-time", "ninety bpm", "more swing", "straight"],
	],
	[
		"Space",
		[
			"push the bass left",
			"snare further away",
			"hats behind me",
			"spin the hats around me",
		],
	],
	[
		"Tone",
		[
			"make the keys darker",
			"open it up",
			"more reverb on the snare",
			"kick louder",
		],
	],
	["Undo", ["undo", "reset"]],
];

declare global {
	interface Window {
		__freestyle?: {
			engine: FreestyleEngine;
			run: (text: string) => void;
			voice: VoiceControl;
			loadFiles: (files: File[]) => Promise<void>;
		};
	}
}

export const FreestyleStudio = () => {
	const ctxRef = useRef<AudioContext | null>(null);
	const voiceRef = useRef<VoiceControl | null>(null);
	const stemsRef = useRef<StemInput[] | null>(null);
	const [engine, setEngine] = useState<FreestyleEngine | null>(null);
	const [state, setState] = useState<EngineState | null>(null);
	const [voice, setVoice] = useState<VoiceStatus>({ kind: "off" });
	const [log, setLog] = useState<LogEntry[]>([]);
	const [busy, setBusy] = useState<string | null>(null);
	const [beatName, setBeatName] = useState<string | null>(null);
	const [splitter, setSplitter] = useState<boolean | null>(null);
	const [typed, setTyped] = useState("");
	const [dragOver, setDragOver] = useState(false);
	const [recording, setRecording] = useState(false);
	const [take, setTake] = useState<string | null>(null);
	const recRef = useRef<MediaRecorder | null>(null);
	const takeDest = useRef<MediaStreamAudioDestinationNode | null>(null);
	/** Only the newest load may publish its beat, error or busy state. */
	const loadSeq = useRef(0);
	const talking = useRef(false);
	const logId = useRef(1);

	useEffect(() => {
		void splitterAvailable().then(setSplitter);
	}, []);

	const ensureEngine = useCallback(() => {
		if (ctxRef.current && engine) return { ctx: ctxRef.current, eng: engine };
		const ctx = new AudioContext({ latencyHint: "interactive" });
		const eng = new FreestyleEngine(ctx);
		eng.output.connect(ctx.destination);
		eng.subscribe(() => setState(eng.getState()));
		ctxRef.current = ctx;
		setEngine(eng);
		return { ctx, eng };
	}, [engine]);

	const run = useCallback(
		(text: string, via: LogEntry["via"], ms?: number) => {
			if (!engine || !text.trim()) return;
			const r = parseCommand(text);
			const notes = engine.apply(r.actions);
			setLog((l) =>
				[
					{
						id: logId.current++,
						said: text,
						understood: r.actions.map(describeAction),
						missed: r.unknown,
						notes,
						via,
						ms,
					},
					...l,
				].slice(0, 30),
			);
		},
		[engine],
	);

	const loadStems = useCallback(
		(
			eng: FreestyleEngine,
			stems: StemInput[],
			name: string,
			bpmHint?: number,
		) => {
			const ctx = eng.ctx;
			const loop =
				name === "Demo beat"
					? { bpm: DEMO_BPM, startSec: 0, bars: DEMO_BARS }
					: findLoop(ctx, stems, bpmHint);
			stemsRef.current = stems;
			if (bpmHint !== undefined) eng.regrid(stems, loop);
			else eng.load(stems, loop);
			setBeatName(name);
			eng.start();
			setState(eng.getState());
		},
		[],
	);

	const loadDemo = useCallback(async () => {
		const { ctx, eng } = ensureEngine();
		const id = ++loadSeq.current;
		await ctx.resume();
		if (id === loadSeq.current) setBusy("Building the demo beat");
		try {
			const stems = await renderDemoBeat();
			if (id === loadSeq.current) loadStems(eng, stems, "Demo beat");
		} finally {
			if (id === loadSeq.current) setBusy(null);
		}
	}, [ensureEngine, loadStems]);

	const loadFiles = useCallback(
		async (files: File[]) => {
			const audio = files.filter(
				(f) =>
					f.type.startsWith("audio/") ||
					/\.(wav|mp3|flac|ogg|m4a|aiff?)$/i.test(f.name),
			);
			if (audio.length === 0) return;
			const { ctx, eng } = ensureEngine();
			const id = ++loadSeq.current;
			await ctx.resume();
			// The current beat keeps playing until its replacement is ready.
			try {
				let stems: StemInput[];
				const name =
					audio.length > 1
						? `${audio.length} stems`
						: audio[0].name.replace(/\.[^.]+$/, "");
				if (audio.length > 1) {
					if (id === loadSeq.current) setBusy("Reading stems");
					stems = await stemsFromFiles(ctx, audio);
				} else {
					const rough = async (): Promise<StemInput[]> => {
						if (id === loadSeq.current) setBusy("Rough split: low, mid, high");
						const buf = await decode(ctx, await audio[0].arrayBuffer());
						const { low, mid, high } = await quickSplit(buf);
						return [
							{ role: "bass", name: "Low end", buffer: low },
							{ role: "music", name: "Mids", buffer: mid },
							{ role: "hats", name: "Highs", buffer: high },
						];
					};
					if (await splitterAvailable()) {
						setSplitter(true);
						if (id === loadSeq.current) setBusy("Splitting with local models");
						try {
							stems = (await splitWithLocalModels(ctx, audio[0])).stems;
						} catch {
							// The helper answered but could not split: fall back.
							stems = await rough();
						}
					} else {
						stems = await rough();
					}
				}
				if (id !== loadSeq.current) return;
				loadStems(eng, stems, name);
			} catch (err) {
				if (id !== loadSeq.current) return;
				setLog((l) => [
					{
						id: logId.current++,
						said: "(loading)",
						understood: [],
						missed: [],
						notes: [String(err)],
						via: "typed",
					},
					...l,
				]);
			} finally {
				if (id === loadSeq.current) setBusy(null);
			}
		},
		[ensureEngine, loadStems],
	);

	const fixTempo = useCallback(
		(factor: number) => {
			if (!engine || !stemsRef.current || !state) return;
			loadStems(
				engine,
				stemsRef.current,
				beatName ?? "beat",
				Math.round(state.sourceBpm * factor * 10) / 10,
			);
		},
		[engine, state, beatName, loadStems],
	);

	const enableMic = useCallback(async () => {
		const { ctx } = ensureEngine();
		if (!voiceRef.current) {
			const params = new URLSearchParams(window.location.search);
			const v = new VoiceControl(params.get("asr") ?? undefined);
			v.onStatus(setVoice);
			voiceRef.current = v;
		}
		const v = voiceRef.current;
		try {
			await v.attachMic(ctx);
			// A take already running picks up the mic from here on.
			if (takeDest.current) v.takeGate?.connect(takeDest.current);
			v.loadModel();
		} catch (err) {
			setVoice({ kind: "error", message: `Mic: ${(err as Error).message}` });
		}
	}, [ensureEngine]);

	const startTalk = useCallback(() => {
		const v = voiceRef.current;
		if (!v || talking.current) return;
		if (v.beginCommand()) {
			talking.current = true;
			engine?.setDucked(true);
		}
	}, [engine]);

	const endTalk = useCallback(async () => {
		const v = voiceRef.current;
		if (!v || !talking.current) return;
		talking.current = false;
		engine?.setDucked(false);
		try {
			const text = await v.endCommand();
			if (text) run(text, "voice", v.lastTranscribeMs);
		} catch (err) {
			setVoice({ kind: "error", message: (err as Error).message });
		}
	}, [engine, run]);

	// Hold Space to talk, anywhere outside a text box.
	useEffect(() => {
		const typing = (e: KeyboardEvent) =>
			(e.target as HTMLElement)?.closest("input, textarea");
		const down = (e: KeyboardEvent) => {
			if (e.code !== "Space" || e.repeat || typing(e)) return;
			e.preventDefault();
			startTalk();
		};
		const up = (e: KeyboardEvent) => {
			if (e.code !== "Space" || typing(e)) return;
			e.preventDefault();
			void endTalk();
		};
		window.addEventListener("keydown", down);
		window.addEventListener("keyup", up);
		return () => {
			window.removeEventListener("keydown", down);
			window.removeEventListener("keyup", up);
		};
	}, [startTalk, endTalk]);

	const toggleTake = useCallback(() => {
		const ctx = ctxRef.current;
		if (!ctx || !engine) return;
		if (recRef.current) {
			recRef.current.stop();
			return;
		}
		const dest = ctx.createMediaStreamDestination();
		takeDest.current = dest;
		engine.output.connect(dest);
		voiceRef.current?.takeGate?.connect(dest);
		const rec = new MediaRecorder(dest.stream);
		const chunks: Blob[] = [];
		rec.ondataavailable = (e) => chunks.push(e.data);
		rec.onstop = () => {
			engine.output.disconnect(dest);
			try {
				voiceRef.current?.takeGate?.disconnect(dest);
			} catch {
				// mic never joined this take
			}
			takeDest.current = null;
			setTake(URL.createObjectURL(new Blob(chunks, { type: rec.mimeType })));
			recRef.current = null;
			setRecording(false);
		};
		rec.start();
		recRef.current = rec;
		setRecording(true);
		setTake(null);
	}, [engine]);

	useEffect(() => {
		if (!engine) return;
		window.__freestyle = {
			engine,
			run: (t: string) => run(t, "typed"),
			voice: voiceRef.current ?? new VoiceControl(),
			loadFiles,
		};
	}, [engine, run, loadFiles]);

	// Tear down on unmount only (not when the engine is first created).
	const engineRef = useRef<FreestyleEngine | null>(null);
	engineRef.current = engine;
	useEffect(
		() => () => {
			engineRef.current?.dispose();
			voiceRef.current?.dispose();
			void ctxRef.current?.close();
			ctxRef.current = null;
		},
		[],
	);

	const last = log[0];
	const playing = engine?.isPlaying ?? false;

	return (
		<section
			aria-label="Freestyle: drop a beat or stems anywhere"
			className="relative flex h-dvh w-full flex-col overflow-hidden bg-black text-white"
			onDragOver={(e) => {
				e.preventDefault();
				setDragOver(true);
			}}
			onDragLeave={() => setDragOver(false)}
			onDrop={(e) => {
				e.preventDefault();
				setDragOver(false);
				void loadFiles([...e.dataTransfer.files]);
			}}
		>
			{/* Top bar */}
			<header className="flex flex-wrap items-center gap-3 border-white/10 border-b px-5 py-3 text-sm">
				<span className="font-semibold tracking-tight">
					wav0 <span className="text-white/40">/</span> freestyle
				</span>
				<span className="text-white/50">{beatName ?? "no beat yet"}</span>
				<div className="ml-auto flex flex-wrap items-center gap-2">
					{state && (
						<div className="flex items-center gap-1 font-mono text-xs">
							<span className="rounded bg-white/10 px-2 py-1">
								{state.bpm} bpm
								{state.bpm !== state.sourceBpm && (
									<span className="text-white/40">
										{" "}
										(beat {state.sourceBpm})
									</span>
								)}
							</span>
							<button
								type="button"
								className="rounded px-1.5 py-1 text-white/50 hover:bg-white/10 hover:text-white"
								onClick={() => fixTempo(0.5)}
								title="Tempo was read as double: halve it"
							>
								÷2
							</button>
							<button
								type="button"
								className="rounded px-1.5 py-1 text-white/50 hover:bg-white/10 hover:text-white"
								onClick={() => fixTempo(2)}
								title="Tempo was read as half: double it"
							>
								×2
							</button>
							<span className="rounded bg-white/10 px-2 py-1">
								swing {Math.round(state.swing)}%
							</span>
						</div>
					)}
					<button
						type="button"
						className="rounded-md bg-white/10 px-3 py-1.5 hover:bg-white/20 disabled:opacity-40"
						disabled={!state}
						onClick={() => (playing ? engine?.stop() : engine?.start())}
					>
						{playing ? "Stop" : "Play"}
					</button>
					<button
						type="button"
						className={`rounded-md px-3 py-1.5 ${recording ? "bg-red-600" : "bg-white/10 hover:bg-white/20"} disabled:opacity-40`}
						disabled={!state}
						onClick={toggleTake}
					>
						{recording ? "Stop take" : "Record take"}
					</button>
					{take && (
						<a
							className="rounded-md bg-white px-3 py-1.5 text-black"
							href={take}
							download="freestyle-take.webm"
						>
							Save take
						</a>
					)}
				</div>
			</header>

			{/* Stage */}
			<main className="relative min-h-0 flex-1">
				<Stage engine={engine} />
				{state?.cut && (
					<div className="pointer-events-none absolute inset-x-0 top-6 text-center font-mono text-white/70 text-xs tracking-[0.3em]">
						BEAT CUT · SAY “BRING IT BACK”
					</div>
				)}
				{!state && (
					<div className="absolute inset-0 flex items-center justify-center">
						<div className="max-w-md space-y-4 rounded-2xl border border-white/10 bg-black/80 p-6 text-center backdrop-blur">
							<h1 className="font-semibold text-2xl tracking-tight">
								Talk to the beat
							</h1>
							<p className="text-sm text-white/60">
								Loop a beat, rap over it, and reshape it by saying what you
								want. Hold Space to give a command; everything else you say is
								your take.
							</p>
							<div className="flex flex-col gap-2">
								<button
									type="button"
									className="rounded-lg bg-white px-4 py-2.5 font-medium text-black disabled:opacity-50"
									onClick={() => void loadDemo()}
									disabled={!!busy}
								>
									Start with the demo beat
								</button>
								<label className="cursor-pointer rounded-lg border border-white/20 px-4 py-2.5 text-sm hover:bg-white/5">
									Load your beat or its stems
									<input
										type="file"
										accept="audio/*"
										multiple
										className="sr-only"
										onChange={(e) =>
											void loadFiles([...(e.target.files ?? [])])
										}
									/>
								</label>
								<p className="text-white/40 text-xs">
									{splitter
										? "Local splitter found: one beat is split into kick, snare, hats, bass and music."
										: "One beat gets a rough low/mid/high split. Run the local splitter for real stems, or drop stems you have."}
								</p>
							</div>
						</div>
					</div>
				)}
				{(busy || dragOver) && (
					<div className="absolute inset-0 flex items-center justify-center bg-black/70">
						<p className="animate-pulse font-mono text-sm">
							{busy ?? "Drop a beat, or several stems"}
						</p>
					</div>
				)}
			</main>

			{/* Voice dock */}
			<footer className="grid gap-4 border-white/10 border-t px-5 py-4 md:grid-cols-[1fr_auto_1fr]">
				<div className="min-h-[72px] space-y-1" aria-live="polite">
					{last ? (
						<>
							<p className="text-lg leading-tight">“{last.said}”</p>
							<div className="flex flex-wrap gap-1.5">
								{last.understood.map((u, i) => (
									<span
										key={`${i}-${u}`}
										className="rounded-full bg-white px-2.5 py-0.5 font-medium text-black text-xs"
									>
										{u}
									</span>
								))}
								{last.missed.map((m) => (
									<span
										key={m}
										className="rounded-full border border-white/25 px-2.5 py-0.5 text-white/50 text-xs"
									>
										didn’t get “{m}”
									</span>
								))}
								{last.notes.map((n) => (
									<span
										key={n}
										className="rounded-full bg-amber-400/20 px-2.5 py-0.5 text-amber-200 text-xs"
									>
										{n}
									</span>
								))}
								{last.ms !== undefined && (
									<span className="text-white/30 text-xs">
										heard in {last.ms} ms
									</span>
								)}
							</div>
						</>
					) : (
						<p className="text-sm text-white/40">
							Say “drop the hats”, “half-time”, or “push the bass left”.
						</p>
					)}
				</div>

				<div className="flex flex-col items-center gap-2">
					{voice.kind === "off" ? (
						<button
							type="button"
							className="h-16 rounded-full border border-white/30 px-6 text-sm hover:bg-white/10 disabled:opacity-40"
							disabled={!state}
							onClick={() => void enableMic()}
						>
							Turn on voice
						</button>
					) : (
						<button
							type="button"
							className={`h-16 w-16 rounded-full transition ${
								voice.kind === "listening"
									? "scale-110 bg-white shadow-[0_0_40px_rgba(255,255,255,0.6)]"
									: voice.kind === "thinking"
										? "animate-pulse bg-white/60"
										: "bg-white/15 hover:bg-white/25"
							}`}
							aria-label="Hold to give a command"
							onPointerDown={startTalk}
							onPointerUp={() => void endTalk()}
							onPointerLeave={() => void endTalk()}
						/>
					)}
					<span className="font-mono text-[11px] text-white/50">
						{voice.kind === "off" && "speech runs on this device"}
						{voice.kind === "loading" &&
							`loading speech model ${Math.round(voice.progress)}%`}
						{voice.kind === "ready" && `hold space to talk · ${voice.device}`}
						{voice.kind === "listening" && "listening… (beat ducked)"}
						{voice.kind === "thinking" && "hearing it…"}
						{voice.kind === "error" && (
							<span className="text-red-300">
								{voice.message}{" "}
								<button
									type="button"
									className="underline hover:text-white"
									onClick={() => void enableMic()}
								>
									try again
								</button>
							</span>
						)}
					</span>
				</div>

				<form
					className="flex items-start gap-2 md:justify-end"
					onSubmit={(e) => {
						e.preventDefault();
						run(typed, "typed");
						setTyped("");
					}}
				>
					<input
						value={typed}
						onChange={(e) => setTyped(e.target.value)}
						placeholder="or type a command"
						className="w-full max-w-xs rounded-md border border-white/15 bg-white/5 px-3 py-2 text-base outline-none placeholder:text-white/30 focus:border-white/40 md:text-sm"
						aria-label="Type a command"
						disabled={!state}
					/>
					<details className="relative">
						<summary className="cursor-pointer list-none rounded-md border border-white/15 px-3 py-2 text-sm text-white/70 hover:bg-white/5">
							Say…
						</summary>
						<div className="absolute right-0 bottom-12 z-10 w-72 space-y-3 rounded-xl border border-white/15 bg-black p-4 text-sm shadow-2xl">
							{CHEATSHEET.map(([group, items]) => (
								<div key={group}>
									<p className="mb-1 font-mono text-[10px] text-white/40 uppercase tracking-widest">
										{group}
									</p>
									<ul className="space-y-0.5 text-white/80">
										{items.map((i) => (
											<li key={i}>“{i}”</li>
										))}
									</ul>
								</div>
							))}
						</div>
					</details>
				</form>
			</footer>
		</section>
	);
};
