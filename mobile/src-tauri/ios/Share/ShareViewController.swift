import SwiftUI
import UIKit
import UniformTypeIdentifiers

/// What is left for the app. The same as `Shared` in mobile/src-tauri/src/shared.rs.
struct Shared: Encodable {
    var at = Date().timeIntervalSince1970
    var note = ""
    var title = ""
    var link = ""
    var text = ""

    /// More than this is cut, and the sheet says so.
    static let longest = 40_000

    /// Writes it to the folder this sheet and the app have in common.
    func leave() throws {
        guard let group = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: "group.com.outrein.mobile") else {
            throw CocoaError(.fileNoSuchFile)
        }
        var folder = group.appendingPathComponent("shared", isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try folder.setResourceValues(values)
        let file = folder.appendingPathComponent(UUID().uuidString).appendingPathExtension("json")
        try JSONEncoder().encode(self).write(to: file, options: [.atomic, .completeFileProtection])
    }
}

/// Pip in other apps' share sheets.
final class ShareViewController: UIViewController {
    override func viewDidLoad() {
        super.viewDidLoad()
        let sheet = ShareSheet(
            read: { [weak self] in await self?.read() ?? Shared() },
            close: { [weak self] sent in
                if sent {
                    self?.extensionContext?.completeRequest(returningItems: nil)
                } else {
                    self?.extensionContext?.cancelRequest(withError: CocoaError(.userCancelled))
                }
            }
        )
        let host = UIHostingController(rootView: sheet)
        addChild(host)
        host.view.frame = view.bounds
        host.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(host.view)
        host.didMove(toParent: self)
    }

    private func read() async -> Shared {
        var shared = Shared()
        for item in extensionContext?.inputItems.compactMap({ $0 as? NSExtensionItem }) ?? [] {
            let words = item.attributedTitle?.string ?? item.attributedContentText?.string ?? ""
            if shared.title.isEmpty { shared.title = String(words.prefix(300)) }
            for part in item.attachments ?? [] {
                if part.hasItemConformingToTypeIdentifier(UTType.url.identifier) {
                    let url = try? await part.loadItem(forTypeIdentifier: UTType.url.identifier) as? URL
                    if let url, !url.isFileURL { shared.link = url.absoluteString }
                } else if part.hasItemConformingToTypeIdentifier(UTType.plainText.identifier) {
                    let text = try? await part.loadItem(forTypeIdentifier: UTType.plainText.identifier) as? String
                    if let text { shared.text += (shared.text.isEmpty ? "" : "\n\n") + text }
                }
            }
        }
        // Some apps hand over their text only as the item's words.
        if shared.link.isEmpty && shared.text.isEmpty {
            shared.text = shared.title
            shared.title = ""
        }
        return shared
    }
}

struct ShareSheet: View {
    let read: () async -> Shared
    let close: (_ sent: Bool) -> Void

    @State private var shared: Shared?
    @State private var note = ""
    @State private var sent = false
    @State private var trouble = false
    @FocusState private var writing: Bool

    private let ideas = ["Sum it up", "Explain it simply", "What should I do about it?"]

    private var empty: Bool { shared.map { $0.link.isEmpty && $0.text.isEmpty } ?? true }
    private var cut: Bool { (shared?.text.count ?? 0) > Shared.longest }

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Button("Cancel") { close(false) }
                    .frame(minHeight: 44)
                Spacer()
            }
            .padding(.horizontal, 20)
            .padding(.top, 8)
            .opacity(sent ? 0 : 1)

            if sent { done } else { form }
        }
        .tint(Color("Accent"))
        .background(Color("Paper").ignoresSafeArea())
        .task { shared = await read() }
    }

    private var pip: some View {
        Image("Pip")
            .resizable()
            .scaledToFit()
            .accessibilityHidden(true)
    }

    private func title(_ words: String) -> some View {
        Text(words)
            .font(.system(.title, design: .serif))
            .multilineTextAlignment(.center)
            .accessibilityAddTraits(.isHeader)
    }

    private var form: some View {
        VStack(spacing: 0) {
            ScrollView {
                VStack(spacing: 18) {
                    pip.frame(height: writing ? 72 : 152)
                    title("Give this to Pip")
                    if let shared, !empty { card(shared) }
                    if shared != nil && empty {
                        Text("There’s no link or text here that Pip can take.")
                            .foregroundStyle(Color("Quiet"))
                            .multilineTextAlignment(.center)
                    }
                    if !empty {
                        TextField("What should Pip do with it?", text: $note, axis: .vertical)
                            .focused($writing)
                            .lineLimit(1...5)
                            .padding(16)
                            .background(Color("Card"), in: RoundedRectangle(cornerRadius: 18))
                        if note.isEmpty { suggestions }
                    }
                }
                .padding(.horizontal, 20)
                .padding(.bottom, 20)
                .animation(.easeOut(duration: 0.2), value: writing)
            }
            .scrollDismissesKeyboard(.interactively)

            VStack(spacing: 10) {
                Button(action: give) {
                    Text("Give it to Pip")
                        .fontWeight(.semibold)
                        .foregroundStyle(Color("Paper"))
                        .frame(maxWidth: .infinity, minHeight: 54)
                        .background(Color("Accent"), in: Capsule())
                }
                .disabled(empty)
                .opacity(empty ? 0.4 : 1)
                Text(trouble ? "That couldn’t be saved. Try again." : "It goes to your Mac when you next open Outrein.")
                    .font(.footnote)
                    .foregroundStyle(Color("Quiet"))
                    .multilineTextAlignment(.center)
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 12)
        }
    }

    private func card(_ shared: Shared) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            if !shared.title.isEmpty && shared.title != shared.text {
                Text(shared.title).fontWeight(.semibold).lineLimit(3)
            }
            if !shared.text.isEmpty {
                Text(shared.text.prefix(600)).lineLimit(5)
            }
            if let host = URL(string: shared.link)?.host {
                Text(host).font(.subheadline).foregroundStyle(Color("Quiet")).lineLimit(1)
            }
            if cut {
                Text("It’s long, so Pip gets the first \(Shared.longest.formatted()) characters.")
                    .font(.footnote)
                    .foregroundStyle(Color("Quiet"))
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(16)
        .background(Color("Card"), in: RoundedRectangle(cornerRadius: 18))
        .accessibilityElement(children: .combine)
    }

    private var suggestions: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(ideas, id: \.self) { idea in
                Button(idea) { note = idea }
                    .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                    .padding(.horizontal, 16)
            }
        }
    }

    private var done: some View {
        VStack(spacing: 14) {
            Spacer()
            pip.frame(height: 190)
            title("Pip has it")
            Text("Open Outrein to send it to your Mac.")
                .foregroundStyle(Color("Quiet"))
            Spacer()
            Spacer()
        }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, 20)
        .accessibilityElement(children: .combine)
    }

    private func give() {
        guard var shared else { return }
        shared.note = note
        shared.text = String(shared.text.prefix(Shared.longest))
        shared.at = Date().timeIntervalSince1970
        do {
            try shared.leave()
        } catch {
            trouble = true
            return
        }
        writing = false
        UINotificationFeedbackGenerator().notificationOccurred(.success)
        withAnimation { sent = true }
        UIAccessibility.post(notification: .announcement, argument: "Pip has it. Open Outrein to send it to your Mac.")
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.6) { close(true) }
    }
}
