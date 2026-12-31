import Foundation

private let releases = "https://github.com/fewmet/Tracker-Player-Desktop/releases"
/** GitHub sends `releases/latest` on to the newest release, which has the version in its address. */
private final class Stay: NSObject, URLSessionTaskDelegate {
    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest) async -> URLRequest? { nil }
}
private func sentTo(_ address: String) async -> String? {
    var request = URLRequest(url: URL(string: address)!, cachePolicy: .reloadIgnoringLocalCacheData)
    request.httpMethod = "HEAD"
    let reply = try? await URLSession.shared.data(for: request, delegate: Stay())
    return (reply?.1 as? HTTPURLResponse)?.value(forHTTPHeaderField: "Location")
}

/**
 The download of a newer version, or nil.
 shortcut: does not install by itself, that needs the app to be signed with a paid Apple developer account.
 */
func newerVersion() async -> (name: String, download: URL)? {
    guard let page = await sentTo("\(releases)/latest"), let found = page.firstMatch(of: #/\/tag\/v(\d+\.\d+\.\d+)$/#) else { return nil }
    let new = String(found.1), now = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "0"
    let file = "\(releases)/download/v\(new)/Tracker-Player.dmg"
    guard new.compare(now, options: .numeric) == .orderedDescending, await sentTo(file) != nil else { return nil } // a release may be for Windows only
    return (new, URL(string: file)!)
}
