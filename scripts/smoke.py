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
    # Exercise real settings/queue integration without controlling a browser.
    status = profile / "chrome-sites.json"
    status.write_text(json.dumps({"youtube": True, "xiaohongshu": False}), encoding="utf-8")
    export = profile / "synthetic.txt"
    export.write_text(".youtube.com\tTRUE\t/\tTRUE\t0\tdemo\tFIXTURE_ONLY\n", encoding="utf-8")
    # Small enough to be ignored by WebResourceResponseReceived, so seeing
    # this image verifies that the DOM scanner handled an extensionless URL.
    poster = b'<svg xmlns="http://www.w3.org/2000/svg" width="320" height="320"><circle cx="120" cy="120" r="100"/></svg>'
    routes = {
        "/fixture.mp4": ("video/mp4", data),
        "/page": ("text/html", b'<!doctype html><video src="/fixture.mp4" controls></video><img src="/poster">'),
        "/poster": ("image/svg+xml", poster),
        "/poster2": ("image/svg+xml", poster),
    }

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path not in routes:
                self.send_error(404)
                return
            mime, payload = routes[self.path]
            self.send_response(200)
            self.send_header("Content-Type", mime)
            self.send_header("Content-Length", str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)

    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            url = f"http://127.0.0.1:{server.server_port}/fixture.mp4"
            print(f"Test profile and screenshots: {profile}")
            subprocess.run(
                [str(cache / "preview-bin" / "Preview.exe")],
                env=dict(os.environ, TD_PREVIEW_DIR=str(profile), TD_TEST_URL=url, TD_CONNECTION_TEST="1"),
                timeout=60,
                check=True,
            )
        finally:
            server.shutdown()

    error = profile / "failure.txt"
    if error.exists():
        raise AssertionError(error.read_text(encoding="utf-8-sig"))
    result = json.loads((profile / "check.json").read_text(encoding="utf-8-sig"))
    signs = json.loads((profile / "indicators.json").read_text(encoding="utf-8-sig"))
    assert signs == {"youtube": "已启用", "xiaohongshu": "未连接", "hint": "管理连接"}, signs
    assert json.loads(status.read_text()) == {"youtube": False, "xiaohongshu": False}
    assert export.is_file() and not list((profile / "credentials").iterdir())
    assert b"FIXTURE_ONLY" not in (profile / "queue.json").read_bytes()
    assert result["count"] == 3 and {"图片", "视频"} <= set(result["found"]), result
    assert result["heading"] == "全部任务", result
    assert result["scroll"] <= result["width"], result
    assert (profile / "Downloads" / "fixture.mp4").read_bytes() == data
    for name in ("one.svg", "two.svg"):
        assert (profile / "Downloads" / name).read_bytes() == poster
    print("Windows capture, download, album, cookie import/removal, Chrome controls and compact layout passed.")


if __name__ == "__main__":
    main()
