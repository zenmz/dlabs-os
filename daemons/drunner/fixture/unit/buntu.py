"""Fixture unit: serves /healthz then STOPS answering without dying.

It imitates a daemon that deadlocks or exhausts its pool: the PID stays, so only the
health check can find it.

BUNTU_PULIH_DETIK > 0 turns it into the second case: stuck TEMPORARILY, then serving
again forever. That is the shape of a machine that has just woken from sleep, or of a
daemon that lost the race to bind its port after a restart — and such a unit must NOT
be killed.
"""
import os
import socket
import sys
import time

PORT = int(os.environ.get("BUNTU_PORT", "3095"))
SEHAT_DETIK = float(os.environ.get("BUNTU_SEHAT_DETIK", "5"))
PULIH_DETIK = float(os.environ.get("BUNTU_PULIH_DETIK", "0"))

def buka():
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(("127.0.0.1", PORT))
    s.listen(8)
    s.settimeout(0.2)
    return s


def layani(s, sampai):
    while sampai is None or time.time() < sampai:
        try:
            c, _ = s.accept()
        except socket.timeout:
            continue
        try:
            c.recv(4096)
            c.sendall(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
        except OSError:
            pass
        finally:
            c.close()


srv = buka()
print(f"buntu: serving on {PORT}, will stop answering after {SEHAT_DETIK}s", flush=True)
layani(srv, time.time() + SEHAT_DETIK)

# Listener ditutup, proses TIDAK. Dari luar: PID hidup, port menolak koneksi.
srv.close()
print("buntu: berhenti menjawab, proses tetap hidup", flush=True)

if PULIH_DETIK <= 0:
    while True:
        time.sleep(3600)

time.sleep(PULIH_DETIK)
srv = buka()
print(f"buntu: melayani lagi sesudah {PULIH_DETIK}s buntu", flush=True)
layani(srv, None)
