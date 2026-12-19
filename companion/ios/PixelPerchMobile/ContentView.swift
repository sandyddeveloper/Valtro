import SwiftUI
import UniformTypeIdentifiers

@main
struct PixelPerchMobileApp: App {
    @StateObject private var client = PerchLanClient()

    var body: some Scene {
        WindowGroup {
            ContentView(client: client)
                .onAppear { client.start() }
                .onOpenURL { url in
                    if url.scheme == "perch" { client.pair(rawUri: url.absoluteString) }
                }
        }
    }
}

struct ContentView: View {
    @ObservedObject var client: PerchLanClient
    @State private var pairUri = ""
    @State private var showPicker = false

    var body: some View {
        NavigationStack {
            Form {
                Section("Connection") {
                    Label(client.statusText, systemImage: client.connected ? "wifi.circle.fill" : "iphone.radiowaves.left.and.right")
                        .foregroundStyle(client.connected ? .green : .secondary)
                    TextField("Paste perch://pair?... URI from PixelPerch", text: $pairUri)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    Button("Pair & Connect") { client.pair(rawUri: pairUri) }
                        .disabled(pairUri.isEmpty)
                }
                Section("Same Wi-Fi Actions") {
                    Button("Send File to Windows Shelf") { showPicker = true }
                    Button("Pair Bluetooth in Settings (for Call Audio)") {
                        if let u = URL(string: UIApplication.openSettingsURLString) { UIApplication.shared.open(u) }
                    }
                }
            }
            .navigationTitle("Valtro")
            .fileImporter(isPresented: $showPicker, allowedContentTypes: [.item], allowsMultipleSelection: false) { res in
                if case .success(let urls) = res, let first = urls.first { client.sendFileUrl(first) }
            }
        }
    }
}
