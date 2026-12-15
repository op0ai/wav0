import { copyFileSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";

// Keep ORT's matching JS and WASM together and outside the main app bundle.
const dist = dirname(
	createRequire(import.meta.url).resolve("@huggingface/transformers"),
);
mkdirSync("public/split-runtime", { recursive: true });
for (const name of [
	"transformers.min.js",
	"ort-wasm-simd-threaded.jsep.mjs",
	"ort-wasm-simd-threaded.jsep.wasm",
]) {
	copyFileSync(join(dist, name), join("public/split-runtime", name));
}

import { execFileSync } from "node:child_process";

execFileSync(
	"bun",
	[
		"build",
		"lib/split/inference.ts",
		"--target=browser",
		"--outdir=public/split-runtime",
	],
	{ stdio: "inherit" },
);
