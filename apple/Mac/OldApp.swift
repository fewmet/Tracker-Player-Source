import Core
import Foundation
import SQLite3

/**
 The Mac app before this one kept playlists and settings the way a web page does. Brings them over once.
 It reads a copy and never touches the original, so the old app still has everything too.
 */
@MainActor func bringOldPlaylists(into store: Store) {
    if store["app.broughtOver"] != nil { return }
    let folder = URL.libraryDirectory.appending(path: "WebKit/com.fewmet.trackerplayer")
    let files = FileManager.default.enumerator(at: folder, includingPropertiesForKeys: nil)?.compactMap { $0 as? URL }.filter { $0.lastPathComponent == "localstorage.sqlite3" } ?? []
    for file in files {
        guard let old = readPageStorage(file) else { return } // tries again at the next start
        for (key, value) in old where store[key] == nil && (Saved.synced(key) || key == "trackerRecentlyPlayed" || key == "trackerLyricsLook") { store[key] = value }
    }
    store["app.broughtOver"] = "1"
}

private func readPageStorage(_ file: URL) -> [String: String]? {
    let files = FileManager.default, copy = files.temporaryDirectory.appending(path: UUID().uuidString)
    defer { try? files.removeItem(at: copy) }
    do {
        try files.createDirectory(at: copy, withIntermediateDirectories: true)
        for part in ["", "-wal", "-shm"] where files.fileExists(atPath: file.path + part) { try files.copyItem(atPath: file.path + part, toPath: copy.appending(path: "old.sqlite3\(part)").path) }
    } catch { return nil }
    var base: OpaquePointer?, rows: OpaquePointer?
    defer { sqlite3_finalize(rows); sqlite3_close(base) }
    guard sqlite3_open(copy.appending(path: "old.sqlite3").path, &base) == SQLITE_OK, sqlite3_prepare_v2(base, "SELECT key, value FROM ItemTable", -1, &rows, nil) == SQLITE_OK else { return nil }
    var found: [String: String] = [:]
    while true {
        switch sqlite3_step(rows) {
        case SQLITE_ROW:
            guard let key = sqlite3_column_text(rows, 0), let bytes = sqlite3_column_blob(rows, 1) else { continue }
            found[String(cString: key)] = String(data: Data(bytes: bytes, count: Int(sqlite3_column_bytes(rows, 1))), encoding: .utf16LittleEndian)
        case SQLITE_DONE: return found
        default: return nil
        }
    }
}
