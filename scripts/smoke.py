"""Check the Windows host in a disposable profile against a loopback fixture."""

import json
import os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import subprocess
import tempfile
import threading


def main():
    cache = Path(__file__).resolve().parents[1] / ".local"
    data = Path(os.environ["TD_VIDEO"]).read_bytes()
    profile = Path(tempfile.mkdtemp(prefix="smoke-", dir=cache))

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path != "/fixture.mp4":
                self.send_error(404)
                return
            self.send_response(200)
            self.send_header("Content-Type", "video/mp4")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            url = f"http://127.0.0.1:{server.server_port}/fixture.mp4"
            print(f"Test profile and screenshots: {profile}")
            subprocess.run(
                [str(cache / "preview-bin" / "Preview.exe")],
                env=dict(os.environ, TD_PREVIEW_DIR=str(profile), TD_TEST_URL=url),
                timeout=60,
                check=True,
            )
        finally:
            server.shutdown()

    error = profile / "failure.txt"
    if error.exists():
        raise AssertionError(error.read_text(encoding="utf-8-sig"))
    result = json.loads((profile / "check.json").read_text(encoding="utf-8-sig"))
    assert result["count"] == 1 and result["found"] >= 1, result
    assert result["heading"] == "全部任务", result
    assert result["scroll"] <= result["width"], result
    assert (profile / "Downloads" / "fixture.mp4").read_bytes() == data
    print("Windows capture, download and compact layout passed.")


if __name__ == "__main__":
    main()
