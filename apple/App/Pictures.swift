import AVFoundation
import Core
import ImageIO
import MediaPlayer
import SwiftUI

#if os(macOS)
typealias Picture = NSImage
typealias NativeView = NSView
extension Image { init(picture: Picture) { self.init(nsImage: picture) } }
#else
typealias Picture = UIImage
typealias NativeView = UIView
extension Image { init(picture: Picture) { self.init(uiImage: picture) } }
#endif

nonisolated func lockScreenArt(_ picture: Picture) -> MPMediaItemArtwork {
    nonisolated(unsafe) let art = picture
    return MPMediaItemArtwork(boundsSize: picture.size) { _ in art }
}

/** Pictures at the size they are shown, kept in memory and on disk. */
final class Pictures: @unchecked Sendable {
    static let shared = Pictures()
    private let ready = NSCache<NSString, Picture>()
    let web: URLSession
    private init() {
        ready.totalCostLimit = 120_000_000
        let settings = URLSessionConfiguration.default
        settings.urlCache = URLCache(memoryCapacity: 0, diskCapacity: 300_000_000, directory: URL.cachesDirectory.appending(path: "pictures"))
        settings.requestCachePolicy = .returnCacheDataElseLoad
        settings.httpMaximumConnectionsPerHost = 8
        settings.httpAdditionalHeaders = ["User-Agent": Site.agent]
        web = URLSession(configuration: settings)
    }
    private func name(_ url: String, _ pixels: Int) -> NSString { "\(pixels) \(url)" as NSString }
    func known(_ url: String, _ pixels: Int) -> Picture? { ready.object(forKey: name(url, pixels)) }

    /** Nil when there is no such picture. Throws when it can't be fetched now. */
    func load(_ url: String, _ pixels: Int) async throws -> Picture? {
        let data: Data
        if let kept = await model.downloads.cover(url), let file = try? Data(contentsOf: kept) { data = file } else {
            guard let address = Site.address(url) else { return nil }
            let (found, reply) = try await web.data(from: address)
            guard (reply as? HTTPURLResponse)?.statusCode == 200 else { return nil }
            data = found
        }
        guard let source = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
        // a cover fills a square, so its short side has to be sharp enough
        let facts = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any], wide = facts?[kCGImagePropertyPixelWidth] as? Double ?? 1, high = facts?[kCGImagePropertyPixelHeight] as? Double ?? 1
        let most = Double(pixels) * min(max(wide, high) / max(min(wide, high), 1), 3)
        let options = [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true, kCGImageSourceShouldCacheImmediately: true, kCGImageSourceThumbnailMaxPixelSize: Int(most)] as [CFString: Any]
        guard let small = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else { return nil }
        #if os(macOS)
        let picture = NSImage(cgImage: small, size: .init(width: small.width, height: small.height))
        #else
        let picture = UIImage(cgImage: small)
        #endif
        ready.setObject(picture, forKey: name(url, pixels), cost: small.width * small.height * 4)
        return picture
    }
}

/** A picture for eras nobody has a cover for: the era's name on its own colour. */
private struct NameCover: View {
    let era: String
    var body: some View {
        let hue = Double(era.lowercased().utf16.reduce(Int32(0)) { $0 &* 31 &+ Int32($1) } & 0x7fffffff).truncatingRemainder(dividingBy: 360) / 360
        GeometryReader { box in
            Color(hue: hue, saturation: 0.59, brightness: 0.31)
            if box.size.width > 90 {
                Text(era).font(.system(size: box.size.width / 9, weight: .bold)).foregroundStyle(Color(hue: hue, saturation: 0.1, brightness: 0.95)).multilineTextAlignment(.center).lineLimit(4)
                    .padding(12).frame(width: box.size.width, height: box.size.height)
            }
        }
    }
}

struct Cover: View {
    let era: String, url: String
    var size: CGFloat?
    var moving = ""
    var corner: CGFloat = 10
    var play = true
    @State private var picture: Picture?
    @State private var missing = false
    @Environment(\.look) private var look
    @Environment(\.displayScale) private var scale
    private var pixels: Int { Int((size ?? 220) * scale) }
    private var sharp: String { (size ?? 0) * scale > 600 ? largeCover(url) : url }

