import { fileURLToPath } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

const web = fileURLToPath(new URL("../../apps/web", import.meta.url));

// Large libraries load from public CDNs at runtime, so the Worker only carries
// Freestyle's own code. Speech still runs on the listener's device.
const CDN: Record<string, string> = {
	react: "https://esm.sh/react@19.2.0",
	"react/jsx-runtime": "https://esm.sh/react@19.2.0/jsx-runtime",
	"react-dom/client":
		"https://esm.sh/react-dom@19.2.0/client?deps=react@19.2.0",
	"@huggingface/transformers":
		"https://cdn.jsdelivr.net/npm/@huggingface/transformers@4.3.2",
};

export default defineConfig({
	plugins: [react(), tailwindcss()],
	resolve: { alias: { "@": web } },
	build: {
		outDir: "dist",
		emptyOutDir: true,
		target: "es2022",
		rollupOptions: { external: Object.keys(CDN), output: { paths: CDN } },
	},
	worker: {
		format: "es",
		rollupOptions: { external: Object.keys(CDN), output: { paths: CDN } },
	},
});
