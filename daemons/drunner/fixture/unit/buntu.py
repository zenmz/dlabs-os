"""Unit fixture: melayani /healthz lalu BERHENTI menjawab tanpa mati.

Yang ditirukan di sini adalah daemon yang deadlock atau kehabisan pool: PID-nya
tetap ada, jadi satu-satunya yang bisa menemukannya adalah health check.

BUNTU_PULIH_DETIK > 0 mengubahnya jadi kasus kedua: buntu SEMENTARA, lalu
melayani lagi selamanya. Itulah bentuk yang diambil mesin yang baru bangun tidur
dan daemon yang menyalip bind port sesudah restart — dan unit seperti ini TIDAK
boleh dibunuh.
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
print(f"buntu: melayani di {PORT}, akan berhenti menjawab setelah {SEHAT_DETIK}s", flush=True)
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
