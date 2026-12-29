"""Run the bundled media library with a site-scoped, in-memory cookie jar."""
import io
import sys

# Started in isolated mode. Only the verified yt-dlp zip and the private
# Python distribution are on the import path. No files from the download dir.
sys.path.insert(0, sys.argv.pop(1))
import yt_dlp

options = yt_dlp.parse_options(sys.argv[1:])
jar = io.StringIO(sys.stdin.buffer.read().decode("utf-8"))
try:
    options.ydl_opts["cookiefile"] = jar
    with yt_dlp.YoutubeDL(options.ydl_opts) as client:
        if not len(client.cookiejar):
            sys.stderr.write("Cookie file is empty or expired\n")
            sys.exit(1)
        sys.exit(client.download(options.urls))
finally:
    jar.close()
