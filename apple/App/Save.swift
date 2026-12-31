import Core
import Foundation

/** Saves the untouched file, with title, artist and cover written in: to Downloads on a Mac, to this app's folder in Files on an iPhone. */
@MainActor func saveSong(_ song: Song) async -> String {
    guard song.link.hasPrefix("/") else { return "There is no file to save for this song." }
    let (title, comment) = fileTags(song, model.titles), cover = model.coverFor(song.era, song)
    let tags = [("download", "1"), ("t", title), ("ar", model.artistOf(song)), ("al", song.era), ("y", song.eraYear > 0 ? "\(song.eraYear)" : ""), ("c", comment), ("g", "Hip-Hop/Rap"),
                ("cov", cover.isEmpty ? "" : Site.address(cover)?.absoluteString ?? "")].filter { !$0.1.isEmpty }.map { "\($0.0)=\(encode($0.1))" }.joined(separator: "&")
    do {
        let (file, reply) = try await model.site.web.download(from: Site.address(song.link + (song.link.contains("?") ? "&" : "?") + tags)!)
        let http = reply as! HTTPURLResponse
        guard http.statusCode == 200 else { return "Couldn't save that song: the server answered \(http.statusCode)." }
        let given = http.value(forHTTPHeaderField: "Content-Disposition")?.firstMatch(of: #/filename\*=UTF-8''([^;]+)/#.ignoresCase()).flatMap { String($0.1).removingPercentEncoding }
        let full = (given ?? title + (http.value(forHTTPHeaderField: "X-Audio-Kind") == "mp3" ? ".mp3" : ".ogg")).replacingOccurrences(of: "/", with: " ")
        #if os(macOS)
        let folder = URL.downloadsDirectory, place = "Downloads"
        #else
        let folder = URL.documentsDirectory, place = "Files, in the Tracker Player folder"
        #endif
        var target = folder.appending(path: full), n = 2
        while FileManager.default.fileExists(atPath: target.path) {
            target = folder.appending(path: "\((full as NSString).deletingPathExtension) (\(n)).\((full as NSString).pathExtension)")
            n += 1
        }
        try FileManager.default.moveItem(at: file, to: target)
        return "Saved \(title) to \(place)"
    } catch { return "Couldn't save that song. Check your connection and free space." }
}
