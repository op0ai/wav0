# Freestyle preview (Cloudflare Worker)

Builds `/freestyle` on its own, without the Next.js app around it, and packs
it into one Cloudflare Worker module (`dist-worker/worker.js`, about 35 KB).
React and transformers.js load from public CDNs at runtime; speech still runs
on the listener's device.

```sh
cd tooling/freestyle-preview
bun run build && bun run pack
```

Deploy `dist-worker/worker.js` as a module Worker (for example with
`wrangler deploy dist-worker/worker.js --name <your-worker>`). The build output
is not committed; rebuild it when Freestyle changes.
