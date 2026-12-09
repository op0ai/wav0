import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { VoiceControl } from "./voice";

// Stand-in for the browser Worker: records what the controller sends and lets
// a test answer as the speech worker would.
class FakeWorker {
	static made: FakeWorker[] = [];
	sent: Array<Record<string, unknown>> = [];
	terminated = false;
	onmessage: ((e: { data: unknown }) => void) | null = null;
	onerror: ((e: { message: string }) => void) | null = null;
	constructor() {
		FakeWorker.made.push(this);
	}
	postMessage(m: Record<string, unknown>) {
		this.sent.push(m);
	}
	terminate() {
		this.terminated = true;
	}
	reply(data: unknown) {
		this.onmessage?.({ data });
	}
}

const real = globalThis.Worker;

describe("VoiceControl worker fallback", () => {
	beforeEach(() => {
		FakeWorker.made = [];
		(globalThis as { Worker: unknown }).Worker = FakeWorker;
	});
	afterEach(() => {
		(globalThis as { Worker: unknown }).Worker = real;
	});

	test("a WebGPU failure replaces the worker with a WASM one", () => {
		const v = new VoiceControl("m");
		v.loadModel();
		const [first] = FakeWorker.made;
		expect(first.sent[0]).toMatchObject({ type: "load", device: undefined });

		first.reply({ type: "error", message: "gpu", retryWasm: true });
		expect(first.terminated).toBe(true);
		expect(FakeWorker.made).toHaveLength(2);
		const second = FakeWorker.made[1];
		expect(second.sent[0]).toMatchObject({ type: "load", device: "wasm" });
		expect(v.status.kind).toBe("loading");

		second.reply({ type: "ready", device: "wasm", model: "m" });
		expect(v.status).toEqual({ kind: "ready", device: "wasm", model: "m" });
	});

	test("a failure on the WASM worker ends in an error, not another retry", () => {
		const v = new VoiceControl("m");
		v.loadModel();
		FakeWorker.made[0].reply({
			type: "error",
			message: "gpu",
			retryWasm: true,
		});
		const second = FakeWorker.made[1];
		second.reply({ type: "error", message: "wasm broke", retryWasm: true });
		expect(second.terminated).toBe(true);
		expect(FakeWorker.made).toHaveLength(2);
		expect(v.status).toEqual({ kind: "error", message: "wasm broke" });
	});

	test("an ordinary load error does not retry", () => {
		const v = new VoiceControl("m");
		v.loadModel();
		FakeWorker.made[0].reply({ type: "error", message: "no model" });
		expect(FakeWorker.made).toHaveLength(1);
		expect(v.status).toEqual({ kind: "error", message: "no model" });
	});
});
