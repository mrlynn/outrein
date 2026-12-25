"""Outrein image engine: a small loopback server around mflux.

Outrein writes this file into its engine folder and starts it with the
engine's own Python. It is a private contract with imageengine.rs, versioned
by PROTOCOL; nothing else should talk to it.

- Binds 127.0.0.1 on a free port and prints one JSON line with the port.
- Every request needs the bearer token from OH_ENGINE_TOKEN.
- One job at a time. /generate streams NDJSON: step events, then done or error.
- All MLX work (load, generate, unload) runs on one worker thread. MLX keeps
  its default streams per thread, so a model loaded on one thread can't
  generate on another ("There is no Stream(cpu, 0) in current thread").
- Exits when Outrein goes away (parent pid check) or on /shutdown.

`--fake` serves solid-colour PNGs without mflux, for Outrein's tests.
`--check` imports mflux and MLX, prints their versions and exits.
Only the standard library is imported at the top, so --fake runs anywhere.
"""

import json
import os
import queue
import socketserver
import struct
import sys
import threading
import time
import zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PROTOCOL = 1
FAKE = "--fake" in sys.argv
TOKEN = os.environ.get("OH_ENGINE_TOKEN", "")
PARENT = int(os.environ.get("OH_PARENT_PID", "0") or 0)

_job_lock = threading.Lock()
_cancel = threading.Event()
_state = {"model": None, "loaded": None, "busy": False}


class _Worker:
    """One long-lived thread that runs every MLX call, in order."""

    def __init__(self):
        self.jobs = queue.Queue()
        self.thread = threading.Thread(target=self._run, name="mlx", daemon=True)
        self.thread.start()

    def _run(self):
        while True:
            fn, args, box, done = self.jobs.get()
            try:
                box["value"] = fn(*args)
            except BaseException as err:  # noqa: BLE001
                box["error"] = err
            done.set()

    def call(self, fn, *args):
        box, done = {}, threading.Event()
        self.jobs.put((fn, args, box, done))
        done.wait()
        if "error" in box:
            raise box["error"]
        return box.get("value")


_worker = _Worker()


def _mlx_thread_check():
    """In --fake mode, fail the way MLX does if a model is used off its thread."""
    owner = _state.get("thread")
    if owner is not None and owner != threading.get_ident():
        raise RuntimeError("There is no Stream(cpu, 0) in current thread.")


class Cancelled(Exception):
    pass


class OutOfMemory(Exception):
    pass


def versions():
    if FAKE:
        return {"mflux": "fake", "mlx": "fake"}
    import importlib.metadata as md

    out = {}
    for name in ("mflux", "mlx"):
        try:
            out[name] = md.version(name)
        except md.PackageNotFoundError:
            out[name] = None
    return out


def solid_png(width, height, rgb=(64, 128, 200)):
    """A valid PNG of one colour, made with the standard library only."""
    row = b"\x00" + bytes(rgb) * width
    raw = row * height

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)

    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(raw, 6)) + chunk(b"IEND", b"")


def looks_like_oom(err):
    text = str(err).lower()
    return isinstance(err, MemoryError) or "out of memory" in text or "insufficient memory" in text or "metal::malloc" in text


# ---- mflux --------------------------------------------------------------


def _model_class(family, mode):
    """The mflux class and ModelConfig for a catalog family."""
    from mflux.models.common.config.model_config import ModelConfig

    if family in ("flux2-klein-4b", "flux2-klein-9b"):
        config = ModelConfig.flux2_klein_4b() if family.endswith("4b") else ModelConfig.flux2_klein_9b()
        if mode == "edit":
            from mflux.models.flux2.variants.edit.flux2_klein_edit import Flux2KleinEdit

            return Flux2KleinEdit, config
        from mflux.models.flux2.variants.txt2img.flux2_klein import Flux2Klein

        return Flux2Klein, config
    if family == "z-image-turbo":
        if mode == "edit":
            raise ValueError("Z-Image Turbo can only create images")
        from mflux.models.z_image.variants.z_image import ZImage

        return ZImage, ModelConfig.z_image_turbo()
    raise ValueError(f"unknown model family {family}")


