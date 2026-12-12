"""Private llama.cpp runtime for GGUF meeting notes."""
from contextlib import contextmanager
import hashlib
import json
from pathlib import Path
import secrets
import shutil
import socket
import subprocess
import tempfile
import time
from urllib.request import build_opener, ProxyHandler, HTTPRedirectHandler, Request
import zipfile

from .local_models import ROOT, download

MODEL = "Qwen3-4B-Instruct-2507-Q4_K_M.gguf"
NOTES = ROOT / "notes"
RUNTIME = NOTES / "llama"
ASSET = "llama-b13043-bin-win-cpu-x64.zip"
SHA256 = "cda6bd83045242f4d1490bc7ff7bf44720db61e71175d23a67c7a86cc5d57886"


def executable():
    managed = RUNTIME / "llama-server.exe"
    return str(managed) if managed.is_file() else shutil.which("llama-server")


def status():
    return "ready" if executable() and (NOTES / MODEL).is_file() else "missing"


def install(progress):
    NOTES.mkdir(parents=True, exist_ok=True)
    if not executable():
        with tempfile.TemporaryDirectory(dir=NOTES) as directory:
            archive = Path(directory) / ASSET
            download("https://github.com/ggml-org/llama.cpp/releases/download/b13043/" + ASSET, archive, progress)
            with archive.open("rb") as source:
                if hashlib.file_digest(source, "sha256").hexdigest() != SHA256:
                    raise RuntimeError("De checksum van llama.cpp klopt niet.")
            RUNTIME.mkdir(exist_ok=True)
            with zipfile.ZipFile(archive) as bundle:
                members = {Path(item.filename).name: item for item in bundle.infolist() if not item.is_dir()}
                for name in sorted(members, key=lambda name: name.lower() == "llama-server.exe"):
                    if not (name.lower().endswith(".dll") or name.lower() == "llama-server.exe"):
                        continue
                    target = RUNTIME / name
                    pending = target.with_suffix(".part")
                    with bundle.open(members[name]) as source, pending.open("wb") as target_file:
                        shutil.copyfileobj(source, target_file)
                    pending.replace(target)
            if not executable():
                raise RuntimeError("llama-server.exe ontbreekt in het pakket.")
    target = NOTES / MODEL
    if not target.is_file():
        download("https://huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF/resolve/a06e946/" + MODEL, target, progress)
    progress("llama.cpp en GGUF lokaal controleren")
    with server():
        pass


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


_opener = build_opener(ProxyHandler({}), NoRedirect())


@contextmanager
def server():
    binary = executable()
    if not binary or not (NOTES / MODEL).is_file():
        raise RuntimeError("Installeer llama.cpp en Qwen GGUF via Instellingen.")
    with socket.socket() as reservation:
        reservation.bind(("127.0.0.1", 0))
        port = reservation.getsockname()[1]
    key = secrets.token_hex(32)

    def request(path, data=None, timeout=3):
        body = None if data is None else json.dumps(data).encode("utf-8")
        headers = {"Content-Type": "application/json", "Authorization": "Bearer " + key}
        return _opener.open(Request(f"http://127.0.0.1:{port}/" + path, data=body, headers=headers), timeout=timeout)

    with tempfile.TemporaryFile() as logs:
        process = subprocess.Popen([binary, "-m", str(NOTES / MODEL), "--host", "127.0.0.1",
                                    "--port", str(port), "--api-key", key, "-c", "8192", "-np", "1", "-ngl", "0"],
                                   stdout=logs, stderr=logs, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        try:
            deadline = time.monotonic() + 120
            while process.poll() is None and time.monotonic() < deadline:
                try:
                    with request("health") as response:
                        if json.load(response).get("status") == "ok":
                            break
                except (OSError, ValueError):
                    time.sleep(.35)
            else:
                logs.seek(0, 2)
                logs.seek(max(0, logs.tell() - 1800))
                detail = logs.read().decode("utf-8", errors="replace").strip().splitlines()
                raise RuntimeError("llama.cpp start niet. " + (detail[-1] if detail else "Geen antwoord binnen twee minuten."))
            yield request
        finally:
            if process.poll() is None:
                process.terminate()
            process.wait()
