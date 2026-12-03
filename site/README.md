# wav0.app site

One Cloudflare Worker (`worker.js`) that serves the wav0 Studio landing page and `/download`.

- Deploy: `cd site && bunx wrangler deploy`.
- Download: set `DOWNLOAD_URL` in `worker.js` to the signed `.dmg` once it is published.
  Until then `/download` shows a short "almost ready" page.