    var body: some View {
        look.raised.aspectRatio(1, contentMode: .fit)
            .overlay {
                if let shown = picture ?? Pictures.shared.known(sharp, pixels) { Image(picture: shown).resizable().scaledToFill() }
                else if missing || url.isEmpty { NameCover(era: era) }
            }
            .overlay { if !moving.isEmpty { MovingCover(address: moving, play: play).id(moving) } }
            .frame(width: size, height: size)
            .clipShape(.rect(cornerRadius: corner))
            .accessibilityHidden(true)
            .task(id: "\(model.online) \(url) \(pixels)") {
                missing = false
                picture = Pictures.shared.known(sharp, pixels)
                if url.isEmpty || picture != nil { return }
                for wait in [1, 3, 9, 0] { // a dropped connection is not a missing cover
                    do {
                        picture = try await Pictures.shared.load(sharp, pixels)
                        if picture == nil, sharp != url { picture = try await Pictures.shared.load(url, pixels) }
                        missing = picture == nil
                        return
                    } catch { if wait == 0 || Task.isCancelled { missing = !Task.isCancelled; return } }
                    try? await Task.sleep(for: .seconds(wait))
                }
            }
    }
}

/** Downloads a moving cover once; nil while the site is still making it. */
private func movingFile(_ address: String) async -> URL? {
    let folder = URL.cachesDirectory.appending(path: "moving"), file = folder.appending(path: encode(address).suffix(180) + ".mp4")
    if FileManager.default.fileExists(atPath: file.path) { return file }
    try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    guard let url = Site.address(address) else { return nil }
    for _ in 0..<40 {
        if Task.isCancelled { return nil }
        if let (half, reply) = try? await model.site.web.download(from: url), let status = (reply as? HTTPURLResponse)?.statusCode {
            if status == 200 { try? FileManager.default.moveItem(at: half, to: file); return FileManager.default.fileExists(atPath: file.path) ? file : nil }
            if status != 202 { return nil }
        }
        try? await Task.sleep(for: .seconds(3))
    }
    return nil
}

/** Plays over the still picture once it is there, and stops when it leaves the screen. */
private struct MovingCover: View {
    let address: String, play: Bool
    @State private var file: URL?
    @State private var visible = false
    @Environment(\.accessibilityReduceMotion) private var still
    @Environment(\.scenePhase) private var phase
    var body: some View {
        // the clear ground is needed: with nothing in it yet, SwiftUI never starts the task that gets the film
        ZStack { Color.clear; if let file, !still { Film(file: file, play: play && visible && phase != .background) } }
            .allowsHitTesting(false)
            .onAppear { visible = true }.onDisappear { visible = false }
            .task { if !still { file = await movingFile(address) } }
    }
}

final class FilmView: NativeView {
    private let player = AVQueuePlayer(), film = AVPlayerLayer()
    private var loop: AVPlayerLooper?
    init(_ file: URL) {
        super.init(frame: .zero)
        player.isMuted = true
        player.preventsDisplaySleepDuringVideoPlayback = false
        loop = AVPlayerLooper(player: player, templateItem: AVPlayerItem(url: file))
        film.player = player
        film.videoGravity = .resizeAspectFill
        #if os(macOS)
        wantsLayer = true
        layer?.addSublayer(film)
        #else
        layer.addSublayer(film)
        #endif
    }
    required init?(coder: NSCoder) { nil }
    func play(_ on: Bool) { on ? player.play() : player.pause() }
    private func fit() { CATransaction.begin(); CATransaction.setDisableActions(true); film.frame = bounds; CATransaction.commit() }
    #if os(macOS)
    override func layout() { super.layout(); fit() }
    #else
    override func layoutSubviews() { super.layoutSubviews(); fit() }
    #endif
}
#if os(macOS)
private struct Film: NSViewRepresentable {
    let file: URL, play: Bool
    func makeNSView(context: Context) -> FilmView { FilmView(file) }
    func updateNSView(_ view: FilmView, context: Context) { view.play(play) }
    static func dismantleNSView(_ view: FilmView, coordinator: ()) { view.play(false) }
}
#else
private struct Film: UIViewRepresentable {
    let file: URL, play: Bool
    func makeUIView(context: Context) -> FilmView { FilmView(file) }
    func updateUIView(_ view: FilmView, context: Context) { view.play(play) }
    static func dismantleUIView(_ view: FilmView, coordinator: ()) { view.play(false) }
}
#endif
