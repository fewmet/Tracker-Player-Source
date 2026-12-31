import AVFoundation
import Core
import Master

/** LabBand's mastering and the equalizer (Core/Sources/Master), for one song. The player hands it the sound just before it is heard. */
final class Engine: @unchecked Sendable {
    private let memory = UnsafeMutableRawPointer.allocate(byteCount: Int(tp_size()), alignment: 16)
    private var master: OpaquePointer { OpaquePointer(memory) }
    /** Settings come from the screen while the player may be starting the engine. */
    private let lock = NSLock()
    private var settings: [Float], known: [Float]?
    private var rate = 0.0, step = 1, apart = false, floats = false

    init(_ settings: [Float], known: [Float]?) { self.settings = settings; self.known = known }
    deinit { memory.deallocate() }

    func set(_ new: [Float]) { lock.withLock { settings = new; if rate > 0 { tp_set(master, new) } } }
    /** What was measured so far. */
    var look: [Float]? { lock.withLock { if rate == 0 { return nil }; var out = [Float](repeating: 0, count: 8); tp_look(master, &out); return out } }

    private func prepare(_ sound: AudioStreamBasicDescription) {
        lock.withLock {
            step = Int(sound.mChannelsPerFrame)
            apart = sound.mFormatFlags & kAudioFormatFlagIsNonInterleaved != 0
            floats = sound.mFormatFlags & kAudioFormatFlagIsFloat != 0 && sound.mBitsPerChannel == 32
            if rate == sound.mSampleRate { return } // a seek: what was heard of the song still counts
            rate = sound.mSampleRate
            tp_start(master, Float(rate))
            tp_set(master, settings)
            tp_song(master, known)
        }
    }
    private func run(_ list: UnsafeMutablePointer<AudioBufferList>, _ frames: Int) {
        guard floats, frames > 0 else { return }
        let sides = UnsafeMutableAudioBufferListPointer(list)
        guard let left = sides.first?.mData?.assumingMemoryBound(to: Float.self) else { return }
        if apart { tp_run(master, left, sides.count > 1 ? sides[1].mData!.assumingMemoryBound(to: Float.self) : left, Int32(frames), 1) }
        else { tp_run(master, left, step > 1 ? left + 1 : left, Int32(frames), Int32(step)) }
    }

    /** Holds on to the engine until the player is done with it. */
    func tap() -> MTAudioProcessingTap? {
        var calls = MTAudioProcessingTapCallbacks(
            version: kMTAudioProcessingTapCallbacksVersion_0, clientInfo: Unmanaged.passRetained(self).toOpaque(),
            init: { _, info, storage in storage.pointee = info },
            finalize: { Unmanaged<Engine>.fromOpaque(MTAudioProcessingTapGetStorage($0)).release() },
            prepare: { tap, _, sound in Unmanaged<Engine>.fromOpaque(MTAudioProcessingTapGetStorage(tap)).takeUnretainedValue().prepare(sound.pointee) },
            unprepare: nil,
            process: { tap, frames, _, list, got, flags in
                guard MTAudioProcessingTapGetSourceAudio(tap, frames, list, flags, nil, got) == noErr else { got.pointee = 0; return }
                Unmanaged<Engine>.fromOpaque(MTAudioProcessingTapGetStorage(tap)).takeUnretainedValue().run(list, got.pointee)
            })
        var made: MTAudioProcessingTap?
        if MTAudioProcessingTapCreate(kCFAllocatorDefault, &calls, kMTAudioProcessingTapCreationFlag_PostEffects, &made) != noErr { Unmanaged.passUnretained(self).release(); return nil }
        return made
    }
}

/** What earlier plays measured, so that a song starts at the right loudness the next time. */
@MainActor final class Looks {
    private let file = URL.applicationSupportDirectory.appending(path: "Tracker Player/sound.json")
    private lazy var all: [String: [Double]] = (parseJSON(try? String(contentsOf: file, encoding: .utf8)) as? [String: [NSNumber]] ?? [:]).compactMapValues { $0.count == 8 ? $0.map(\.doubleValue) : nil }
    func of(_ song: Song) -> [Float]? { all[song.key]?.map(Float.init) }
    func learn(_ song: Song, _ look: [Float]?, _ seconds: Double) {
        guard let look, look.allSatisfy(\.isFinite), look[0] > -50, SoundSettings.enough(Double(look[7]), of: seconds), Double(look[7]) > (all[song.key]?[7] ?? 0) + 5 else { return }
        if all.count > 5000 { all.removeAll() }
        all[song.key] = look.map { (Double($0) * 1000).rounded() / 1000 }
        try? jsonText(all).write(to: file, atomically: true, encoding: .utf8)
    }
}
