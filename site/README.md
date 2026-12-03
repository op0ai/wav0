# wav0.app site

One Cloudflare Worker (`worker.js`) that serves the wav0 Studio landing page and `/download`.

- Preview: `cd site && bunx wrangler deploy` → `wav0-site.opzero.workers.dev`.
- Download: set `DOWNLOAD_URL` in `worker.js` to the signed `.dmg` once it is published with its
  source (AGPL). Until then `/download` shows a short "almost ready" page.
- Going live on wav0.app means replacing the old Vercel A records in the wav0.app zone with a
  Worker custom domain. Do that only on Arth's yes.
