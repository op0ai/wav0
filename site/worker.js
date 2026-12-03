// wav0.app landing worker (preview). Download target is set in DOWNLOAD_URL once a public build exists.
const DOWNLOAD_URL = ""; // empty until the signed macOS build and its public source are published
const SOURCE_URL = "https://github.com/op0ai/wav0";

const page = (body) => `<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>wav0 Studio</title>
<meta name="description" content="wav0 Studio is an open-source music studio for your Mac that your agents can work in.">
<meta name="robots" content="noindex">
<link rel="icon" href="data:image/svg+xml,${encodeURIComponent(mark(64))}">
<style>
:root{--bg:#0b0b0c;--fg:#f2f2f0;--mute:#9a9a96;--line:#232326;--card:#121214;--acc:#c8ff5a}
*{box-sizing:border-box;margin:0}
body{background:var(--bg);color:var(--fg);font:16px/1.55 ui-sans-serif,system-ui,-apple-system,"Segoe UI",sans-serif;-webkit-font-smoothing:antialiased}
a{color:inherit}
.wrap{max-width:1040px;margin:0 auto;padding:0 24px}
nav{display:flex;align-items:center;justify-content:space-between;padding:22px 0}
.brand{display:flex;gap:10px;align-items:center;font:600 15px ui-monospace,SFMono-Regular,Menlo,monospace;letter-spacing:-.02em;text-decoration:none}
.links{display:flex;gap:22px;font-size:14px;color:var(--mute)}
.links a{text-decoration:none}.links a:hover{color:var(--fg)}
.hero{padding:96px 0 72px;text-align:center}
.eyebrow{display:inline-block;font:500 12px ui-monospace,Menlo,monospace;color:var(--mute);border:1px solid var(--line);border-radius:999px;padding:5px 12px;margin-bottom:28px}
h1{font-size:clamp(40px,7vw,76px);line-height:1.02;letter-spacing:-.045em;font-weight:650}
h1 span{color:var(--mute)}
.lede{max-width:620px;margin:24px auto 0;font-size:18px;color:var(--mute)}
.ctas{display:flex;gap:12px;justify-content:center;margin-top:36px;flex-wrap:wrap}
.btn{display:inline-flex;align-items:center;gap:10px;height:46px;padding:0 22px;border-radius:999px;font-weight:600;font-size:15px;text-decoration:none;transition:transform .12s ease,opacity .12s ease}
.btn:active{transform:scale(.97)}
.primary{background:var(--fg);color:var(--bg)}.primary:hover{opacity:.9}
.ghost{border:1px solid var(--line);color:var(--fg)}.ghost:hover{border-color:#3a3a3e}
.note{margin-top:14px;font-size:13px;color:var(--mute)}
.wave{margin:64px auto 0;max-width:880px;height:120px;display:flex;align-items:center;gap:3px}
.wave i{flex:1;background:linear-gradient(var(--fg),#555);border-radius:2px;opacity:.85;animation:p 1.6s ease-in-out infinite;transform-origin:center}
@keyframes p{0%,100%{transform:scaleY(.35)}50%{transform:scaleY(1)}}
@media (prefers-reduced-motion:reduce){.wave i{animation:none}}
.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(240px,1fr));gap:14px;padding:72px 0}
.card{background:var(--card);border:1px solid var(--line);border-radius:16px;padding:22px}
.card h3{font-size:16px;font-weight:600;letter-spacing:-.01em;margin-bottom:8px}
.card p{color:var(--mute);font-size:14.5px}
.kbd{font:500 12px ui-monospace,Menlo,monospace;color:var(--acc)}
.connect{border:1px solid var(--line);border-radius:20px;padding:36px;display:grid;grid-template-columns:1.1fr 1fr;gap:28px;align-items:center;margin-bottom:72px;background:linear-gradient(180deg,#121214,#0d0d0e)}
.connect h2{font-size:28px;letter-spacing:-.03em;line-height:1.15;margin-bottom:12px}
.connect p{color:var(--mute)}
pre{background:#08080a;border:1px solid var(--line);border-radius:12px;padding:16px;font:12.5px/1.6 ui-monospace,Menlo,monospace;color:#d6d6d2;overflow:auto}
@media(max-width:760px){.connect{grid-template-columns:1fr}}
footer{border-top:1px solid var(--line);padding:28px 0 48px;color:var(--mute);font-size:13px;display:flex;justify-content:space-between;gap:16px;flex-wrap:wrap}
</style></head><body>${body}</body></html>`;

function mark(size) {
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 64 64"><rect width="64" height="64" rx="14" fill="#0b0b0c"/><ellipse cx="32" cy="32" rx="17" ry="22" fill="none" stroke="#f2f2f0" stroke-width="5"/><path d="M19 32h5l3-9 5 18 5-14 3 5h5" fill="none" stroke="#f2f2f0" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"/></svg>`;
}

const nav = `<nav class="wrap"><a class="brand" href="/">${mark(22)}wav0</a><div class="links"><a href="#agents">Agents</a><a href="${SOURCE_URL}" rel="noopener">Source</a><a href="/download">Download</a></div></nav>`;

