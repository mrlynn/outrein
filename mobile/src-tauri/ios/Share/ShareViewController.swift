import ImageIO
import SwiftUI
import UIKit
import UniformTypeIdentifiers

/// A photo or file. The app finds it beside the note, by the note's id and its place.
struct Thing: Encodable {
    var name: String
    var picture: Bool
    /// Where the sheet has it until the person says yes.
    var place: URL

    enum CodingKeys: CodingKey { case name, picture }

    /// `LARGEST` in phone-link/src/proto.rs.
    static let largest = 32 * 1024 * 1024
    /// `SIDE` in mobile/src/link/bring.ts.
    static let side = 2048

    static func spot() -> URL { FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString) }

    /// Made smaller and upright as it is read, since a sheet may use little memory.
    /// The new file says nothing of where the photo was taken.
    static func picture(_ from: URL) -> Thing? {
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: side,
        ]
        let place = spot()
        guard let source = CGImageSourceCreateWithURL(from as CFURL, nil),
              let small = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary),
              let file = CGImageDestinationCreateWithURL(place as CFURL, UTType.jpeg.identifier as CFString, 1, nil)
        else { return nil }
        CGImageDestinationAddImage(file, small, [kCGImageDestinationLossyCompressionQuality: 0.85] as CFDictionary)
        return CGImageDestinationFinalize(file) ? Thing(name: "Photo", picture: true, place: place) : nil
    }

    static func file(_ from: URL, _ name: String?) -> Thing? {
        let place = spot()
        guard let size = try? from.resourceValues(forKeys: [.fileSizeKey, .isDirectoryKey]),
              size.isDirectory != true, (size.fileSize ?? 0) <= largest,
              (try? FileManager.default.copyItem(at: from, to: place)) != nil
        else { return nil }
        return Thing(name: name ?? from.lastPathComponent, picture: false, place: place)
    }
}

/// What is left for the app. The same as `Shared` in mobile/src-tauri/src/shared.rs.
struct Shared: Encodable {
    var at = Date().timeIntervalSince1970
    var note = ""
    var title = ""
    var link = ""
    var text = ""
    var files: [Thing] = []
    /// How many photos or files couldn't be taken.
    var left = 0

    enum CodingKeys: CodingKey { case at, note, title, link, text, files }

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
        let id = UUID().uuidString
        for (n, thing) in files.enumerated() {
            let place = folder.appendingPathComponent("\(id)-\(n)")
            try FileManager.default.copyItem(at: thing.place, to: place)
            try FileManager.default.setAttributes([.protectionKey: FileProtectionType.complete], ofItemAtPath: place.path)
        }
        // Last, so the app never finds a note without what goes with it.
        let file = folder.appendingPathComponent(id).appendingPathExtension("json")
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
                if part.hasItemConformingToTypeIdentifier(UTType.image.identifier) {
                    keep(await part.taken(as: .image) { Thing.picture($0) }, in: &shared)
                } else if let type = part.document {
                    let name = part.suggestedName
                    keep(await part.taken(as: type) { Thing.file($0, name.map { $0.withEnding(type) }) }, in: &shared)
                } else if part.hasItemConformingToTypeIdentifier(UTType.url.identifier) {
                    let url = try? await part.loadItem(forTypeIdentifier: UTType.url.identifier) as? URL
                    if let url, !url.isFileURL { shared.link = url.absoluteString }
                } else if part.hasItemConformingToTypeIdentifier(UTType.plainText.identifier) {
                    let text = try? await part.loadItem(forTypeIdentifier: UTType.plainText.identifier) as? String
                    if let text { shared.text += (shared.text.isEmpty ? "" : "\n\n") + text }
                }
            }
        }
        // Some apps hand over their text only as the item's words.
        if shared.link.isEmpty && shared.text.isEmpty && shared.files.isEmpty && shared.left == 0 {
            shared.text = shared.title
            shared.title = ""
        }
        return shared
    }

    private func keep(_ thing: Thing?, in shared: inout Shared) {
        if let thing { shared.files.append(thing) } else { shared.left += 1 }
    }
}

extension NSItemProvider {
    /// Its type, when it is a file and not a link or some words that were picked.
    var document: UTType? {
        let types = registeredTypeIdentifiers.compactMap { UTType($0) }
        let isFile = types.contains { $0.conforms(to: .fileURL) }
        if !isFile && hasItemConformingToTypeIdentifier(UTType.url.identifier) { return nil }
        let data = types.first { $0.conforms(to: .data) && !$0.conforms(to: .url) }
        guard let data else { return isFile ? .fileURL : nil }
        return isFile || !data.conforms(to: .text) ? data : nil
    }

    /// Hands over the file while it is there: it is gone once `take` returns.
    func taken(as type: UTType, _ take: @escaping (URL) -> Thing?) async -> Thing? {
        if type == .fileURL {
            let url = try? await loadItem(forTypeIdentifier: type.identifier) as? URL
            return url.flatMap(take)
        }
        return await withCheckedContinuation { done in
            _ = loadFileRepresentation(forTypeIdentifier: type.identifier) { url, _ in
                done.resume(returning: url.flatMap(take))
            }
        }
    }
}

extension String {
    /// Some apps say a file's name without what kind it is.
    func withEnding(_ type: UTType) -> String {
        guard (self as NSString).pathExtension.isEmpty, let ending = type.preferredFilenameExtension else { return self }
        return "\(self).\(ending)"
    }
}

/// A picture, read no larger than it is shown.
struct Small: View {
    let place: URL
    @State private var image: UIImage?

    var body: some View {
        Color("Quiet").opacity(0.15)
            .overlay { if let image { Image(uiImage: image).resizable().scaledToFill() } }
            .task { image = await UIImage(contentsOfFile: place.path)?.byPreparingThumbnail(ofSize: CGSize(width: 504, height: 504)) }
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

    private var pictures: [Thing] { shared?.files.filter(\.picture) ?? [] }
    private var ideas: [String] {
        pictures.isEmpty ? ["Sum it up", "Explain it simply", "What should I do about it?"] : ["What is this?", "Write out the text in it", "What should I do about it?"]
    }

    private var empty: Bool { shared.map { $0.link.isEmpty && $0.text.isEmpty && $0.files.isEmpty } ?? true }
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
                        Text((shared?.left ?? 0) > 0 ? "Pip couldn’t open that. Photos, PDFs and text up to 32 MB work." : "There’s nothing here that Pip can take.")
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
            if !pictures.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(pictures, id: \.place) { thing in
                            Small(place: thing.place)
                                .frame(width: pictures.count == 1 ? 168 : 96, height: pictures.count == 1 ? 126 : 96)
                                .clipShape(RoundedRectangle(cornerRadius: 12))
                                .accessibilityLabel("Photo")
                        }
                    }
                }
            }
            ForEach(shared.files.filter { !$0.picture }, id: \.place) { thing in
                Label(thing.name, systemImage: "doc").lineLimit(1).truncationMode(.middle)
            }
            if shared.left > 0 {
                Text(shared.left == 1 ? "One more couldn’t be opened." : "\(shared.left) more couldn’t be opened.")
                    .font(.footnote)
                    .foregroundStyle(Color("Quiet"))
            }
            if shared.files.isEmpty && !shared.title.isEmpty && shared.title != shared.text {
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
