# `stream` Pipe — Guarded Byte Tunnel

Bytes between loopback addresses on two machines through p2pd, for panels supervising a remote daemon. Routes: [`10-transport-api.md`](10-transport-api.md).

p2pd A opens a **loopback TCP listener**; each connection becomes one ALPN stream to peer B, which connects it to a **loopback address**. Bytes cross as-is: no interpretation, retry, or queue (consumers reconnect themselves).

```
127.0.0.1:13033 ──► p2pd A ══ STREAM_ALPN ══► p2pd B ──► 127.0.0.1:3033
```

Config is `streams.json` in the runtime dir, loaded **at boot** (not `config.json`, which Laravel rewrites with a fixed key list):

```json
{"expose": [{"nama": "panel", "addr": "127.0.0.1:3033", "peers": ["<pubkey>"], "max_koneksi": 32}]}
{"forward": [{"nama": "panel", "peer": "<destination pubkey>", "listen": "127.0.0.1:13033"}]}
```

`GET /streams` reports active entries (bytes, connections), entries **rejected at load** with reasons, and the last 16 refusals. "File absent" is normal; "present but unparsable" is reported.

## Guards (destination side, fail-closed)

| Guard | Form |
|---|---|
| Loopback only | non-loopback `addr`/`listen` rejected at load |
| Registered names only | unknown name rejected; no fall-through |
| Named peers only | empty `peers` = zero peers |
| Connection ceiling | per entry, default 32, incremented before checking |

The contact gate accompanying `peers` is not an independent layer (mDNS makes LAN neighbors known contacts); it only makes removing a contact remove the tunnel. The `peers` list carries the load.

## Two binaries

The pipe lives in crate `daemons/p2p/terowongan/`, shared by `p2pd` and `terowongand` (remote DMigrasi runner, [`19-runner-jauh.md`](../../../../plugins/DMigrasi/docs/19-runner-jauh.md)). `lapisan` in `GET /streams` reports the guards: `p2pd` = `["peers","kontak"]`, `terowongand` = `["peers"]` (no contact directory).

Proofs: `daemons/p2p/fixture/stream-proof.sh` and `terowongan-proof.sh` (same assertions over `terowongand`, plus `lapisan` must differ). NAT/relay and the contact gate are not covered there.
