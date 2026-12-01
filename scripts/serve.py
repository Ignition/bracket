#!/usr/bin/env python3
"""Serve Bracket's ./web for local testing.

Not a production host. Two things it gets right that a bare
`python3 -m http.server` does not: `.wasm` is served as `application/wasm`,
without which browsers refuse the streaming compile, and the response carries
the same Content-Security-Policy the page declares, so a CSP mistake shows up
here rather than only once the app is hosted for real.
"""

import argparse
import functools
import http.server
import mimetypes
import pathlib
import socketserver

CSP = (
    "default-src 'none'; "
    "script-src 'self' 'wasm-unsafe-eval'; "
    "style-src 'self'; "
    "connect-src 'self'; "
    "img-src 'self'; "
    "font-src 'none'; "
    "base-uri 'none'; "
    "form-action 'none'"
)


class Handler(http.server.SimpleHTTPRequestHandler):
    def end_headers(self):
        self.send_header("Content-Security-Policy", CSP)
        # Payloads live in the fragment, which is never sent anywhere, but a
        # referrer would still tell a third party that someone opened this.
        self.send_header("Referrer-Policy", "no-referrer")
        self.send_header("X-Content-Type-Options", "nosniff")
        # Never cache. This server exists to look at changes, and a stale
        # script read as the current one wastes far more time than the
        # re-fetch costs.
        self.send_header("Cache-Control", "no-store, max-age=0")
        super().end_headers()

    def log_message(self, fmt, *args):
        print(f"  {self.address_string()} {fmt % args}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, default=8787)
    parser.add_argument(
        "--root",
        type=pathlib.Path,
        default=pathlib.Path(__file__).resolve().parent.parent / "web",
    )
    args = parser.parse_args()

    mimetypes.add_type("application/wasm", ".wasm")

    if not (args.root / "pkg" / "bracket_wasm.js").exists():
        raise SystemExit(
            f"{args.root}/pkg is missing. Build it first:\n"
            "  wasm-pack build crates/wasm --target web --out-dir ../../web/pkg --release"
        )

    handler = functools.partial(Handler, directory=str(args.root))
    socketserver.TCPServer.allow_reuse_address = True
    with socketserver.TCPServer(("127.0.0.1", args.port), handler) as server:
        print(f"Bracket on http://127.0.0.1:{args.port}/  (ctrl-c to stop)")
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            print("\nstopped")


if __name__ == "__main__":
    main()
