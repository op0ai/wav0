// Pack dist/ into one Cloudflare Worker module: every file gzipped into a
// base64 string, unzipped on request. Keeps the preview a single upload with
// no asset pipeline. Output: dist-worker/worker.js
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";

const root = new URL("./dist/", import.meta.url).pathname;
const files = {};
const walk = (dir) => {
	for (const f of fs.readdirSync(dir)) {
		const p = path.join(dir, f);
		if (fs.statSync(p).isDirectory()) walk(p);
		else files[`/${path.relative(root, p)}`] = fs.readFileSync(p, "utf8");
	}
};
walk(root);
const blob = zlib
	.gzipSync(JSON.stringify(files), { level: 9 })
	.toString("base64");

const worker = `const PACK = "${blob}";
const TYPES = { html: "text/html; charset=utf-8", js: "text/javascript; charset=utf-8", css: "text/css; charset=utf-8" };
let filesPromise;
const load = async () => {
	const bytes = Uint8Array.from(atob(PACK), (c) => c.charCodeAt(0));
	const text = await new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream("gzip"))).text();
	return JSON.parse(text);
};
export default {
	async fetch(request) {
		filesPromise ??= load();
		const files = await filesPromise;
		const { pathname } = new URL(request.url);
		const key = pathname === "/" || pathname === "/freestyle" ? "/index.html" : pathname;
		const body = files[key];
		if (body === undefined) return new Response("Not found", { status: 404 });
		const ext = key.split(".").pop();
		const headers = {
			"content-type": TYPES[ext] ?? "application/octet-stream",
			"cache-control": key.startsWith("/assets/") ? "public, max-age=31536000, immutable" : "no-cache",
			"x-robots-tag": "noindex",
		};
		return new Response(body, { headers });
	},
};
`;
fs.mkdirSync(new URL("./dist-worker/", import.meta.url), { recursive: true });
fs.writeFileSync(new URL("./dist-worker/worker.js", import.meta.url), worker);
console.log(
	"worker.js",
	worker.length,
	"bytes,",
	Object.keys(files).length,
	"files",
);
