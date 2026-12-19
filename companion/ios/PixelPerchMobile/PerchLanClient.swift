import Foundation
import Network
import UIKit

@MainActor
final class PerchLanClient: ObservableObject {
    @Published var connected = false
    @Published var statusText = "Not paired yet"

    private var conn: NWConnection?
    private var fileListener: NWListener?
    private var filePort: UInt16 = 41822

    func start() {
        UIDevice.current.isBatteryMonitoringEnabled = true
        startFileReceiver()
        if let inv = PerchWire.loadInvite() {
            connect(invite: inv, freshPair: false)
        }
    }

    func pair(rawUri: String) {
        guard let inv = PairInvite.parse(rawUri) else {
            statusText = "Invalid pairing link"
            return
        }
        PerchWire.saveInvite(inv)
        connect(invite: inv, freshPair: true)
    }

    private func connect(invite: PairInvite, freshPair: Bool) {
        conn?.cancel()
        statusText = "Connecting to \(invite.pcName)..."
        let endpoint = NWEndpoint.hostPort(host: NWEndpoint.Host(invite.ip), port: NWEndpoint.Port(rawValue: invite.ctrlPort)!)
        let c = NWConnection(to: endpoint, using: .tcp)
        c.stateUpdateHandler = { [weak self] st in
            Task { @MainActor in
                switch st {
                case .ready:
                    self?.performHandshake(c, invite: invite, freshPair: freshPair)
                case .failed(let err):
                    self?.connected = false
                    self?.statusText = "Disconnected: \(err.localizedDescription)"
                default: break
                }
            }
        }
        c.start(queue: .global(qos: .userInitiated))
        conn = c
    }

    private func performHandshake(_ c: NWConnection, invite: PairInvite, freshPair: Bool) {
        guard let sec = invite.secret else { return }
        let msgType = freshPair ? "pair_request" : "hello"
        guard let body = try? PerchWire.handshakePayload(type: msgType, deviceId: PerchWire.deviceId(), name: UIDevice.current.name, filePort: filePort, secret: sec) else { return }
        sendFrame(c, kind: 0x00, payload: body)
        readFrame(c) { [weak self] kind, _ in
            guard kind == 0x00 else { return }
            Task { @MainActor in
                self?.connected = true
                self?.statusText = "Connected to \(invite.pcName)"
                self?.sendTelemetry(c, secret: sec)
                self?.listenEncrypted(c, secret: sec)
            }
        }
    }

    private func listenEncrypted(_ c: NWConnection, secret: Data) {
        readFrame(c) { [weak self] kind, payload in
            if kind == 0x01, let plain = try? PerchCrypto.open(key: secret, frame: payload),
               let obj = try? JSONSerialization.jsonObject(with: plain) as? [String: Any] {
                Task { @MainActor in self?.handleCommand(obj, c: c, secret: secret) }
            }
            self?.listenEncrypted(c, secret: secret)
        }
    }

