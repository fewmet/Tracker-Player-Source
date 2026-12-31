import AVFoundation
import Core
import MediaPlayer

/** The sound. Holds the song that plays and the one after it, so the next starts at once, also with the screen locked. */
@MainActor final class Sound {
    private final class Entry: AVPlayerItem, @unchecked Sendable { var song: Song!; var file: URL?; var plain = false; var tries = 0; var engine: Engine? }

    let player = AVQueuePlayer()
    var ended: (_ movedOn: Bool) -> Void = { _ in }
    var failed: () -> Void = {}
    var changed: () -> Void = {}
    /** The file on this device, for a song that was downloaded. */
    var here: (Song) -> URL? = { _ in nil }
    let looks = Looks()
    /** Every song goes through the equalizer and the mastering, also the one that is loaded ahead. */
    var tone = SoundSettings() { didSet { for item in [playing, following] { item?.engine?.set(tone.numbers) } } }
    /** What was measured of the song that plays. */
    var look: [Float]? { playing?.engine?.look }
    private var watching: [Any] = [], itemWatch: [NSKeyValueObservation] = []
    private var pausedByCall = false

    init(next: @escaping () -> Void, previous: @escaping () -> Void) {
        player.actionAtItemEnd = .advance
        watching.append(player.observe(\.timeControlStatus) { _, _ in Task { @MainActor [weak self] in self?.changed() } })
        let center = NotificationCenter.default
        watching.append(center.addObserver(forName: AVPlayerItem.didPlayToEndTimeNotification, object: nil, queue: .main) { [weak self] note in
            MainActor.assumeIsolated {
                guard let self, let item = note.object as? Entry, item === self.playing else { return }
                self.learn()
                let after = self.following
                self.playing = after
                self.following = nil
                self.watch(after)
                self.ended(after != nil)
            }
        })
        watching.append(center.addObserver(forName: AVPlayerItem.failedToPlayToEndTimeNotification, object: nil, queue: .main) { [weak self] note in
            MainActor.assumeIsolated { if let item = note.object as? Entry, item === self?.playing { self?.trouble(item) } }
        })
        #if os(iOS)
        Self.loud()
        watching.append(center.addObserver(forName: AVAudioSession.interruptionNotification, object: nil, queue: .main) { [weak self] note in
            MainActor.assumeIsolated {
                guard let self, let kind = note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt else { return }
                if kind == AVAudioSession.InterruptionType.began.rawValue { self.pausedByCall = self.wanted; self.pause() }
                else if self.pausedByCall, AVAudioSession.InterruptionOptions(rawValue: note.userInfo?[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0).contains(.shouldResume) { self.resume() }
            }
        })
        watching.append(center.addObserver(forName: AVAudioSession.routeChangeNotification, object: nil, queue: .main) { [weak self] note in
            MainActor.assumeIsolated { if note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt == AVAudioSession.RouteChangeReason.oldDeviceUnavailable.rawValue { self?.pause() } }
        })
        #endif
        let remote = MPRemoteCommandCenter.shared()
        func on(_ command: MPRemoteCommand, _ run: @escaping @MainActor (MPRemoteCommandEvent) -> Void) { command.addTarget { event in MainActor.assumeIsolated { run(event) }; return .success } }
        on(remote.playCommand) { [weak self] _ in self?.resume() }
        on(remote.pauseCommand) { [weak self] _ in self?.pause() }
        on(remote.togglePlayPauseCommand) { [weak self] _ in self.map { $0.wanted ? $0.pause() : $0.resume() } }
        on(remote.nextTrackCommand) { _ in next() }
        on(remote.previousTrackCommand) { _ in previous() }
        on(remote.changePlaybackPositionCommand) { [weak self] event in if let to = event as? MPChangePlaybackPositionCommandEvent { self?.seek(to.positionTime) } }
    }

    private var playing: Entry?, following: Entry?
    private(set) var wanted = false
    var waiting: Bool { wanted && player.timeControlStatus == .waitingToPlayAtSpecifiedRate }
    var position: Double { let t = player.currentTime().seconds; return t.isFinite && playing != nil ? max(t, 0) : 0 }
    var length: Double { let t = playing?.duration.seconds ?? 0; return t.isFinite ? t : 0 }

    private func entry(_ song: Song, plain: Bool = false) -> Entry? {
        let file = here(song)
        guard let url = file ?? Site.address(song.link) else { return nil }
        // Apple's player guesses the length of the site's Ogg files wrong unless it is told what they are
        var options: [String: Any] = file == nil ? ["AVURLAssetHTTPHeaderFieldsKey": ["User-Agent": Site.agent]] : [:]
        if file.map({ $0.pathExtension == "ogg" }) ?? song.link.hasPrefix("/stream/"), !plain { options[AVURLAssetOverrideMIMETypeKey] = "audio/ogg" }
        let item = Entry(asset: AVURLAsset(url: url, options: options), automaticallyLoadedAssetKeys: nil)
        item.song = song
        item.file = file
        item.plain = plain
        item.engine = Engine(tone.numbers, known: looks.of(song))
        return item
    }
    /** Puts the engine in between. Without it the song still plays, as the file is. */
    private func dress(_ item: Entry) async {
        guard let track = try? await item.asset.loadTracks(withMediaType: .audio).first, let tap = item.engine?.tap() else { return }
        let way = AVMutableAudioMixInputParameters(track: track), mix = AVMutableAudioMix()
        way.audioTapProcessor = tap
        mix.inputParameters = [way]
        item.audioMix = mix
    }
    private func learn() { if let playing { looks.learn(playing.song, playing.engine?.look, length) } }
    private func watch(_ item: Entry?) {
        itemWatch = item.map { item in [
            item.observe(\.status, options: .initial) { [weak self] item, _ in let bad = item.status == .failed; Task { @MainActor in if bad { self?.trouble(item) } else { self?.changed() } } },
            item.observe(\.duration) { [weak self] _, _ in Task { @MainActor in self?.changed() } },
        ] } ?? []
    }

    /** Not every /stream/ file is Ogg, and a connection can drop: try again plainly, then twice more, from where it stopped. */
    private func trouble(_ item: Entry) {
        guard item === playing, let fresh = entry(item.song, plain: true) else { return }
        guard item.tries < 3 else { return failed() }
        let at = position
        fresh.tries = item.tries + 1
        playing = nil
        Task {
            if item.plain { try? await Task.sleep(for: .seconds(item.tries)) }
            guard playing == nil else { return }
            put(fresh, at: at)
        }
    }
    private func put(_ item: Entry, at: Double = 0) {
        learn()
        player.removeAllItems()
        following = nil
        playing = item
        watch(item)
        if wanted { player.play() }
        changed()
        Task {
            await dress(item) // first, so that no song starts without its sound
            guard item === playing, player.canInsert(item, after: nil) else { return }
            player.insert(item, after: nil)
            if at > 1 { seek(at) }
            if let following, player.canInsert(following, after: item) { player.insert(following, after: item) }
            if wanted { player.play() }
            changed()
        }
    }

    #if os(iOS)
    /** Heard with the ringer off too. Asked again every time: the editor's page can change it. */
    private static func loud() { try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .default, policy: .longFormAudio) }
    #endif