def load_model(req):
    key = (req["modelId"], req.get("mode", "create"))
    if _state["loaded"] == key:
        return 0.0
    unload_model()
    started = time.monotonic()
    if FAKE:
        if os.environ.get("OH_FAKE_FAIL") == "load":
            raise RuntimeError("fake load failure")
        _state["model"] = "fake"
        _state["thread"] = threading.get_ident()
    else:
        cls, config = _model_class(req["family"], key[1])
        # Pre-quantized weights carry their bit width, so no quantize argument.
        _state["model"] = cls(model_path=req["path"], model_config=config)
    _state["loaded"] = key
    return time.monotonic() - started


def unload_model():
    if _state["model"] is None:
        return
    _state["model"] = None
    _state["loaded"] = None
    if not FAKE:
        import gc

        import mlx.core as mx

        gc.collect()
        mx.clear_cache()


class _Progress:
    """mflux in-loop callback: reports each step and stops on cancel."""

    def __init__(self, emit, total):
        self.emit = emit
        self.total = total
        self.i = 0

    def call_in_loop(self, *args, **kwargs):
        self.i += 1
        self.emit({"event": "step", "i": self.i, "n": self.total})
        if _cancel.is_set():
            # mflux turns this into StopImageGenerationException at the step boundary.
            raise KeyboardInterrupt


def generate(req, emit):
    if _state["model"] is None:
        raise RuntimeError("no model is loaded")
    steps = int(req["steps"])
    width, height = int(req["width"]), int(req["height"])
    out = req["outPath"]
    started = time.monotonic()
    if FAKE:
        _mlx_thread_check()
        fail = os.environ.get("OH_FAKE_FAIL")
        if fail == "oom":
            raise OutOfMemory("fake out of memory")
        if fail == "crash":
            os._exit(3)
        for i in range(steps):
            if _cancel.is_set():
                raise Cancelled()
            emit({"event": "step", "i": i + 1, "n": steps})
            time.sleep(float(os.environ.get("OH_FAKE_STEP_SECONDS", "0")))
        with open(out, "wb") as f:
            f.write(solid_png(width, height))
        peak = 123456789
    else:
        import mlx.core as mx
        from mflux.utils.exceptions import StopImageGenerationException

        model = _state["model"]
        progress = _Progress(emit, steps)
        model.callbacks.in_loop.append(progress)
        mx.reset_peak_memory()
        try:
            kwargs = dict(seed=int(req["seed"]), prompt=req["prompt"], num_inference_steps=steps, width=width, height=height)
            if req.get("imagePath"):
                kwargs["image_paths"] = [req["imagePath"]]
            image = model.generate_image(**kwargs)
        except StopImageGenerationException as err:
            raise Cancelled() from err
        except Exception as err:  # noqa: BLE001
            if looks_like_oom(err):
                raise OutOfMemory(str(err)) from err
            raise
        finally:
            model.callbacks.in_loop.remove(progress)
        image.image.save(out)
        peak = int(mx.get_peak_memory())
    return {
        "event": "done",
        "path": out,
        "seed": int(req["seed"]),
        "steps": steps,
        "seconds": round(time.monotonic() - started, 2),
        "peakBytes": peak,
    }


# ---- HTTP ---------------------------------------------------------------


