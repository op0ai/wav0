# Freestyle preview (Cloudflare Worker)

Builds `/freestyle` on its own, without the Next.js app around it, and packs
it into one Cloudflare Worker module (`dist-worker/worker.js`, about 35 KB).
React and transformers.js load from public CDNs at runtime; speech still runs
on the listener's device.

```sh
cd tooling/freestyle-preview
bun run build && bun run pack
```

`dist-worker/worker.js` is committed so it can be deployed from the branch
through the op0 Executor's Cloudflare connection (worker
`wav0-freestyle-preview` on the op0/cordrun account, served on its
workers.dev subdomain). Rebuild and commit it when Freestyle changes.
