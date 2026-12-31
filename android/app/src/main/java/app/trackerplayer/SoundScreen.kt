package app.trackerplayer

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.*
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import app.trackerplayer.core.*
import kotlin.math.abs

private fun decibel(value: Double) = when { value == 0.0 -> "0"; value % 1 == 0.0 -> "%+d".format(value.toInt()); else -> "%+.1f".format(java.util.Locale.ROOT, value) }

/** The equalizer and the mastering. */
@Composable fun SoundScreen() {
    val nav = LocalNav.current
    val tone = model.tone
    val change = model::changeTone
    SetGroup("Mastering") {
        switched("Master every song", "Gives old leaks and finished songs the same full sound", tone.master) { change(model.tone.copy(master = it)) }
        if (tone.master) {
            row { Column(Modifier.padding(bottom = 12.dp)) {
                Rows().apply { picks("Style", "${tone.style}", SoundSettings.styles.indices.filter { it != SoundSettings.EXAMPLE || tone.other.isNotEmpty() }.map { "$it" to SoundSettings.styles[it].first }) { change(model.tone.copy(style = it.toInt())) } }.all.forEach { it() }
                Text(if (tone.style == SoundSettings.EXAMPLE) "Follows ${tone.otherName}" else SoundSettings.styles[tone.style].second, color = look.muted, style = type(14))
            } }
            slide("Intensity", tone.level, listOf("Light", "Normal", "Heavy")[(tone.level * 3).toInt().coerceAtMost(2)]) { change(model.tone.copy(level = it)) }
            fun part(value: Double) = decibel(Math.round((value - .5) * 24) / 2.0) + " dB"
            slide("Low", tone.low, part(tone.low)) { change(model.tone.copy(low = it)) }
            slide("Middle", tone.mid, part(tone.mid)) { change(model.tone.copy(mid = it)) }
            slide("High", tone.high, part(tone.high)) { change(model.tone.copy(high = it)) }
            switched("Same loudness", "No more reaching for the volume between songs", tone.even) { change(model.tone.copy(even = it)) }
            goes("Sound like the song that's on", if (tone.otherName.isEmpty()) "Every song then follows it as closely as it can" else "Now following ${tone.otherName}", "sound-like") { if (!model.followSound()) nav.sheet = null }
        }
    }
    SetGroup("Equalizer") {
        switched("Equalizer", "Pull the bars, or start from a preset", tone.eq) { change(model.tone.copy(eq = it)) }
        val all = SoundSettings.presets + tone.own
        picks("Preset", tone.preset, (if (tone.preset.isEmpty()) listOf("" to "Your own") else emptyList()) + all.map { it.name to it.name }) { name -> all.find { it.name == name }?.let { change(model.tone.use(it)) } }
        row { Bars(tone, change) }
        row { Row(Modifier.fillMaxWidth().heightIn(min = 56.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            SmallPill("Save as preset", Modifier.testTag("save-preset")) { nav.sheet = null; nav.ask = Ask("Save Preset", button = "Save", value = "", hint = "Name") { typed ->
                val name = typed.trim().take(24)
                if (name.isEmpty() || SoundSettings.presets.any { it.name.equals(name, true) }) model.say("Pick another name for it.")
                else { change(model.tone.let { now -> now.copy(own = now.own.filter { it.name != name } + SoundSettings.Preset(name, now.bars), preset = name) }); nav.sheet = Sheet.Sound }
            } }
            if (tone.own.any { it.name == tone.preset }) SmallPill("Delete preset") { change(model.tone.let { now -> now.copy(own = now.own.filter { it.name != now.preset }, preset = "") }) }
            Spacer(Modifier.weight(1f))
            SmallPill("Reset") { change(model.tone.use(SoundSettings.presets[0])) }
        } }
    }
    val links = TextLinkStyles(SpanStyle(color = look.accent))
    Text(buildAnnotatedString {
        append("The files stay as they are. Only what you hear changes.\nMastering by ")
        withLink(LinkAnnotation.Url("https://github.com/Blueturboguy07/labband", links)) { append("LabBand") }
        append(", free software under the ")
        withLink(LinkAnnotation.Url("https://www.gnu.org/licenses/agpl-3.0.html", links)) { append("AGPL-3.0") }
        append(". ")
        withLink(LinkAnnotation.Url("https://github.com/fewmet/Tracker-Player-Source", links)) { append("Source code") }
        append(" of this app.")
    }, Modifier.padding(horizontal = 4.dp), look.muted, style = type(14))
}

private fun Rows.slide(name: String, value: Double, said: String, set: (Double) -> Unit) = row {
    Row(Modifier.fillMaxWidth().heightIn(min = 52.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Text(name, Modifier.width(72.dp), style = type(15, 500))
        Slider(name, value.toFloat(), 0f..1f, look.accent, Modifier.weight(1f).semantics { stateDescription = said }) { set(if (abs(it - .5) < .025) .5 else it.toDouble()) }
        Text(said, Modifier.width(62.dp), look.muted, style = type(14).copy(fontFeatureSettings = "tnum"), textAlign = TextAlign.End, maxLines = 1)
    }
}

/** Ten bars to pull up and down. */
@Composable private fun Bars(tone: SoundSettings, change: (SoundSettings) -> Unit) = Row(Modifier.fillMaxWidth().padding(vertical = 14.dp), Arrangement.spacedBy(2.dp)) {
    val tall = 176.dp
    val way = tall - 20.dp
    for (i in 0..9) {
        val value = tone.bars[i]
        Column(Modifier.weight(1f).testTag("bar-$i").clearAndSetSemantics {
            contentDescription = "${SoundSettings.hertz[i]} hertz"
            stateDescription = "${decibel(value)} decibels"
            progressBarRangeInfo = ProgressBarRangeInfo(value.toFloat(), -12f..12f, 23)
            setProgress { change(model.tone.pull(i, it.toDouble())); true }
        }, Arrangement.spacedBy(6.dp), Alignment.CenterHorizontally) {
            Text(decibel(value), color = if (value == 0.0) look.muted else look.text, style = type(12).copy(fontFeatureSettings = "tnum"), maxLines = 1, softWrap = false)
            Box(Modifier.fillMaxWidth().height(tall).pointerInput(i) {
                fun pull(y: Float) = change(model.tone.pull(i, 12 - (y - 10.dp.toPx()) / way.toPx() * 24.0))
                awaitEachGesture {
                    val down = awaitFirstDown()
                    down.consume() // or the page would scroll along
                    pull(down.position.y)
                    while (true) {
                        val at = awaitPointerEvent().changes.find { it.id == down.id } ?: break
                        if (!at.pressed) break
                        at.consume()
                        pull(at.position.y)
                    }
                }
            }, Alignment.Center) {
                Box(Modifier.width(5.dp).fillMaxHeight().background(Color.White.copy(alpha = .1f), CircleShape))
                Box(Modifier.size(13.dp, 1.dp).background(Color.White.copy(alpha = .22f)))
                Box(Modifier.offset(y = way * (-value / 48).toFloat()).size(5.dp, way * (abs(value) / 24).toFloat()).background(if (tone.eq) look.accent else look.dim, CircleShape))
                Box(Modifier.offset(y = way * (-value / 24).toFloat()).size(24.dp, 10.dp).background(if (tone.eq) look.text else look.dim, RoundedCornerShape(4.dp)))
            }
            Text(SoundSettings.hertz[i], color = look.muted, style = type(12), maxLines = 1, softWrap = false)
        }
    }
}
