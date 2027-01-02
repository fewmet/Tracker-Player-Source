import XCTest

/** Uses the app like a person would, on GitHub's simulator, with a picture of every screen. */
final class PhoneTests: XCTestCase {
    let app = XCUIApplication()
    override func setUp() { continueAfterFailure = true }

    func shot(_ name: String) {
        let picture = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        picture.name = name
        picture.lifetime = .keepAlways
        add(picture)
    }
    /** The one on the page that shows: pages underneath keep their own, and every icon is a picture with its name. */
    func shown(_ all: XCUIElementQuery) -> XCUIElement {
        let first = all.firstMatch
        if !first.exists || first.isHittable { return first }
        return (1..<min(all.count, 12)).lazy.map { all.element(boundBy: $0) }.first { $0.isHittable } ?? first
    }
    func any(_ id: String) -> XCUIElement {
        shown(app.descendants(matching: .any).matching(NSPredicate(format: "(identifier == %@ OR label == %@) AND elementType != %d", id, id, XCUIElement.ElementType.image.rawValue)))
    }
    func button(_ label: String) -> XCUIElement { shown(app.buttons.matching(NSPredicate(format: "label == %@", label))) }
    @discardableResult func tap(_ what: XCUIElement, _ name: String) -> Bool {
        guard what.waitForExistence(timeout: 15) else { XCTFail("no \(name)"); shot("missing-\(name)"); return false }
        if what.isHittable { what.tap(); return true }
        XCTFail("covered: \(name)"); shot("covered-\(name)")
        what.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).tap() // shows whether a finger gets through
        return true
    }
    func closeSheet() { tap(button("Close"), "close"); sleep(1) }

    /** Puts the notices away that come at the start, and opens a tab. */
    func begin(_ picture: Bool = false) {
        let ok = any("ask-ok")
        if ok.waitForExistence(timeout: 20) { if picture { sleep(1); shot("00-notice") }; ok.tap(); sleep(1) }
        if ok.waitForExistence(timeout: 6) { ok.tap(); sleep(1) }
    }
    func tab(_ name: String) { tap(button(name), name); sleep(1) }

    func testEverything() {
        app.launch()
        begin(true); shot("01-open")
        tab("Eras")
        XCTAssertTrue(any("play-all").waitForExistence(timeout: 30), "eras")
        sleep(6); shot("02-eras"); sleep(1); shot("02-eras-later")
        if tap(any("pick-eras"), "pick eras"), tap(any("era"), "era") { sleep(1); shot("02-picking"); tap(any("shuffle-picked"), "shuffle picked"); sleep(4) }
        tap(any("era"), "era"); sleep(2); shot("03-era")
        if tap(any("sort"), "sort") { sleep(1); shot("03-sort"); tap(button("By quality"), "by quality"); sleep(1); shot("03-sorted") }
        tap(any("play-all"), "play-all"); sleep(6); shot("04-era-playing")
        tap(any("mini"), "mini"); sleep(3); shot("05-player")
        let place = any("seek")
        let first = place.value as? String ?? ""; sleep(4)
        XCTAssertNotEqual(first, place.value as? String ?? "", "the song moves")
        for turn in 1...2 { // to the next song by itself
            let title = any("title").label
            place.coordinate(withNormalizedOffset: CGVector(dx: 0.985, dy: 0.3)).tap()
            let next = expectation(for: NSPredicate { _, _ in self.any("title").label != title }, evaluatedWith: nil)
            XCTAssertEqual(XCTWaiter.wait(for: [next], timeout: 40), .completed, "next song by itself \(turn)")
        }
        if tap(any("loop"), "loop") { // the same song again, and with loop off the next one
            let title = any("title").label
            sleep(1); shot("05-loop")
            place.coordinate(withNormalizedOffset: CGVector(dx: 0.985, dy: 0.3)).tap(); sleep(20)
            XCTAssertEqual(any("title").label, title, "loop plays the same song again"); shot("05-looped")
            XCTAssertTrue(app.staticTexts.matching(NSPredicate(format: "label MATCHES %@", ".*\\b2:11\\b.*")).firstMatch.exists, "the real length: the list says 2:12 and the player guesses")
            tap(any("loop"), "loop off")
        }
        tap(button("More options"), "more options"); sleep(1); shot("06-player-menu")
        if tap(button("Song info"), "info") { sleep(1); shot("16-info"); closeSheet() }
        tap(button("More options"), "more options"); if tap(button("Add to playlist"), "add") {
            sleep(1); shot("17-add")
            // the Library page then has a playlist with a cover to show
            if tap(button("New playlist"), "new playlist for a song"), tap(any("name"), "name") { any("name").typeText("With a song\n"); sleep(2) }
        }
        tap(button("Up next"), "queue"); sleep(1); shot("14-queue"); closeSheet()

        tab("Search")
        if tap(any("search"), "search") { any("search").typeText("money\n"); sleep(2); shot("07-search") }
        let more = shown(app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'More for'")))
        if tap(more, "more"), tap(button("Download (tagged)"), "save") {
            XCTAssertTrue(app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH 'Saved '")).firstMatch.waitForExistence(timeout: 180), "saved"); shot("07-saved")
        }
        // words that light up: timed by the site from the song itself
        if tap(any("search"), "search") {
            any("search").typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: 20) + "Taliban\n"); sleep(2)
            if let song = app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH 'Taliban'")).allElementsBoundByIndex.first(where: { $0.isHittable }) {
                song.tap(); sleep(5); tap(any("mini"), "mini"); sleep(1); tap(any("lyrics"), "lyrics")
                XCTAssertTrue(any("words").waitForExistence(timeout: 60), "timed lyrics"); closeSheet()
                any("seek").coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.3)).tap(); tap(any("lyrics"), "lyrics")
                for n in 1...2 { sleep(4); shot("15-lyrics-\(n)") }
                closeSheet()
            } else { XCTFail("no Taliban") }
        }
        tab("Mix"); sleep(1); shot("08-mix")
        tab("Leaderboard"); sleep(3); shot("10-leaderboard")
        tab("Library"); sleep(1); shot("11-library"); XCTAssertTrue(app.staticTexts["With a song"].waitForExistence(timeout: 5), "a playlist with a song")
        if tap(button("New playlist"), "new playlist"), tap(any("name"), "name") { shot("11-name"); any("name").typeText("Mine\n"); sleep(2); shot("11-playlist") }
        tab("Library"); if tap(button("Recently played"), "recent") { sleep(1); shot("09-recent") }
        any("mini").tap(); sleep(1)
        tap(button("Settings"), "settings"); sleep(1); shot("12-settings"); app.swipeUp(velocity: .fast); app.swipeUp(velocity: .fast); sleep(1); shot("12-settings-end")
        any("mini").tap(); sleep(1)
        customize()
        tap(any("artist"), "artist"); sleep(2); shot("13-artists")
        // the same name is also in a tab behind this list
        app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'tracker-ken'")).firstMatch.tap(); sleep(8); shot("18-ken")
        if any("ask-ok").exists { any("ask-ok").tap(); sleep(1) }
        tab("Eras"); tap(any("era"), "era"); sleep(3); shot("19-ken-era")
        XCTAssertTrue(app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'More for'")).allElementsBoundByIndex.contains { $0.isHittable }, "the era opened")

        app.terminate(); app.launch(); begin()
        tab("Library")
        XCTAssertTrue(app.staticTexts["Mine"].waitForExistence(timeout: 5), "the playlist is still there")
    }

    /** Themes, an own icon, a drawing, and the pencils over the player. A design has to outlive a restart, and has to come off again. */
    private func customize() {
        tap(button("Settings"), "settings"); sleep(1)
        tap(any("customize"), "customize"); sleep(1); shot("40-customize")
        tap(any("theme-midnight"), "midnight"); sleep(1); shot("41-midnight")
        any("mini").tap(); sleep(1); shot("42-midnight-player")
        tap(button("Settings"), "settings"); tap(any("customize"), "customize"); sleep(1)
        app.swipeUp(velocity: .slow); sleep(1)
        tap(any("theme-yeat"), "yeat"); sleep(1); shot("43-yeat")
        any("mini").tap(); sleep(1); shot("44-yeat-player")
        tap(button("Settings"), "settings"); tap(any("customize"), "customize"); sleep(1)
        tap(any("pencils-player"), "pencils"); sleep(1); shot("45-pencils")
        if tap(any("pencil-shuffle"), "pencil") {
            sleep(1); shot("46-editor")
            tap(any("base-star"), "star"); tap(any("tab-draw"), "draw")
            let stage = any("stage")
            if stage.waitForExistence(timeout: 5) { stage.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: 0.2)).press(forDuration: 0.1, thenDragTo: stage.coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: 0.8))) }
            shot("47-drawn"); tap(any("editor-save"), "save"); sleep(1); shot("48-own-button")
        }
        tap(any("pencils-done"), "done"); sleep(1); tap(any("all-buttons"), "all buttons"); sleep(1); shot("49-all-buttons")
        app.terminate(); app.launch(); begin(); shot("50-design-kept")
        tap(button("Settings"), "settings"); tap(any("customize"), "customize"); sleep(1)
        for _ in 0..<4 { app.swipeUp(velocity: .fast) }
        sleep(1); shot("51-customize-end"); tap(button("Reset to the normal look"), "reset"); sleep(1); shot("52-reset")
        for _ in 0..<5 { app.swipeDown(velocity: .fast) } // the cross is at the top of the page
        sleep(1)
        tap(button("Close"), "close"); sleep(1)
    }

    /** Logs in to the pretend site (tools/fake-site.py), which judges what the app sends to the account. */
    func testAccount() {
        app.launchEnvironment["TP_SITE"] = "http://127.0.0.1:8080"
        app.launch(); begin()
        tab("Library")
        if tap(button("New playlist"), "new playlist"), tap(any("name"), "name") { any("name").typeText("Local\n"); sleep(1) }
        button("Close").tap(); sleep(1)
        tap(button("Settings"), "settings"); tap(any("account"), "account")
        if tap(any("username"), "username") { any("username").typeText("tester") }
        if tap(any("password"), "password") { any("password").typeText("only-a-test") }
        tap(any("enter"), "enter"); sleep(4)
        for place in [app, XCUIApplication(bundleIdentifier: "com.apple.springboard")] where place.buttons["Not Now"].exists { place.buttons["Not Now"].tap(); sleep(1) } // iOS offers to keep the password
        shot("30-logged-in")
        for name in ["Show unavailable", "Hide partial", "Hide snippets", "Show unavailable", "Hide partial"] {
            let one = app.switches.matching(NSPredicate(format: "label BEGINSWITH %@", name)).firstMatch
            guard one.waitForExistence(timeout: 5) else { XCTFail("no \(name)"); continue }
            let before = one.value as? String
            one.coordinate(withNormalizedOffset: CGVector(dx: 0.93, dy: 0.5)).tap(); sleep(4)
            XCTAssertNotEqual(before, one.value as? String, name)
        }
        shot("31-settings"); button("Close").tap(); sleep(1)
        tab("Library"); shot("32-library")
        XCTAssertTrue(app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH 'On the site'")).firstMatch.exists, "the account's playlist is here")
        tap(shown(app.staticTexts.matching(NSPredicate(format: "label == 'Local'"))), "local"); sleep(1); shot("33-playlist")
        tap(button("Delete"), "delete"); tap(any("ask-ok"), "delete ok"); sleep(4); shot("34-deleted")

        // Last.fm, with the login in the system's own browser window
        if any("mini").exists { any("mini").tap() } else { tap(button("Close"), "close") }
        sleep(1); tap(button("Settings"), "settings"); sleep(1); app.swipeUp(velocity: .fast); app.swipeUp(velocity: .fast); sleep(1)
        tap(any("lastfm"), "lastfm")
        let allow = XCUIApplication(bundleIdentifier: "com.apple.springboard").buttons["Continue"]
        if allow.waitForExistence(timeout: 10) { allow.tap() }
        XCTAssertTrue(app.buttons["Connected"].waitForExistence(timeout: 20), "Last.fm is connected"); shot("36-lastfm")
        for _ in 0..<4 { app.swipeDown(velocity: .fast) }
        tap(button("Close"), "close"); sleep(1); tab("Eras"); tap(any("era"), "era"); tap(any("play-all"), "play-all")
        // meanwhile the song that another device edited is made on a hidden page: every tap still has to count
        let clock = DateFormatter(); clock.dateFormat = "HH:mm:ss"
        func plays(_ title: String) -> Bool { app.buttons.matching(NSPredicate(format: "identifier == 'mini' AND label CONTAINS %@", title)).firstMatch.waitForExistence(timeout: 5) }
        if !any("mini").waitForExistence(timeout: 5) { XCTFail("TEST lost tap: Play \(clock.string(from: .now))"); shot("36-no-player"); tap(any("play-all"), "play-all") }
        for turn in 0..<14 {
            let title = ["jelousy", "Miami", "Grind", "ROCKETS"][turn % 4]
            tap(shown(app.buttons.matching(NSPredicate(format: "identifier == 'song' AND label CONTAINS %@", title))), title)
            if !plays(title) { XCTFail("TEST lost tap: \(title) \(turn) \(clock.string(from: .now))"); shot("36-lost-\(turn)") }
        }
        shot("36-taps")
        tap(any("mini"), "mini"); sleep(1)
        tap(button("More options"), "more"); tap(button("Scrobble to Last.fm"), "scrobble"); sleep(4); shot("37-scrobbled")

        // the song that another device edited was made here too, and is still there after a restart
        app.terminate(); app.launch(); begin(); tap(button("Settings"), "settings"); sleep(1)
        tap(shown(app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Downloads and storage'"))), "downloads"); sleep(1); shot("38-edited")
        XCTAssertTrue(app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS 'Edited songs'")).firstMatch.exists, "the edit from another device is here")
    }
}
