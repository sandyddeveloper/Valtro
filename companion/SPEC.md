# PixelPerch Companion Protocol Specification (v1)

Applies identically to **Android** (`companion/android/`) and **iOS** (`companion/ios/`) talking over the same Wi-Fi LAN with Windows **PixelPerch** (`src/phone/`).

## Ports & Transports

1. **UDP Discovery (`41820`)**
   - Mobile sends UTF-8 `PERCH_DISCOVER_V1` to `255.255.255.255:41820`.
   - Windows responds with JSON `DiscoveryBeacon`:
     `{ proto: 1, pc_id, pc_name, ip, ctrl_port, file_port, pairing }`.

2. **QR Pairing Payload**
   - Native QR matrix in PixelPerch encodes:
     `perch://pair?v=1&ip=<ipv4>&p=<ctrl_port>&fp=<file_port>&id=<pc_id>&n=<pc_name>&s=<64_hex_secret>`

3. **Encrypted Control Socket (`TCP 41821`)**
   - Framing: `[u8 type][u32 BE len][payload]`
   - `0x00` (`FRAME_HANDSHAKE`):
     - First time pairing: `PairRequest` (`proof_hex = HMAC_SHA256(secret, "PAIR:" + device_id)`), Windows replies `PairAccept { pc_id, pc_name, pin, proof_hex }`.
     - Reconnect: `Hello` (`proof_hex = HMAC_SHA256(secret, "HELLO:" + device_id + ":" + nonce_hex)`), Windows replies `HelloAck`.
   - `0x01` (`FRAME_ENCRYPTED`, all subsequent traffic):
     - Payload = `[12B nonce][AES-256-GCM(secret, nonce, UTF8_JSON, AAD="PERCH1") || 16B tag]`.

4. **Token-Authenticated Chunked File Stream (`TCP 41822`)**
   - Header line terminated by `\n`: JSON `TransferHeader`:
     `{ mode: "push" | "pull", device_id, remote_id, name, size, sha256_hex, token, auto_open }`
   - Token formula: `hex(HMAC_SHA256(secret, "XFER:" + mode + ":" + name + ":" + size))`
   - Raw bytes (`size` bytes) follow immediately after `\n`. Receiver verifies SHA-256 (when supplied) and responds `OK\n` on `push`.

5. **Hybrid Call Voice Audio**
   - Control signaling (caller ID, dial, answer/decline) travels over encrypted Wi-Fi.
   - Bidirectional call audio routes over standard OS **Bluetooth Hands-Free Profile (HFP)** paired with Windows.
