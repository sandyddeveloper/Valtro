import Foundation

struct PairInvite: Codable {
    let pcId: String
    let pcName: String
    let ip: String
    let ctrlPort: UInt16
    let filePort: UInt16
    let secretHex: String

    var secret: Data? { PerchCrypto.fromHex(secretHex) }

    static func parse(_ raw: String) -> PairInvite? {
        guard let comps = URLComponents(string: raw.trimmingCharacters(in: .whitespacesAndNewlines)),
              comps.scheme == "perch", comps.host == "pair",
              let q = comps.queryItems else { return nil }
        func val(_ k: String) -> String? { q.first(where: { $0.name == k })?.value }
        guard let ip = val("ip"),
              let port = val("p").flatMap(UInt16.init),
              let id = val("id"),
              let sec = val("s"), PerchCrypto.fromHex(sec)?.count == 32 else { return nil }
        let fp = val("fp").flatMap(UInt16.init) ?? 41822
        return PairInvite(pcId: id, pcName: val("n") ?? "Windows PC", ip: ip, ctrlPort: port, filePort: fp, secretHex: sec)
    }
}

enum PerchWire {
    static let appGroup = "group.com.pixelperch.mobile"

    static func loadInvite() -> PairInvite? {
        let suite = UserDefaults(suiteName: appGroup) ?? UserDefaults.standard
        guard let data = suite.data(forKey: "pair_invite") else { return nil }
        return try? JSONDecoder().decode(PairInvite.self, from: data)
    }

    static func saveInvite(_ inv: PairInvite) {
        let suite = UserDefaults(suiteName: appGroup) ?? UserDefaults.standard
        if let data = try? JSONEncoder().encode(inv) {
            suite.set(data, forKey: "pair_invite")
        }
    }

    static func deviceId() -> String {
        let suite = UserDefaults(suiteName: appGroup) ?? UserDefaults.standard
        if let existing = suite.string(forKey: "device_id") { return existing }
        let fresh = "ios-" + UUID().uuidString.prefix(8).lowercased()
        suite.set(fresh, forKey: "device_id")
        return fresh
    }

    static func handshakePayload(type: String, deviceId: String, name: String, filePort: UInt16, secret: Data) throws -> Data {
        var dict: [String: Any] = [
            "type": type,
            "device_id": deviceId,
            "device_name": name,
            "os": "ios",
            "file_port": Int(filePort),
            "caps": [
                "notifications": false,
                "inline_reply": false,
                "file_share": true,
                "file_browse": true,
                "call_ctrl": false,
                "media_ctrl": false,
                "screen_mirror": false,
            ],
        ]
        if type == "pair_request" {
            dict["proof_hex"] = PerchCrypto.hex(PerchCrypto.hmacSha256(key: secret, message: "PAIR:\(deviceId)"))
        } else {
            let nonce = PerchCrypto.hex(Data((0..<16).map { _ in UInt8.random(in: 0...255) }))
            dict["nonce_hex"] = nonce
            dict["proof_hex"] = PerchCrypto.hex(PerchCrypto.hmacSha256(key: secret, message: "HELLO:\(deviceId):\(nonce)"))
        }
        return try JSONSerialization.data(withJSONObject: dict)
    }
}
