"use client";

import { useEffect, useRef } from "react";
import {
	type FreestyleEngine,
	STEM_COLORS,
	type StemState,
} from "@/lib/freestyle/engine";

type StageProps = {
	engine: FreestyleEngine | null;
};

const MAX_D = 14;

/**
 * Top-down view of the room: you in the middle facing up, every stem placed
 * where you hear it. Orbs pulse with their level; drag one to move the sound.
 */
export const Stage = ({ engine }: StageProps) => {
	const canvasRef = useRef<HTMLCanvasElement>(null);
	const drag = useRef<string | null>(null);

	useEffect(() => {
		const canvas = canvasRef.current;
		if (!canvas) return;
		const g = canvas.getContext("2d");
		if (!g) return;
		let raf = 0;
		const trails = new Map<string, Array<{ x: number; y: number }>>();
		const smooth = new Map<string, number>();

		const geometry = () => {
			const w = canvas.clientWidth;
			const h = canvas.clientHeight;
			const cx = w / 2;
			const cy = h * 0.56;
			const R = Math.min(w * 0.46, h * 0.5);
			return { w, h, cx, cy, R };
		};
		const radius = (d: number, R: number) =>
			R * (Math.log1p(Math.min(d, MAX_D)) / Math.log1p(MAX_D));

		const toScreen = (s: StemState, R: number, cx: number, cy: number) => {
			if (!engine) return { x: cx, y: cy, lift: 0 };
			const p = engine.positionOf(s);
			const d = Math.hypot(p.x, p.z) || 0.001;
			const r = radius(d, R);
			return { x: cx + (p.x / d) * r, y: cy + (p.z / d) * r, lift: -p.y * 14 };
		};

		const draw = () => {
			const dpr = window.devicePixelRatio || 1;
			const { w, h, cx, cy, R } = geometry();
			if (
				canvas.width !== Math.round(w * dpr) ||
				canvas.height !== Math.round(h * dpr)
			) {
				canvas.width = Math.round(w * dpr);
				canvas.height = Math.round(h * dpr);
			}
			g.setTransform(dpr, 0, 0, dpr, 0, 0);
			g.clearRect(0, 0, w, h);

			// Distance rings.
			g.lineWidth = 1;
			for (const d of [1, 2, 4, 8, 14]) {
				g.strokeStyle = "rgba(255,255,255,0.07)";
				g.beginPath();
				g.arc(cx, cy, radius(d, R), 0, Math.PI * 2);
				g.stroke();
				g.fillStyle = "rgba(255,255,255,0.22)";
				g.font = "10px ui-monospace, monospace";
				g.fillText(`${d}m`, cx + 4, cy - radius(d, R) + 12);
			}
			g.strokeStyle = "rgba(255,255,255,0.05)";
			g.beginPath();
			g.moveTo(cx - R, cy);
			g.lineTo(cx + R, cy);
			g.moveTo(cx, cy - R);
			g.lineTo(cx, cy + R);
			g.stroke();
			g.fillStyle = "rgba(255,255,255,0.3)";
			g.font = "11px ui-monospace, monospace";
			g.textAlign = "center";
			g.fillText("FRONT", cx, cy - R - 8);
			g.fillText("BEHIND", cx, cy + R + 16);
			g.textAlign = "left";
			g.fillText("L", cx - R - 14, cy + 4);
			g.fillText("R", cx + R + 6, cy + 4);

			if (!engine) {
				raf = requestAnimationFrame(draw);
				return;
			}
			const state = engine.getState();
			const levels = engine.levels();

			// Step ring around you: where the loop is.
			const steps = engine.loopSpec.bars * 16;
			const head = engine.playhead();
			const ringR = 34;
			for (let i = 0; i < 16; i++) {
				const a = (i / 16) * Math.PI * 2 - Math.PI / 2;
				const lit = Math.floor(head) % 16 === i && engine.isPlaying;
				const beat = i % 4 === 0;
				g.fillStyle = lit
					? "#fff"
					: beat
						? "rgba(255,255,255,0.35)"
						: "rgba(255,255,255,0.12)";
				g.beginPath();
				g.arc(
					cx + Math.cos(a) * ringR,
					cy + Math.sin(a) * ringR,
					lit ? 3.5 : beat ? 2.2 : 1.5,
					0,
					Math.PI * 2,
				);
				g.fill();
			}
			g.fillStyle = "rgba(255,255,255,0.55)";
			g.font = "10px ui-monospace, monospace";
			g.textAlign = "center";
			const bar = engine.isPlaying ? Math.floor(head / 16) + 1 : 1;
			g.fillText(`bar ${bar}/${steps / 16}`, cx, cy + ringR + 18);

			// You.
			g.fillStyle = "#fff";
			g.beginPath();
			g.arc(cx, cy, 9, 0, Math.PI * 2);
			g.fill();
			g.beginPath();
			g.moveTo(cx - 5, cy - 7);
			g.lineTo(cx, cy - 16);
			g.lineTo(cx + 5, cy - 7);
			g.fill();

			// Stems.
			state.stems.forEach((s, i) => {
				const color = STEM_COLORS[s.role];
				const audible = engine.isAudible(s.id);
				const prev = smooth.get(s.id) ?? 0;
				const lvl = prev * 0.7 + (levels[i] ?? 0) * 0.3;
				smooth.set(s.id, lvl);
				const { x, y, lift } = toScreen(s, R, cx, cy);

				// Orbit trail.
				const trail = trails.get(s.id) ?? [];
				if (s.orbit) {
					trail.push({ x, y: y + lift });
					if (trail.length > 40) trail.shift();
				} else trail.length = 0;
				trails.set(s.id, trail);
				trail.forEach((p, k) => {
					g.fillStyle = color;
					g.globalAlpha = (k / trail.length) * 0.25;
					g.beginPath();
					g.arc(p.x, p.y, 3, 0, Math.PI * 2);
					g.fill();
				});
				g.globalAlpha = 1;

				// Ground shadow and lift line for height.
				g.fillStyle = "rgba(255,255,255,0.08)";
				g.beginPath();
				g.ellipse(x, y, 14, 5, 0, 0, Math.PI * 2);
				g.fill();
				if (Math.abs(lift) > 1) {
					g.strokeStyle = "rgba(255,255,255,0.18)";
					g.setLineDash([2, 3]);
					g.beginPath();
					g.moveTo(x, y);
					g.lineTo(x, y + lift);
					g.stroke();
					g.setLineDash([]);
				}

				const oy = y + lift;
				const size =
					9 +
					Math.sqrt(audible ? lvl : 0) * 18 * (s.filter === "dark" ? 0.7 : 1);

				// Reverb halo.
				if (audible && s.reverb > 0.05) {
					g.strokeStyle = color;
					g.globalAlpha = Math.min(0.5, s.reverb * 0.5);
					g.lineWidth = 1;
					for (let k = 1; k <= 3; k++) {
						g.beginPath();
						g.arc(x, oy, size + k * (6 + s.reverb * 14), 0, Math.PI * 2);
						g.stroke();
					}
					g.globalAlpha = 1;
				}

				if (audible) {
					g.shadowColor = color;
					g.shadowBlur = s.filter === "dark" ? 6 : 24 * (0.4 + lvl);
					g.fillStyle = color;
					g.globalAlpha = s.filter === "dark" ? 0.55 : 1;
					g.beginPath();
					g.arc(x, oy, size, 0, Math.PI * 2);
					g.fill();
					g.shadowBlur = 0;
					g.globalAlpha = 1;
					if (s.filter === "thin") {
						g.strokeStyle = "#000";
						g.lineWidth = 2;
						g.beginPath();
						g.arc(x, oy, size * 0.5, 0, Math.PI * 2);
						g.stroke();
					}
				} else {
					g.strokeStyle = "rgba(255,255,255,0.35)";
					g.setLineDash([3, 3]);
					g.lineWidth = 1.5;
					g.beginPath();
					g.arc(x, oy, 10, 0, Math.PI * 2);
					g.stroke();
					g.setLineDash([]);
				}

				const tags: string[] = [];
				if (!audible) tags.push("off");
				if (s.gainDb !== 0)
					tags.push(`${s.gainDb > 0 ? "+" : ""}${s.gainDb}dB`);
				if (s.filter !== "reset") tags.push(s.filter);
				if (s.orbit) tags.push("orbit");
				g.textAlign = "center";
				g.font = "600 12px ui-sans-serif, system-ui";
				g.fillStyle = audible ? "#fff" : "rgba(255,255,255,0.45)";
				g.fillText(s.name, x, oy + size + 16);
				if (tags.length) {
					g.font = "10px ui-monospace, monospace";
					g.fillStyle = "rgba(255,255,255,0.5)";
					g.fillText(tags.join(" · "), x, oy + size + 29);
				}
			});
			g.textAlign = "left";
			raf = requestAnimationFrame(draw);
		};
		raf = requestAnimationFrame(draw);

		const pick = (ev: PointerEvent) => {
			if (!engine) return null;
			const rect = canvas.getBoundingClientRect();
			const mx = ev.clientX - rect.left;
			const my = ev.clientY - rect.top;
			const { cx, cy, R } = geometry();
			let best: { id: string; d: number } | null = null;
			for (const s of engine.getState().stems) {
				const p = toScreen(s, R, cx, cy);
				const d = Math.hypot(mx - p.x, my - (p.y + p.lift));
				if (d < 30 && (!best || d < best.d)) best = { id: s.id, d };
			}
			return best?.id ?? null;
		};
		const onDown = (ev: PointerEvent) => {
			drag.current = pick(ev);
			if (drag.current) {
				engine?.snapshot();
				canvas.setPointerCapture(ev.pointerId);
			}
		};
		const onMove = (ev: PointerEvent) => {
			if (!engine || !drag.current) {
				canvas.style.cursor = pick(ev) ? "grab" : "default";
				return;
			}
			const rect = canvas.getBoundingClientRect();
			const { cx, cy, R } = geometry();
			const dx = ev.clientX - rect.left - cx;
			const dy = ev.clientY - rect.top - cy;
			const r = Math.min(Math.hypot(dx, dy), R);
			const distance = Math.max(0.5, Math.expm1((r / R) * Math.log1p(MAX_D)));
			const az = Math.atan2(dx, -dy);
			const behind = Math.abs(az) > Math.PI / 2;
			const front = behind ? Math.sign(az) * (Math.PI - Math.abs(az)) : az;
			engine.place(drag.current, front / (Math.PI * 0.44), distance, behind);
		};
		const onUp = () => {
			drag.current = null;
		};
		canvas.addEventListener("pointerdown", onDown);
		canvas.addEventListener("pointermove", onMove);
		canvas.addEventListener("pointerup", onUp);
		return () => {
			cancelAnimationFrame(raf);
			canvas.removeEventListener("pointerdown", onDown);
			canvas.removeEventListener("pointermove", onMove);
			canvas.removeEventListener("pointerup", onUp);
		};
	}, [engine]);

	return (
		<canvas
			ref={canvasRef}
			className="h-full w-full touch-none"
			aria-label="Stage: each part of the beat placed around you. Drag a part to move it."
		/>
	);
};