    private func handleCommand(_ msg: [String: Any], c: NWConnection, secret: Data) {
        switch msg["type"] as? String {
        case "open_url":
            if let raw = msg["url"] as? String, let url = URL(string: raw) { UIApplication.shared.open(url) }
        case "dial":
            if let num = msg["number"] as? String, let url = URL(string: "tel:\(num)") { UIApplication.shared.open(url) }
        case "clipboard_push":
            if let text = msg["text"] as? String { UIPasteboard.general.string = text }
        case "browse_req":
            let docs = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first
            let items: [[String: Any]] = (try? docs.map { try FileManager.default.contentsOfDirectory(at: $0, includingPropertiesForKeys: [.fileSizeKey]) } ?? [])?
                .map { u in
                    let sz = (try? u.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0
                    return ["id": u.path, "name": u.lastPathComponent, "size": sz, "is_dir": false, "mime": "*/*", "modified_ms": 0]
                } ?? []
            if let json = try? JSONSerialization.data(withJSONObject: ["type": "browse_resp", "scope": msg["scope"] ?? "recent", "entries": items]),
               let sealed = try? PerchCrypto.seal(key: secret, plaintext: json) {
                sendFrame(c, kind: 0x01, payload: sealed)
            }
        default: break
        }
    }

    func sendFileUrl(_ url: URL) {
        guard let inv = PerchWire.loadInvite(), let sec = inv.secret else { return }
        let okScope = url.startAccessingSecurityScopedResource()
        defer { if okScope { url.stopAccessingSecurityScopedResource() } }
        guard let data = try? Data(contentsOf: url) else { return }
        Self.pushBytesToPc(invite: inv, secret: sec, name: url.lastPathComponent, bytes: data) { ok in
            Task { @MainActor in self.statusText = ok ? "Sent \(url.lastPathComponent) to PC Shelf" : "Transfer failed" }
        }
    }

    static func pushBytesToPc(invite: PairInvite, secret: Data, name: String, bytes: Data, done: @escaping (Bool) -> Void) {
        let hdr: [String: Any] = [
            "mode": "push", "device_id": PerchWire.deviceId(), "remote_id": "",
            "name": name, "size": bytes.count, "sha256_hex": PerchCrypto.sha256Hex(bytes),
            "token": PerchCrypto.transferToken(secret: secret, mode: "push", name: name, size: UInt64(bytes.count)),
            "auto_open": false,
        ]
        guard var payload = try? JSONSerialization.data(withJSONObject: hdr) else { done(false); return }
        payload.append(0x0A)
        payload.append(bytes)
        let ep = NWEndpoint.hostPort(host: NWEndpoint.Host(invite.ip), port: NWEndpoint.Port(rawValue: invite.filePort)!)
        let c = NWConnection(to: ep, using: .tcp)
        c.stateUpdateHandler = { st in
            if case .ready = st {
                c.send(content: payload, completion: .contentProcessed { err in done(err == nil); c.cancel() })
            }
        }
        c.start(queue: .global(qos: .userInitiated))
    }

    private func sendTelemetry(_ c: NWConnection, secret: Data) {
        let pct = max(0, Int((UIDevice.current.batteryLevel * 100).rounded()))
        let obj: [String: Any] = ["type": "telemetry", "battery": pct, "charging": UIDevice.current.batteryState == .charging, "wifi_name": "Wi-Fi", "rssi_dbm": -50, "dnd": false, "media_title": "", "media_playing": false]
        if let json = try? JSONSerialization.data(withJSONObject: obj), let sealed = try? PerchCrypto.seal(key: secret, plaintext: json) {
            sendFrame(c, kind: 0x01, payload: sealed)
        }
    }

    private func startFileReceiver() {
        let l = try? NWListener(using: .tcp)
        l?.newConnectionHandler = { incoming in
            incoming.start(queue: .global(qos: .utility))
            incoming.receive(minimumIncompleteLength: 1, maximumLength: 65536) { data, _, _, _ in
                guard let data, let nl = data.firstIndex(of: 0x0A),
                      let hdr = try? JSONSerialization.jsonObject(with: data.prefix(upTo: nl)) as? [String: Any],
                      let name = hdr["name"] as? String else { return }
                let body = data.suffix(from: nl + 1)
                if let docs = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first {
                    try? body.write(to: docs.appendingPathComponent(name))
                    incoming.send(content: Data("OK\n".utf8), completion: .contentProcessed { _ in incoming.cancel() })
                }
            }
        }
        l?.stateUpdateHandler = { [weak self] st in
            if case .ready = st, let p = l?.port?.rawValue { Task { @MainActor in self?.filePort = p } }
        }
        l?.start(queue: .global(qos: .utility))
        fileListener = l
    }

    private func sendFrame(_ c: NWConnection, kind: UInt8, payload: Data) {
        var out = Data([kind])
        var len = UInt32(payload.count).bigEndian
        out.append(Data(bytes: &len, count: 4))
        out.append(payload)
        c.send(content: out, completion: .contentProcessed { _ in })
    }

    private func readFrame(_ c: NWConnection, onDone: @escaping (UInt8, Data) -> Void) {
        c.receive(minimumIncompleteLength: 5, maximumLength: 5) { head, _, _, err in
            guard err == nil, let head, head.count == 5 else { return }
            let kind = head[0]
            let len = Int(UInt32(bigEndian: head.dropFirst().withUnsafeBytes { $0.load(as: UInt32.self) }))
            c.receive(minimumIncompleteLength: len, maximumLength: len) { body, _, _, bErr in
                guard bErr == nil, let body else { return }
                onDone(kind, body)
            }
        }
    }
}
