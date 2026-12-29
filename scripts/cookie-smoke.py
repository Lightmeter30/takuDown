"""Test a synthetic export across real process exits, then a gated loopback MP4.

No installed browser, account, browser profile, or external website is used.
"""
import ctypes
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import zipfile

ROOT = Path(__file__).resolve().parents[1]
TOOLS = Path(os.environ["TD_TOOLS"]).resolve()
SAMPLE = "SYNTHETIC_TAKUDOWN_TEST_ONLY"


def engine_step(profile, step):
    dll = ctypes.CDLL(str(TOOLS.parent / "takudown.dll"))
    dll.td_request.argtypes = [ctypes.c_char_p]
    dll.td_request.restype = ctypes.c_void_p
    dll.td_free.argtypes = [ctypes.c_void_p]
    dll.td_free.restype = None

    def request(action, **params):
        ptr = dll.td_request(json.dumps(dict(action=action, **params)).encode())
        try:
            response = ctypes.string_at(ptr)
        finally:
            dll.td_free(ptr)
        assert SAMPLE.encode() not in response
        message = json.loads(response)
        assert message["ok"], message.get("error")
        return message["result"]

    tools = TOOLS if step == "import" else profile.parent / "test-tools"
    request("init", state=str(profile), output=str(profile / "downloads"), tools=str(tools))
    source = profile / "synthetic.json"
    if step == "import":
        source.write_text(json.dumps([
            dict(domain=".youtube.com", name="sample", value=SAMPLE, expires=-1),
            dict(domain=".example.org", name="unrelated", value="skip"),
        ]), encoding="utf-8")
        result = request("cookieVault", op="import", site="youtube", nativePath=str(source))
        assert result["youtube"]["count"] == 1
        source.unlink()
    else:
        assert not source.exists()
        result = request("cookieVault", op="get")
        assert result["youtube"]["count"] == 1 and not result["xiaohongshu"]["present"]
        request("add", url="https://youtu.be/abcdefghijk?si=test", mode="auto", quality="best")
        for _ in range(180):
            queue = request("list")
            if not queue["active"]:
                break
            time.sleep(0.1)
        job = queue["tasks"][0]
        assert job["status"] == "done" and job["imported"] and not job["chrome"], job["message"]
        assert Path(job["path"]).read_bytes() == Path(os.environ["TD_VIDEO"]).read_bytes()
        result = request("cookieVault", op="remove", site="youtube")
        assert not result["youtube"]["present"]


def check_restart(root, port):
    # The fresh process receives a disposable tools directory with no Chrome.
    # Intercept only the network extraction step. Verify the URL and the real
    # library's scoped jar, then let the library download a loopback file.
    tools = root / "test-tools"
    shutil.copytree(TOOLS / "python", tools / "python")
    (tools / "yt-dlp.exe").touch()
    fixture = f"""import sys
sys.path[0] = {str(TOOLS / 'yt-dlp')!r}
sys.modules.pop("yt_dlp")
import yt_dlp
class LocalFixture(yt_dlp.YoutubeDL):
    def download(self, urls):
        assert urls == ["https://www.youtube.com/watch?v=abcdefghijk"]
        assert self.cookiejar.get_cookie_header(urls[0]) == "sample={SAMPLE}"
        assert not self.cookiejar.get_cookie_header("http://www.youtube.com/")
        assert not self.cookiejar.get_cookie_header("https://example.org/")
        return super().download(["http://127.0.0.1:{port}/offline.mp4"])
yt_dlp.YoutubeDL = LocalFixture
"""
    with zipfile.ZipFile(tools / "yt-dlp", "w") as archive:
        archive.writestr("yt_dlp.py", fixture)
    profile = root / "profile"
    profile.mkdir()
    for step in ["import", "reopen"]:
        subprocess.run([sys.executable, __file__, step, str(profile)], check=True, timeout=35)
        encrypted = profile / "credentials/youtube.dpapi"
        assert encrypted.is_file() == (step == "import")
        for file in profile.rglob("*"):
            if file.is_file():
                assert SAMPLE.encode() not in file.read_bytes()


def gated_video(root):
    media = Path(os.environ["TD_VIDEO"]).read_bytes()
    seen = []
    work = root / "media"
    work.mkdir()

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            expected = {"/offline.mp4": None, "/fixture.mp4": "demo=" + SAMPLE}
            allowed = self.path in expected and self.headers.get("Cookie") == expected[self.path]
            seen.append((self.path, allowed))
            if not allowed:
                self.send_error(403)
                return
            self.send_response(200)
            self.send_header("Content-Type", "video/mp4")
            self.send_header("Content-Length", str(len(media)))
            self.end_headers()
            self.wfile.write(media)

        def log_message(self, *args):
            pass

    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            check_restart(root, server.server_port)
            url = f"http://127.0.0.1:{server.server_port}/fixture.mp4"
            args = [
                str(TOOLS / "python/python.exe"), "-I", "-B", "-X", "utf8", "-c",
                (ROOT / "windows/cookie-media.py").read_text(encoding="utf-8"), str(TOOLS / "yt-dlp"),
                "--no-plugin-dirs", "--no-remote-components", "--ignore-config", "--no-cache-dir",
                "--no-playlist", "--proxy", "", "--ffmpeg-location", str(TOOLS),
                "--no-simulate", "--no-mtime", "--no-colors", "--newline", "--progress",
                "--print", "before_dl:TD_TITLE %(title)s", "--progress-template",
                "download:TD_PROGRESS %(progress.downloaded_bytes)s %(progress.total_bytes)s",
                "-o", "output.%(ext)s", "--", url,
            ]
            # Only the synthetic loopback fixture uses HTTP. Production jars
            # generated by Rust force HTTPS and the requested site's domain.
            jar = ("# Netscape HTTP Cookie File\n"
                   f"127.0.0.1\tFALSE\t/\tFALSE\t0\tdemo\t{SAMPLE}\n"
                   ".example.org\tTRUE\t/\tFALSE\t0\tother\tunrelated\n")
            result = subprocess.run(args, input=jar.encode(), cwd=work, capture_output=True, timeout=40)
            assert SAMPLE not in " ".join(args)
            assert SAMPLE.encode() not in result.stdout + result.stderr
            assert result.returncode == 0 and all(ok for _, ok in seen), "Authenticated media fixture failed"
            assert {path for path, _ in seen} == {"/fixture.mp4", "/offline.mp4"}
            assert b"TD_TITLE " in result.stdout and b"TD_PROGRESS " in result.stdout + result.stderr
            assert list(work.iterdir()) == [work / "output.mp4"]
            assert (work / "output.mp4").read_bytes() == media
        finally:
            server.shutdown()


def main():
    with tempfile.TemporaryDirectory(dir=ROOT / ".local") as path:
        gated_video(Path(path))
    print("Cookie import, fresh-process DPAPI reopening, removal and gated in-memory media download passed.")


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] in ("import", "reopen"):
        engine_step(Path(sys.argv[2]), sys.argv[1])
    else:
        main()
