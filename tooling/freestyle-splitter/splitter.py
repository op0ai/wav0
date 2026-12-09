# /// script
# requires-python = ">=3.10"
# dependencies = ["audio-separator[cpu]>=0.30", "soundfile", "audioread"]
# ///
"""
Local stem splitter for wav0 Freestyle mode.

Runs on your own machine. The page at /freestyle sends it a beat; it splits the
beat with open-weight models and sends the stems back. Nothing leaves the box
except the one-time model download.

  1. htdemucs (Demucs v4, MIT): drums / bass / other / vocals
  2. Optional, with --drumsep: MDX23C DrumSep splits drums into
     kick / snare / toms / hats / ride / crash. Its weights state no licence,
     so it is off by default; check the terms before you turn it on.

Run:  uv run tooling/freestyle-splitter/splitter.py
  or: pip install "audio-separator[cpu]" soundfile audioread && python splitter.py
"""

from __future__ import annotations

import argparse
import base64
import io
import json
import re
import shutil
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import unquote

import soundfile as sf

STEM_MODEL = "htdemucs.yaml"
DRUM_MODEL = "MDX23C-DrumSep-aufr33-jarredou.ckpt"
MODEL_DIR = Path.home() / ".cache" / "wav0-freestyle" / "models"

# Pages allowed to send audio here. Any other site gets no CORS headers and a
# 403 before its upload is read. Add more with --allow-origin.
LOCAL_ORIGIN = re.compile(r"^http://(localhost|127\.0\.0\.1|\[::1\])(:\d{1,5})?$")
ALLOWED_ORIGINS = {"https://wav0.app", "https://www.wav0.app"}


def origin_allowed(origin: str | None) -> bool:
    if origin is None:
        return True  # not a browser page: a local tool such as curl
    return bool(LOCAL_ORIGIN.match(origin)) or origin in ALLOWED_ORIGINS

ROLE_RULES = [
    (r"\((kick)\)", "kick", "Kick"),
    (r"\((snare)\)", "snare", "Snare"),
    (r"\((hh)\)", "hats", "Hats"),
    (r"\((ride)\)", "hats", "Ride"),
    (r"\((crash)\)", "hats", "Crash"),
    (r"\((toms)\)", "perc", "Toms"),
    (r"\((bass)\)", "bass", "Bass"),
    (r"\((vocals)\)", "vocals", "Vocals"),
    (r"\((other)\)", "music", "Music"),
    (r"\((drums)\)", "perc", "Drums"),
]

_lock = threading.Lock()
_separators: dict[str, object] = {}


def separator(model: str, out_dir: Path):
    from audio_separator.separator import Separator

    sep = _separators.get(model)
    if sep is None:
        sep = Separator(model_file_dir=str(MODEL_DIR), output_format="WAV", log_level=30)
        sep.load_model(model_filename=model)
        _separators[model] = sep
    sep.output_dir = str(out_dir)
    if getattr(sep, "model_instance", None) is not None:
        sep.model_instance.output_dir = str(out_dir)
    return sep


def classify(name: str) -> tuple[str, str]:
    # The drum piece comes last in DrumSep names, so test from the right.
    low = name.lower()
    best = None
    for pattern, role, label in ROLE_RULES:
        for m in re.finditer(pattern, low):
            if best is None or m.start() > best[0]:
                best = (m.start(), role, label)
    return (best[1], best[2]) if best else ("music", "Music")


def wav_b64(path: Path) -> tuple[str, float]:
    data, sr = sf.read(str(path), always_2d=True)
    rms = float((data**2).mean() ** 0.5) if data.size else 0.0
    buf = io.BytesIO()
    sf.write(buf, data, sr, format="WAV", subtype="PCM_16")
    return base64.b64encode(buf.getvalue()).decode("ascii"), rms


