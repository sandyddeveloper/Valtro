import Social
import UIKit
import UniformTypeIdentifiers

final class ShareViewController: UIViewController {
    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        guard let inv = PerchWire.loadInvite(), let sec = inv.secret,
              let item = extensionContext?.inputItems.first as? NSExtensionItem,
              let provider = item.attachments?.first else {
            extensionContext?.completeRequest(returningItems: nil)
            return
        }
        let typeId = UTType.item.identifier
        provider.loadFileRepresentation(forTypeIdentifier: typeId) { url, _ in
            guard let url, let data = try? Data(contentsOf: url) else {
                DispatchQueue.main.async { self.extensionContext?.completeRequest(returningItems: nil) }
                return
            }
            PerchLanClient.pushBytesToPc(invite: inv, secret: sec, name: url.lastPathComponent, bytes: data) { _ in
                DispatchQueue.main.async { self.extensionContext?.completeRequest(returningItems: nil) }
            }
        }
    }
}
