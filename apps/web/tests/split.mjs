import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { chromium } from "playwright";

const browser = await chromium.launch({ args: ["--disable-gpu"] });
const baseURL = process.env.WAV0_URL ?? "http://localhost:3000";
const docs = new URL("../../../docs/", import.meta.url);
const capture = process.argv.includes("--capture");
const video = process.argv.includes("--video");
const viewport = { width: 1440, height: 800 };
const button = (page, name) => page.getByRole("button", { name, exact: true });
const open = async (page) => {
	await page.route("**/unpkg.com/**", (r) =>
		r.fulfill({ body: "", contentType: "application/javascript" }),
	);
	page.on("pageerror", (err) => console.error(err.message));
	await page.goto(`${baseURL}/daw`, { waitUntil: "domcontentloaded" });
	await page.waitForSelector('[aria-label$="drop zone"]');
	await page.addStyleTag({ content: "nextjs-portal {display:none}" });
};
const drop = async (page) => {
	await page.evaluate(async () => {
		const dt = new DataTransfer();
		dt.items.add(
			new File(
				[await (await fetch("/bench/1272-128104-0000.flac")).blob()],
				"Recording.flac",
				{ type: "audio/flac" },
			),
		);
		const zone = document.querySelector('[aria-label$="drop zone"]');
		const box = zone.getBoundingClientRect();
		zone.dispatchEvent(
			new DragEvent("drop", {
				dataTransfer: dt,
				bubbles: true,
				cancelable: true,
				clientX: box.left + 75,
			}),
		);
	});
	await button(page, "Split & transcribe").waitFor();
};

const benchmark = async (page) => {
	await button(page, "Import").click();
	const session = await browser.newBrowserCDPSession();
	const { processInfo } = await session.send("SystemInfo.getProcessInfo");
	const pids = processInfo
		.filter((p) => p.type === "renderer")
		.map((p) => p.id);
	const peak = [0, 0];
	let phase = 0;
	// Observe worker messages without including network time in the RTF.
	await page.evaluate(() => {
		const WorkerClass = window.Worker;
		window.Worker = class extends WorkerClass {
			constructor(...args) {
				super(...args);
				this.addEventListener("message", ({ data }) => {
					if (data.status?.startsWith("Loading Whisper"))
						console.info("measure-asr");
				});
			}
		};
	});
	page.on("console", (m) => {
		if (m.text() === "measure-asr") phase = 1;
	});
	const timer = setInterval(() => {
		for (const pid of pids) {
			try {
				const status = readFileSync(`/proc/${pid}/status`, "utf8");
				peak[phase] = Math.max(
					peak[phase],
					Number(status.match(/VmRSS:\s+(\d+)/)[1]) / 1024,
				);
			} catch {
				/* Renderer exited or /proc unavailable. */
			}
		}
	}, 20);
	try {
		const download = page.waitForEvent("download", { timeout: 180000 });
		await button(page, "Benchmark").click();
		const lines = readFileSync(await (await download).path(), "utf8")
			.trim()
			.split("\n");
		assert.equal(lines.length, 2);
		const rows = lines.map((line, i) => {
			const row = JSON.parse(line);
			assert.equal(row.schema, "jukki.media-bench/v1");
			assert(row.rtf > 0);
			row.peak_rss_mb = peak[i] || null;
			return row;
		});
		console.log(rows);
		assert.equal(rows[1].device, "wasm");
		assert(rows[1].quality.wer < 0.5);
		assert(rows[0].quality.vocals_sdr_db > 0);
		if (capture) {
			assert(peak.every((x) => x > 0));
			writeFileSync(
				new URL("bench/runs/linux-chromium.jsonl", docs),
				`${rows.map((r) => JSON.stringify(r)).join("\n")}\n`,
			);
		}
	} finally {
		clearInterval(timer);
	}
};

try {
	const context = await browser.newContext({
		colorScheme: "dark",
		viewport,
		recordVideo: video ? { dir: "/tmp/wav0-video", size: viewport } : undefined,
	});
	const page = await context.newPage();
	await open(page);
	await benchmark(page);
	await page.keyboard.press("Escape");
	await drop(page);
	await button(page, "Split & transcribe").click();
	await button(page, "Cancel").click();
	assert.equal(await page.locator("[data-clip-id]").count(), 0);
	await button(page, "Import").click();
	await page
		.getByLabel("Audio file", { exact: true })
		.setInputFiles({
			name: "broken.wav",
			mimeType: "audio/wav",
			buffer: Buffer.from("invalid"),
		});
	await button(page, "Split & transcribe").click();
	await page.getByRole("dialog").locator(".text-destructive").waitFor();
	assert.equal(await page.locator("[data-clip-id]").count(), 0);
	await page.keyboard.press("Escape");
	// Exercise the slow-device branch independently of host speed.
	await page.evaluate(() => localStorage.setItem("wav0-split-rtf", "2"));
	await page.reload();
	await page.waitForSelector('[aria-label$="drop zone"]');
	await drop(page);
	const job = page.waitForEvent("download");
	await button(page, "Run on my other machine / connected GPU").click();
	const spec = JSON.parse(readFileSync(await (await job).path(), "utf8"));
	assert.equal(spec.input.file, "Recording.flac");
	assert.equal(spec.steps.length, 2);
	await page.evaluate(() => localStorage.removeItem("wav0-split-rtf"));
	await page.close();
	const demo = await context.newPage();
	await open(demo);
	const screenshot = async (name) => {
		if (video || capture)
			await demo.screenshot({
				path: new URL(`media/${name}.png`, docs).pathname,
			});
	};
	await drop(demo);
	await demo.waitForTimeout(1200);
	await screenshot("import");
	await button(demo, "Split & transcribe").click();
	await button(demo, "Undo split").waitFor({ timeout: 180000 });
	const tracks = () =>
		demo.evaluate(() => JSON.parse(localStorage.getItem("daw-tracks")));
	const [original, vocal, backing] = await tracks();
	assert.equal(vocal.name, "Vocals");
	assert.equal(backing.name, "Accompaniment");
	assert(Math.abs(vocal.clips[0].startTime - 1500) < 21);
	assert.equal(backing.clips[0].startTime, vocal.clips[0].startTime);
	assert(vocal.clips[0].transcript[0].endMs > 0);
	assert.match(await demo.getByLabel("Transcript").innerText(), /apostle/i);
	await button(demo, "Play").click();
	await button(demo, "Pause").waitFor();
	await demo.waitForTimeout(2400);
	await screenshot("tracks");
	await button(demo, "Stop").click();
	await button(demo, "Undo split").click();
	assert.deepEqual(await tracks(), [original]);
	await drop(demo);
	await button(demo, "Original").click();
	await demo.locator("[data-clip-id]").first().waitFor();
	assert(Math.abs((await tracks())[0].clips[0].startTime - 1500) < 21);
	console.log(
		"Drop, placement, split, transcript, playback, undo and original import passed",
	);
	await context.close();
	if (video)
		await demo.video().saveAs(new URL("media/split.webm", docs).pathname);
} finally {
	await browser.close();
}
