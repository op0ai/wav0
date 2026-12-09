import { beforeEach, describe, expect, mock, test } from "bun:test";

// The worker talks to its page through `self`; capture what it posts.
const posted: Array<Record<string, unknown>> = [];
const devices: string[] = [];
let gpuFails = false;
let warmupFails = false;

mock.module("@huggingface/transformers", () => ({
	env: {},
	pipeline: async (_task: string, _model: string, opts: { device: string }) => {
		devices.push(opts.device);
		if (opts.device === "webgpu" && gpuFails)
			throw new Error("no webgpu session");
		return async () => {
			if (opts.device === "webgpu" && warmupFails)
				throw new Error("webgpu warm-up failed");
			return { text: "ok" };
		};
	},
}));

const scope = globalThis as unknown as {
	postMessage: (m: Record<string, unknown>) => void;
	onmessage: ((e: { data: unknown }) => Promise<void>) | null;
};

const freshWorker = async (gpu: boolean) => {
	posted.length = 0;
	devices.length = 0;
	scope.postMessage = (m) => posted.push(m);
	Object.defineProperty(globalThis.navigator, "gpu", {
		configurable: true,
		value: gpu ? { requestAdapter: async () => ({}) } : undefined,
	});
	// A new import of the module is a new worker with fresh state.
	await import(`./voice.worker.ts?${Math.random()}`);
	return (data: unknown) => scope.onmessage?.({ data }) ?? Promise.resolve();
};

describe("speech worker device fallback", () => {
	beforeEach(() => {
		gpuFails = false;
		warmupFails = false;
	});

	test("no GPU adapter loads straight on WASM", async () => {
		const send = await freshWorker(false);
		await send({ type: "load", model: "m" });
		expect(devices).toEqual(["wasm"]);
		expect(posted.at(-1)).toMatchObject({ type: "ready", device: "wasm" });
	});

	test("a WebGPU failure asks the page for a WASM worker", async () => {
		gpuFails = true;
		const send = await freshWorker(true);
		await send({ type: "load", model: "m" });
		expect(devices).toEqual(["webgpu"]);
		expect(posted.at(-1)).toMatchObject({ type: "error", retryWasm: true });
	});

	test("a WebGPU warm-up failure also asks for a WASM worker", async () => {
		warmupFails = true;
		const send = await freshWorker(true);
		await send({ type: "load", model: "m" });
		expect(devices).toEqual(["webgpu"]);
		expect(posted.at(-1)).toMatchObject({ type: "error", retryWasm: true });
	});

	test("the retry worker loads on WASM even with an adapter", async () => {
		gpuFails = true;
		const send = await freshWorker(true);
		await send({ type: "load", model: "m", device: "wasm" });
		expect(devices).toEqual(["wasm"]);
		expect(posted.at(-1)).toMatchObject({ type: "ready", device: "wasm" });
	});
});
