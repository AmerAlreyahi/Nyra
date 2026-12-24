#!/usr/bin/env python3
"""Fills the throwaway Immich of compose.yml with made-up photos and films (ffmpeg's test pictures), two
albums and some favourites, and writes an API key for the tests: seed.py <folder> [photos] [url]
<folder> gets the media and `key.txt` (keep it out of the repository)."""
import datetime as dt
import json
import pathlib
import subprocess
import sys
import urllib.error
import urllib.request
import uuid
from concurrent.futures import ThreadPoolExecutor

OUT = pathlib.Path(sys.argv[1])
PHOTOS = int(sys.argv[2]) if len(sys.argv) > 2 else 60
URL = (sys.argv[3] if len(sys.argv) > 3 else "http://127.0.0.1:2283") + "/api"
WHO = {"email": "test@nyra.test", "password": "nyra-test-server"}
SOURCES = ["mandelbrot", "gradients=seed={n}", "cellauto=rule=110:seed={n}", "life=seed={n}", "testsrc2"]
SIZES = [(1600, 1067), (1067, 1600), (1600, 900), (1200, 1200), (2400, 1000)]


def call(method, path, body=None, token=None, raw=None, kind="application/json"):
    head = {"Accept": "application/json"}
    if token:
        head["Authorization"] = f"Bearer {token}"
    data = raw if raw is not None else (json.dumps(body).encode() if body is not None else None)
    if data is not None:
        head["Content-Type"] = kind
    request = urllib.request.Request(URL + path, data, head, method=method)
    with urllib.request.urlopen(request, timeout=60) as answer:
        text = answer.read()
        return json.loads(text) if text else None


def make(n):
    """Photo or (every tenth) film number n, taken n * 1.7 days ago."""
    film, (w, h) = n % 10 == 9, SIZES[n % len(SIZES)]
    path = OUT / (f"clip-{n:05}.mp4" if film else f"photo-{n:05}.jpg")
    when = dt.datetime(2026, 12, 20, 12) - dt.timedelta(days=n * 1.7)
    if not path.exists():
        source = SOURCES[n % len(SOURCES)].format(n=n + 1)
        size = f"{'=' if '=' not in source else ':'}s={'640x360' if film else f'{w}x{h}'}"
        more = (
            ["-f", "lavfi", "-i", "sine=f=330:d=4", "-t", "4", "-pix_fmt", "yuv420p", "-shortest"]
            if film
            else ["-ss", f"{(n % 7) * 0.2:.1f}", "-frames:v", "1", "-q:v", "3"]
        )
        subprocess.run(
            ["ffmpeg", "-v", "error", "-y", "-f", "lavfi", "-i", source + size, *more, str(path)],
            check=True,
        )
    return path, when, film


def upload(token, item):
    path, when, _ = item
    line, parts = uuid.uuid4().hex, []
    stamp = when.strftime("%Y-%m-%dT%H:%M:%S.000Z")
    fields = {"fileCreatedAt": stamp, "fileModifiedAt": stamp, "deviceAssetId": path.name, "deviceId": "seed"}
    for name, value in fields.items():
        parts.append(f'--{line}\r\nContent-Disposition: form-data; name="{name}"\r\n\r\n{value}\r\n'.encode())
    parts.append(
        f'--{line}\r\nContent-Disposition: form-data; name="assetData"; filename="{path.name}"\r\n'
        "Content-Type: application/octet-stream\r\n\r\n".encode() + path.read_bytes() + b"\r\n"
    )
    parts.append(f"--{line}--\r\n".encode())
    return call("POST", "/assets", token=token, raw=b"".join(parts), kind=f"multipart/form-data; boundary={line}")["id"]


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    try:
        call("POST", "/auth/admin-sign-up", {**WHO, "name": "Test"})
    except urllib.error.HTTPError as e:
        if e.code != 400:  # (there is an admin already)
            raise
    token = call("POST", "/auth/login", WHO)["accessToken"]
    with ThreadPoolExecutor(8) as pool:
        items = list(pool.map(make, range(PHOTOS)))
        ids = list(pool.map(lambda i: upload(token, i), items))
    if not call("GET", "/albums", token=token):
        call("POST", "/albums", {"albumName": "Coast walk", "assetIds": ids[:12]}, token)
        call("POST", "/albums", {"albumName": "رحلة البحر", "assetIds": ids[12:20]}, token)
    try:
        call("PATCH", "/assets", {"ids": ids[::9], "isFavorite": True}, token)
    except urllib.error.HTTPError:  # (before v4)
        call("PUT", "/assets", {"ids": ids[::9], "isFavorite": True}, token)
    key = call("POST", "/api-keys", {"name": "nyra-test", "permissions": ["all"]}, token)
    (OUT / "key.txt").write_text(key["secret"])
    print(len(ids), "items;", call("GET", "/server/version"))


main()
