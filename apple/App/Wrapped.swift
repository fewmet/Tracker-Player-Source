import Core
import SwiftUI
import WebKit

/** The site's Wrapped over the whole app. It gets the year from the app, so the login never goes into the page. */
struct WrappedScreen: View {
    let year: String, close: () -> Void
    @State private var shown = false
    @State private var resume = false
    private let ink = Color(red: 247 / 255, green: 245 / 255, blue: 240 / 255)
    var body: some View {
        ZStack {
            Color(red: 12 / 255, green: 12 / 255, blue: 12 / 255).ignoresSafeArea()
            WrappedPage(year: year, shown: $shown, close: close).opacity(shown ? 1 : 0).ignoresSafeArea()
            if !shown {
                Text("Adding up your year").font(.system(size: 16)).foregroundStyle(ink)
                VStack { HStack { Spacer(); Button(action: close) { Icon("close", 20).foregroundStyle(ink).frame(width: 48, height: 48).contentShape(.rect) }.buttonStyle(Press()).accessibilityLabel("Close") }; Spacer() }.padding(14)
            }
        }.accessibilityIdentifier("wrapped")
            // Wrapped has music of its own; what was playing goes on afterwards
            .onAppear { if model.playing { resume = true; model.playPause() } }
            .onDisappear { if resume, !model.playing { model.playPause() } }
    }
}

/** What the page (wrapped.js) asks of the app: its share sheet, its clipboard, and to close. */
@MainActor final class WrappedTalk: NSObject, WKScriptMessageHandler, WKNavigationDelegate {
    let page: WrappedPage
    init(_ page: WrappedPage) { self.page = page }

    func make() -> WKWebView {
        let settings = WKWebViewConfiguration()
        settings.websiteDataStore = .nonPersistent()
        settings.mediaTypesRequiringUserActionForPlayback = []
        settings.userContentController.add(self, name: "TrackerApp")
        let view = WKWebView(frame: .zero, configuration: settings)
        view.navigationDelegate = self
        view.underPageBackgroundColor = .black
        #if os(iOS)
        view.isOpaque = false
        view.backgroundColor = .black
        view.scrollView.isScrollEnabled = false
        view.scrollView.contentInsetAdjustmentBehavior = .never
        #endif
        if let url = Site.address("/?wrapped") { view.load(URLRequest(url: url)) }
        return view
    }
    static func end(_ view: WKWebView) { view.stopLoading(); view.configuration.userContentController.removeScriptMessageHandler(forName: "TrackerApp") }

    private func failed() { page.close(); model.say("Couldn't open your Wrapped. Check your connection.") }
    func webView(_ view: WKWebView, didFinish _: WKNavigation!) {
        if page.shown { return }
        view.evaluateJavaScript("typeof openWrapped === 'function' && (openWrapped(\(page.year)), true)") { [self] answer, _ in
            if answer as? Bool == true { page.shown = true } else { failed() }
        }
    }
    func webView(_: WKWebView, didFail _: WKNavigation!, withError _: Error) { failed() }
    func webView(_: WKWebView, didFailProvisionalNavigation _: WKNavigation!, withError _: Error) { failed() }
    func webView(_: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping @MainActor (WKNavigationActionPolicy) -> Void) {
        let main = action.targetFrame?.isMainFrame != false
        decisionHandler(!main || action.request.url?.absoluteString.hasPrefix(Site.home + "/") == true ? .allow : .cancel)
    }

    func userContentController(_: WKUserContentController, didReceive message: WKScriptMessage) {
        guard let text = message.body as? String, let said = parseJSON(text) as? JSON else { return }
        let does = said.text("does")
        if does == "close" { page.close(); return }
        if does == "text" { TrackerPlayer.copy(said.text("data")); return }
        guard let data = Data(base64Encoded: said.text("data")) else { return }
        if does == "copy" {
            #if os(iOS)
            UIPasteboard.general.setData(data, forPasteboardType: "public.png")
            #else
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setData(data, forType: .png)
            #endif
        } else if does == "share" {
            let name = URL(filePath: said.text("name")).lastPathComponent
            #if os(iOS)
            let file = FileManager.default.temporaryDirectory.appending(path: name)
            guard (try? data.write(to: file)) != nil, let view = message.webView, var top = view.window?.rootViewController else { model.say("That didn't work. Check the free space on your iPhone."); return }
            while let over = top.presentedViewController { top = over }
            let share = UIActivityViewController(activityItems: [file], applicationActivities: nil)
            share.popoverPresentationController?.sourceView = view
            share.popoverPresentationController?.sourceRect = CGRect(x: view.bounds.midX, y: view.bounds.maxY - 80, width: 1, height: 1)
            top.present(share, animated: true)
            #else
            let ask = NSSavePanel()
            ask.nameFieldStringValue = name
            if ask.runModal() == .OK, let file = ask.url, (try? data.write(to: file)) == nil { model.say("Couldn't save it there.") }
            #endif
        }
    }
}

#if os(iOS)
struct WrappedPage: UIViewRepresentable {
    let year: String
    @Binding var shown: Bool
    let close: () -> Void
    func makeCoordinator() -> WrappedTalk { WrappedTalk(self) }
    func makeUIView(context: Context) -> WKWebView { context.coordinator.make() }
    func updateUIView(_: WKWebView, context _: Context) {}
    static func dismantleUIView(_ view: WKWebView, coordinator _: WrappedTalk) { WrappedTalk.end(view) }
}
#else
struct WrappedPage: NSViewRepresentable {
    let year: String
    @Binding var shown: Bool
    let close: () -> Void
    func makeCoordinator() -> WrappedTalk { WrappedTalk(self) }
    func makeNSView(context: Context) -> WKWebView { context.coordinator.make() }
    func updateNSView(_: WKWebView, context _: Context) {}
    static func dismantleNSView(_ view: WKWebView, coordinator _: WrappedTalk) { WrappedTalk.end(view) }
}
#endif
