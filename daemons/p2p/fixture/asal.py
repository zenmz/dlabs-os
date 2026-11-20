#!/usr/bin/env python3
"""Origin server for stream-proof; each route exercises one tunnel property.

  /halo    short reply                       → bytes cross at all
  /aliran  10 paced lines, then close        → return path stays open after the request ends
  /besar   5 MB deterministic pseudo-random  → buffered copying shifts no byte
"""
import hashlib
import sys
import time
from http.server import BaseHTTPRequestHandler, HTTPServer

BESAR = bytes((i * 37 + 11) % 256 for i in range(1024)) * 5120  # 5 MiB


class Tangan(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *a):
        pass

    def do_GET(self):
        if self.path == "/halo":
            body = b"hello from the destination side\n"
            self.send_response(200)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        elif self.path == "/aliran":
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.send_header("Cache-Control", "no-cache")
            self.end_headers()
            for i in range(10):
                self.wfile.write(f"data: {i}\n\n".encode())
                self.wfile.flush()
                time.sleep(0.3)
            self.close_connection = True
        elif self.path == "/besar":
            self.send_response(200)
            self.send_header("Content-Length", str(len(BESAR)))
            self.end_headers()
            self.wfile.write(BESAR)
        else:
            self.send_response(404)
            self.send_header("Content-Length", "0")
            self.end_headers()


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--md5-besar":
        print(hashlib.md5(BESAR).hexdigest())
        sys.exit(0)
    port = int(sys.argv[1])
    HTTPServer(("127.0.0.1", port), Tangan).serve_forever()
