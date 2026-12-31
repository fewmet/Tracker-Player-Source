import Core
import SwiftUI

/** The equalizer and the mastering. */
struct SoundScreen: View {
    @Environment(Nav.self) private var nav
    @Environment(\.look) private var look
    var body: some View {
        let tone = model.tone
        SetGroup("Mastering") {
            Switched(label: "Master every song", note: "Gives old leaks and finished songs the same full sound", on: tone.master) { on in change { $0.master = on } }.accessibilityIdentifier("master")
            if tone.master {
                VStack(alignment: .leading, spacing: 0) {
                    PickRow(label: "Style", value: "\(tone.style)", choices: SoundSettings.styles.enumerated().filter { $0.offset != SoundSettings.example || !tone.other.isEmpty }.map { ("\($0.offset)", $0.element.name) }) { style in change { $0.style = Int(style) ?? 0 } }
                    Text(tone.style == SoundSettings.example ? "Follows \(tone.otherName)" : SoundSettings.styles[tone.style].note).font(.system(size: 14)).foregroundStyle(look.soft58).padding(.bottom, 12)
                }
                slide("Intensity", tone.level, ["Light", "Normal", "Heavy"][min(Int(tone.level * 3), 2)]) { to in change { $0.level = to } }
                slide("Low", tone.low, decibel(tone.low)) { to in change { $0.low = to } }
                slide("Middle", tone.mid, decibel(tone.mid)) { to in change { $0.mid = to } }
                slide("High", tone.high, decibel(tone.high)) { to in change { $0.high = to } }
                Switched(label: "Same loudness", note: "No more reaching for the volume between songs", on: tone.even) { on in change { $0.even = on } }
                GoRow(label: "Sound like the song that's on", note: tone.otherName.isEmpty ? "Every song then follows it as closely as it can" : "Now following \(tone.otherName)") { if !model.followSound() { nav.sheet = nil } }.accessibilityIdentifier("sound-like")
            }
        }
        SetGroup("Equalizer") {
            Switched(label: "Equalizer", note: "Pull the bars, or start from a preset", on: tone.eq) { on in change { $0.eq = on } }.accessibilityIdentifier("equalizer")
            PickRow(label: "Preset", value: tone.preset, choices: (tone.preset.isEmpty ? [("", "Your own")] : []) + (SoundSettings.presets + tone.own).map { ($0.name, $0.name) }) { name in if let one = (SoundSettings.presets + tone.own).first(where: { $0.name == name }) { change { $0.use(one) } } }
            Bars().padding(.vertical, 14)
            HStack(spacing: 12) {
                SmallPill(text: "Save as preset") { nav.sheet = nil; nav.ask = Ask(title: "Save Preset", value: "", hint: "Name", button: "Save") { name in save(name) } } // a sheet would lie over the question
                if tone.own.contains(where: { $0.name == tone.preset }) { SmallPill(text: "Delete preset") { change { tone in tone.own.removeAll { $0.name == tone.preset }; tone.preset = "" } } }
                Spacer(minLength: 0)
                SmallPill(text: "Reset") { change { $0.use(SoundSettings.presets[0]) } }
            }.frame(minHeight: 56)
        }
        VStack(alignment: .leading, spacing: 4) {
            Text("The files stay as they are. Only what you hear changes.")
            Text("Mastering by [LabBand](https://github.com/Blueturboguy07/labband), free software under the [AGPL-3.0](https://www.gnu.org/licenses/agpl-3.0.html). [Source code](https://github.com/fewmet/Tracker-Player-Source) of this app.").tint(look.accent)
        }.font(.system(size: 14)).foregroundStyle(look.soft58).padding(.horizontal, 4)
    }
    private func change(_ change: (inout SoundSettings) -> Void) { change(&model.tone) }
    private func decibel(_ part: Double) -> String { let db = ((part - 0.5) * 24).rounded() / 2; return db == 0 ? "0 dB" : String(format: "%+g dB", db) }
    private func save(_ typed: String) {
        let name = String(typed.trimmingCharacters(in: .whitespaces).prefix(24))
        if name.isEmpty || SoundSettings.presets.contains(where: { $0.name.lowercased() == name.lowercased() }) { return model.say("Pick another name for it.") }
        change { tone in tone.own.removeAll { $0.name == name }; tone.own.append(.init(name: name, bars: tone.bars)); tone.preset = name }
        nav.sheet = .sound
    }
    private func slide(_ name: String, _ value: Double, _ said: String, _ set: @escaping (Double) -> Void) -> some View {
        HStack(spacing: 12) {
            Text(name).font(.system(size: 15, weight: .medium)).frame(width: 72, alignment: .leading)
            Slider(value: Binding(get: { value }, set: { set(abs($0 - 0.5) < 0.025 ? 0.5 : $0) })).tint(look.accent).accessibilityLabel(name).accessibilityValue(said)
            Text(said).font(.system(size: 14).monospacedDigit()).foregroundStyle(look.soft58).frame(width: 62, alignment: .trailing)
        }.frame(minHeight: 52)
    }
}

/** Ten bars to pull up and down. */
private struct Bars: View {
    @Environment(\.look) private var look
    private let tall: CGFloat = 176
    var body: some View {
        let tone = model.tone
        HStack(spacing: 2) {
            ForEach(0..<10, id: \.self) { i in
                let value = tone.bars[i]
                VStack(spacing: 6) {
                    Text(value == 0 ? "0" : String(format: "%+g", value)).font(.system(size: 12).monospacedDigit()).foregroundStyle(value == 0 ? look.soft58 : look.text)
                    ZStack {
                        Capsule().fill(.white.opacity(0.1)).frame(width: 5)
                        Rectangle().fill(.white.opacity(0.22)).frame(width: 13, height: 1)
                        Capsule().fill(tone.eq ? look.accent : look.dim).frame(width: 5, height: abs(value) / 12 * (tall - 20) / 2).offset(y: -value / 24 * (tall - 20) / 2)
                        RoundedRectangle(cornerRadius: 4).fill(tone.eq ? look.text : look.dim).frame(width: 24, height: 10).offset(y: -value / 12 * (tall - 20) / 2)
                    }.frame(maxWidth: .infinity).frame(height: tall).contentShape(.rect)
                        .gesture(DragGesture(minimumDistance: 0).onChanged { at in model.tone.pull(i, 12 - (at.location.y - 10) / (tall - 20) * 24) })
                    Text(SoundSettings.hertz[i]).font(.system(size: 12)).foregroundStyle(look.soft58)
                }
                .accessibilityElement(children: .ignore).accessibilityLabel("\(SoundSettings.hertz[i]) hertz").accessibilityValue("\(value.formatted()) decibels").accessibilityIdentifier("bar-\(i)")
                .accessibilityAdjustableAction { way in model.tone.pull(i, value + (way == .increment ? 1 : -1)) }
            }
        }
    }
}