class Handler(BaseHTTPRequestHandler):
    # HTTP/1.0: a streamed answer ends when the connection closes.
    protocol_version = "HTTP/1.0"

    def log_message(self, fmt, *args):  # prompts stay out of the log
        sys.stderr.write("%s %s\n" % (self.command, self.path))

    def _send(self, code, body):
        data = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def _authorized(self):
        if self.headers.get("Authorization", "") != f"Bearer {TOKEN}":
            self._send(401, {"error": "unauthorized"})
            return False
        return True

    def _body(self):
        length = int(self.headers.get("Content-Length", "0") or 0)
        return json.loads(self.rfile.read(length) or b"{}")

    def do_GET(self):
        if not self._authorized():
            return
        if self.path == "/health":
            loaded = _state["loaded"]
            self._send(
                200,
                {
                    "ok": True,
                    "protocol": PROTOCOL,
                    **versions(),
                    "loaded": {"modelId": loaded[0], "mode": loaded[1]} if loaded else None,
                    "busy": _state["busy"],
                },
            )
        else:
            self._send(404, {"error": "not found"})

    def do_POST(self):
        if not self._authorized():
            return
        route = self.path
        if route == "/cancel":
            _cancel.set()
            self._send(200, {"ok": True})
            return
        if route == "/shutdown":
            self._send(200, {"ok": True})
            threading.Thread(target=lambda: (time.sleep(0.1), os._exit(0)), daemon=True).start()
            return
        if not _job_lock.acquire(blocking=False):
            self._send(409, {"error": "busy"})
            return
        held = True

        def release_job():
            nonlocal held
            if held:
                held = False
                _state["busy"] = False
                _job_lock.release()

        try:
            _state["busy"] = True
            _cancel.clear()
            req = self._body()
            if route == "/load":
                # Reply only after the lock is free. Outrein posts /generate
                # as soon as /load answers, and a held lock would 409 that job.
                code, body = self._load_reply(req)
                release_job()
                self._send(code, body)
            elif route == "/unload":
                _worker.call(unload_model)
                release_job()
                self._send(200, {"ok": True})
            elif route == "/generate":
                self._generate(req)
            else:
                release_job()
                self._send(404, {"error": "not found"})
        finally:
            release_job()

    def _load_reply(self, req):
        try:
            seconds = _worker.call(load_model, req)
        except Exception as err:  # noqa: BLE001
            _worker.call(unload_model)
            if looks_like_oom(err):
                return 507, {"error": "oom", "detail": str(err)[:300]}
            return 500, {"error": "load", "detail": f"{type(err).__name__}: {err}"[:500]}
        return 200, {"ok": True, "loadSeconds": round(seconds, 2)}

    def _generate(self, req):
        self.send_response(200)
        self.send_header("Content-Type", "application/x-ndjson")
        self.end_headers()

        def emit(event):
            self.wfile.write((json.dumps(event) + "\n").encode())
            self.wfile.flush()

        try:
            # emit runs on the worker thread too; this thread just waits.
            emit(_worker.call(generate, req, emit))
        except Cancelled:
            emit({"event": "error", "kind": "cancelled", "detail": "stopped"})
        except OutOfMemory as err:
            emit({"event": "error", "kind": "oom", "detail": str(err)[:300]})
        except BrokenPipeError:
            pass
        except Exception as err:  # noqa: BLE001
            emit({"event": "error", "kind": "failed", "detail": f"{type(err).__name__}: {err}"[:500]})


def watch_parent():
    """Exit when Outrein is gone, so a crash or force-quit leaves nothing behind."""
    while True:
        time.sleep(2)
        if PARENT and os.getppid() != PARENT:
            os._exit(0)


class Server(ThreadingHTTPServer):
    """HTTPServer looks up this machine's network name when it starts. On a Mac
    that lookup can hang for half a minute, and nothing here uses the name."""

    def server_bind(self):
        socketserver.TCPServer.server_bind(self)
        self.server_name, self.server_port = self.server_address[:2]


def main():
    if "--check" in sys.argv:
        if not FAKE:
            import mflux  # noqa: F401
            import mlx.core  # noqa: F401
        print(json.dumps({"ok": True, "protocol": PROTOCOL, "python": sys.version.split()[0], **versions()}))
        return
    if not TOKEN:
        sys.exit("OH_ENGINE_TOKEN is not set")
    server = Server(("127.0.0.1", 0), Handler)
    threading.Thread(target=watch_parent, daemon=True).start()
    print(json.dumps({"event": "listening", "port": server.server_address[1], "protocol": PROTOCOL}), flush=True)
    server.serve_forever()


if __name__ == "__main__":
    main()