def split(audio_path: Path, work: Path, drums: bool) -> list[dict]:
    first = work / "stems"
    first.mkdir()
    with _lock:
        names = separator(STEM_MODEL, first).separate(str(audio_path))
    files = [first / Path(n).name for n in names]
    out_files = [f for f in files if "(drums)" not in f.name.lower()] if drums else files
    drum_file = next((f for f in files if "(drums)" in f.name.lower()), None)
    if drums and drum_file is not None:
        second = work / "drums"
        second.mkdir()
        with _lock:
            names = separator(DRUM_MODEL, second).separate(str(drum_file))
        out_files += [second / Path(n).name for n in names]

    stems = []
    for f in out_files:
        role, label = classify(f.name)
        b64, rms = wav_b64(f)
        if rms < 1e-3:  # about -60 dBFS: nothing there
            continue
        stems.append({"name": label, "role": role, "wav": b64, "file": f.name})
    return stems


class Handler(BaseHTTPRequestHandler):
    drums = False

    def cors(self):
        origin = self.headers.get("Origin")
        self.send_header("Vary", "Origin")
        if origin is None or not origin_allowed(origin):
            return
        self.send_header("Access-Control-Allow-Origin", origin)
        self.send_header("Access-Control-Allow-Methods", "GET, POST, OPTIONS")
        self.send_header("Access-Control-Allow-Headers", "content-type, x-file-name")
        # Chrome's Private Network Access: lets an allowed https page call localhost.
        self.send_header("Access-Control-Allow-Private-Network", "true")

    def reply(self, code: int, body: dict):
        raw = json.dumps(body).encode()
        self.send_response(code)
        self.cors()
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def do_OPTIONS(self):  # noqa: N802
        self.send_response(204)
        self.cors()
        self.end_headers()

    def do_GET(self):  # noqa: N802
        if self.path.startswith("/health"):
            self.reply(200, {"ok": True, "models": [STEM_MODEL, DRUM_MODEL if self.drums else None]})
        else:
            self.reply(404, {"error": "not found"})

    def do_POST(self):  # noqa: N802
        if not self.path.startswith("/split"):
            self.reply(404, {"error": "not found"})
            return
        if not origin_allowed(self.headers.get("Origin")):
            # Refuse before reading the upload, so other sites can't start work.
            self.close_connection = True
            self.reply(403, {"error": "origin not allowed; see --allow-origin"})
            return
        length = int(self.headers.get("content-length", "0"))
        if length <= 0 or length > 200 * 1024 * 1024:
            self.reply(400, {"error": "send 1 byte to 200 MB of audio"})
            return
        name = unquote(self.headers.get("x-file-name", "beat.wav"))
        suffix = Path(name).suffix.lower() or ".wav"
        if not re.fullmatch(r"\.[a-z0-9]{1,5}", suffix):
            suffix = ".wav"
        work = Path(tempfile.mkdtemp(prefix="wav0-freestyle-"))
        try:
            src = work / f"beat{suffix}"
            src.write_bytes(self.rfile.read(length))
            started = time.time()
            stems = split(src, work, self.drums)
            secs = round(time.time() - started, 1)
            print(f"split {name}: {len(stems)} stems in {secs}s")
            self.reply(200, {"stems": stems, "seconds": secs})
        except Exception as exc:  # report, don't crash the server
            self.reply(500, {"error": str(exc)})
        finally:
            shutil.rmtree(work, ignore_errors=True)

    def log_message(self, fmt, *args):
        pass


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--port", type=int, default=7869)
    ap.add_argument(
        "--drumsep",
        action="store_true",
        help="also split drums into kick/snare/hats with MDX23C DrumSep (weights state no licence)",
    )
    ap.add_argument(
        "--allow-origin",
        action="append",
        default=[],
        metavar="URL",
        help="also accept splits from this page origin, e.g. https://my-preview.example",
    )
    args = ap.parse_args()
    if shutil.which("ffmpeg") is None:
        raise SystemExit("ffmpeg is not on PATH; install it first (see README)")
    ALLOWED_ORIGINS.update(o.rstrip("/") for o in args.allow_origin)
    MODEL_DIR.mkdir(parents=True, exist_ok=True)
    Handler.drums = args.drumsep
    server = ThreadingHTTPServer(("127.0.0.1", args.port), Handler)
    print(f"wav0 freestyle splitter on http://127.0.0.1:{args.port} (models in {MODEL_DIR})")
    server.serve_forever()


if __name__ == "__main__":
    main()