const bars = Array.from({ length: 72 }, (_, i) => `<i style="animation-delay:${((i * 53) % 160) / 100}s;height:${30 + ((i * 37) % 70)}%"></i>`).join("");

const home = page(`${nav}
<main class="wrap">
<section class="hero">
  <span class="eyebrow">open source · macOS first · pre-alpha</span>
  <h1>Your studio.<br><span>Your agents in it.</span></h1>
  <p class="lede">wav0 Studio is a fast, native music studio for your Mac. Record, arrange and mix with built-in instruments and effects or your own AU, VST3 and CLAP plugins, and let your agents work right alongside you.</p>
  <div class="ctas">
    <a class="btn primary" href="/download">${apple()}Download for macOS</a>
    <a class="btn ghost" href="${SOURCE_URL}" rel="noopener">View source</a>
  </div>
  <p class="note">Free and open source. No subscription.</p>
  <div class="wave" aria-hidden="true">${bars}</div>
</section>
<section class="grid">
  <div class="card"><span class="kbd">engine</span><h3>Native and fast</h3><p>A real-time C++ audio engine that never blocks the audio thread, and a GPU-drawn timeline, piano roll and meters.</p></div>
  <div class="card"><span class="kbd">sound</span><h3>Everything to finish a track</h3><p>Audio and MIDI tracks, a sampler and drum rack, automation, sends, tempo changes and bounce in place.</p></div>
  <div class="card"><span class="kbd">undo</span><h3>Agent edits you can trust</h3><p>Every change an agent makes is checked first and lands as one undo step. Nothing half-applied, ever.</p></div>
  <div class="card"><span class="kbd">local</span><h3>Stays on your Mac</h3><p>Agents reach your session over a local-only link with a per-install key. No cloud sits between them and your project.</p></div>
</section>
<section class="connect" id="agents">
  <div><h2>Connect your hyperjam,<br>or any MCP app.</h2><p>Open Settings › General and press <b>Connect hyperjam</b>. Your hyperjam can read the project, add tracks and devices, write parts and drive the transport while you play. Claude Desktop, Cursor and other MCP apps work the same way.</p></div>
  <pre>{
  "mcpServers": {
    "wav0-studio": {
      "command": "…/wav0 Studio.app/Contents/MacOS/device-studio",
      "args": ["mcp", "--client", "hyperjam"]
    }
  }
}</pre>
</section>
</main>
<footer class="wrap"><span>wav0 Studio is a modified version of <a href="https://github.com/devicedaw/device" rel="noopener">Device</a>, licensed under the GNU AGPL v3 or later. <a href="${SOURCE_URL}" rel="noopener">Source code</a>.</span><span>© op0</span></footer>`);

const download = page(`${nav}<main class="wrap"><section class="hero"><span class="eyebrow">macOS 13+ · Apple silicon and Intel</span><h1>Almost ready.</h1><p class="lede">The signed macOS build of wav0 Studio is being packaged now. Check back shortly, or build it yourself from the source.</p><div class="ctas"><a class="btn ghost" href="${SOURCE_URL}" rel="noopener">View source</a><a class="btn ghost" href="/">Back</a></div></section></main>`);

function apple() {
  return `<svg width="15" height="18" viewBox="0 0 15 18" aria-hidden="true"><path fill="currentColor" d="M12.4 9.6c0-2.3 1.9-3.4 2-3.5-1.1-1.6-2.8-1.8-3.4-1.8-1.4-.1-2.8.9-3.5.9-.7 0-1.8-.9-3-.8C3 4.4 1.6 5.3.8 6.7c-1.7 2.9-.4 7.1 1.2 9.4.8 1.1 1.7 2.4 2.9 2.3 1.2 0 1.6-.7 3-.7s1.8.7 3 .7c1.3 0 2.1-1.1 2.8-2.3.9-1.3 1.3-2.6 1.3-2.6s-2.6-1-2.6-3.9zM10.2 2.9c.6-.8 1.1-1.8 1-2.9-.9 0-2 .6-2.7 1.4-.6.7-1.1 1.8-1 2.8 1 .1 2-.5 2.7-1.3z"/></svg>`;
}

export default {
  async fetch(req) {
    const { pathname } = new URL(req.url);
    const html = (b, s = 200) => new Response(b, { status: s, headers: { "content-type": "text/html; charset=utf-8", "cache-control": "public, max-age=300", "x-content-type-options": "nosniff", "referrer-policy": "strict-origin-when-cross-origin" } });
    if (pathname === "/download" || pathname === "/download/") {
      return DOWNLOAD_URL ? Response.redirect(DOWNLOAD_URL, 302) : html(download);
    }
    if (pathname === "/source") return Response.redirect(SOURCE_URL, 302);
    if (pathname === "/discord") return Response.redirect("https://discord.gg/txUhHEXHs9", 302);
    if (pathname === "/") return html(home);
    return html(page(`${nav}<main class="wrap"><section class="hero"><h1>Not here.</h1><div class="ctas"><a class="btn ghost" href="/">Home</a></div></section></main>`), 404);
  },
};
