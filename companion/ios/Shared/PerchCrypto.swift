import CryptoKit
import Foundation
import Security

/// Matches PixelPerch Windows CNG AES-256-GCM framing & HMAC-SHA256 tokens (`AAD = "PERCH1"`).
enum PerchCrypto {
    static let aad = Data("PERCH1".utf8)

    static func hmacSha256(key: Data, message: String) -> Data {
        let sym = SymmetricKey(data: key)
        let mac = HMAC<SHA256>.authenticationCode(for: Data(message.utf8), using: sym)
        return Data(mac)
    }

    static func sha256Hex(_ data: Data) -> String {
        hex(Data(SHA256.hash(data: data)))
    }

    static func seal(key: Data, plaintext: Data) throws -> Data {
        let sym = SymmetricKey(data: key)
        let nonce = AES.GCM.Nonce()
        let sealed = try AES.GCM.seal(plaintext, using: sym, nonce: nonce, authenticating: aad)
        return Data(nonce) + sealed.ciphertext + sealed.tag
    }

    static func open(key: Data, frame: Data) throws -> Data {
        guard frame.count > 28 else { throw NSError(domain: "PerchCrypto", code: -1) }
        let sym = SymmetricKey(data: key)
        let nonce = try AES.GCM.Nonce(data: frame.prefix(12))
        let ctAndTag = frame.dropFirst(12)
        let ct = ctAndTag.dropLast(16)
        let tag = ctAndTag.suffix(16)
        let box = try AES.GCM.SealedBox(nonce: nonce, ciphertext: ct, tag: tag)
        return try AES.GCM.open(box, using: sym, authenticating: aad)
    }

    static func transferToken(secret: Data, mode: String, name: String, size: UInt64) -> String {
        hex(hmacSha256(key: secret, message: "XFER:\(mode):\(name):\(size)"))
    }

    static func hex(_ data: Data) -> String {
        data.map { String(format: "%02x", $0) }.joined()
    }

    static func fromHex(_ hex: String) -> Data? {
        let s = hex.trimmingCharacters(in: .whitespacesAndNewlines)
        guard s.count % 2 == 0 else { return nil }
        var out = Data(capacity: s.count / 2)
        var idx = s.startIndex
        while idx < s.endIndex {
            let next = s.index(idx, offsetBy: 2)
            guard let byte = UInt8(s[idx..<next], radix: 16) else { return nil }
            out.append(byte)
            idx = next
        }
        return out
    }
}