    func play(_ song: Song) {
        guard let item = entry(song) else { return failed() }
        wanted = true
        #if os(iOS)
        Self.loud()
        try? AVAudioSession.sharedInstance().setActive(true)
        #endif
        put(item)
    }
    /** Another file for the song that plays, from `at` seconds on. */
    func swap(_ song: Song, at: Double) { if let item = entry(song) { put(item, at: at) } }
    /** Loads the following song ahead. */
    func follow(_ song: Song?) {
        guard let playing, following?.song != song || following?.file != song.flatMap(here) else { return }
        if let following { player.remove(following) }
        following = song.flatMap { entry($0) }
        guard let following else { return }
        following.preferredForwardBufferDuration = 20
        if player.items().contains(playing) { player.insert(following, after: playing) }
        Task { await dress(following) }
    }
    func pause() { wanted = false; player.pause(); changed() }
    func resume() {
        guard let playing else { return }
        pausedByCall = false
        wanted = true
        #if os(iOS)
        Self.loud()
        try? AVAudioSession.sharedInstance().setActive(true)
        #endif
        if playing.status == .failed { playing.tries = 0; trouble(playing) } else { player.play() }
        changed()
    }
    func seek(_ to: Double) { player.seek(to: CMTime(seconds: to, preferredTimescale: 1000), toleranceBefore: .zero, toleranceAfter: .zero) { _ in Task { @MainActor [weak self] in self?.changed() } } }
}
