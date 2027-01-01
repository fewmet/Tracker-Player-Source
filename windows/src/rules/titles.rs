use super::{song::Song, text::{Text, re}};

pub struct TitlePart {
    pub id: &'static str,
    pub label: &'static str,
    pub note: &'static str,
    pub on: bool,
}
const fn part(id: &'static str, label: &'static str, note: &'static str, on: bool) -> TitlePart { TitlePart { id, label, note, on } }
pub const TITLE_PARTS: [TitlePart; 9] = [
    part("feat", "Features", "(feat. Artist)", true),
    part("with", "With", "(with Artist)", true),
    part("version", "Version number", "[V2]", true),
    part("tag", "Other tags", "[Clean], [Demo]", true),
    part("lead", "Artist in front", "Artist - Title, on other people's songs", true),
    part("prod", "Producers", "(prod. Producer)", false),
    part("ref", "Reference artist", "(ref. Artist)", false),
    part("alt", "Other names", "(Alternate title)", false),
    part("lists", "Use in song lists too", "Off: lists show everything the tracker says", false),
];

#[derive(Clone, PartialEq, Debug)]
pub struct TitleRules {
    /// in the order of TITLE_PARTS
    pub on: [bool; TITLE_PARTS.len()],
    pub hide_emoji: bool,
}
impl Default for TitleRules {
    fn default() -> Self { TitleRules { on: std::array::from_fn(|n| TITLE_PARTS[n].on), hide_emoji: false } }
}
impl TitleRules {
    pub fn shown(&self, id: &str) -> bool { TITLE_PARTS.iter().position(|part| part.id == id).is_some_and(|n| self.on[n]) }
}

const SYMBOLS: &str = r"\p{So}\x{2190}-\x{21FF}\x{25A0}-\x{25FF}\x{2B00}-\x{2BFF}\x{FE00}-\x{FE0F}\x{E000}-\x{F8FF}\x{1F000}-\x{1F0FF}\x{1F1E6}-\x{1F1FF}\x{1F200}-\x{1FAFF}\x{E0100}-\x{E01EF}\x{200D}\x{20E3}\x{203C}\x{2049}\x{2139}\x{3030}";
pub fn strip_emoji(text: &str) -> String {
    let kept = re!(r"[0-9#*]\x{FE0F}?\x{20E3}").replace_all(text, "");
    let kept = re!(&format!("[{SYMBOLS}]")).replace_all(&kept, "");
    let kept = re!(r"[\s\x{feff}]{2,}").replace_all(&kept, " ");
    let clean = re!(r"^[\s\x{feff}\-–—•|:,]+").replace(kept.trimmed(), "").trimmed().to_string();
    if clean.is_empty() { text.into() } else { clean }
}

/// The title, and the credit lines the tracker writes under it.
fn split_song_name(song: &Song) -> (String, String) {
    let lines: Vec<String> = song.name.cut_lines().iter().map(|l| l.trimmed().to_string()).filter(|l| !l.is_empty()).collect();
    let end = lines.iter().skip(1).position(|l| re!(r"(?i)^([(\[℗]|feat|ft\.|prod)").is_match(l)).map_or(lines.len(), |n| n + 1);
    (lines[..end].join(" "), lines[end..].join("\n"))
}

fn bracket_pieces(text: &str) -> Vec<&str> {
    let (mut pieces, mut from, mut i) = (Vec::new(), 0, 0);
    while i < text.len() {
        if matches!(text.as_bytes()[i], b'(' | b'[') {
            let mut depth = 0;
            let close = text.bytes().enumerate().skip(i).find(|(_, b)| {
                match b { b'(' | b'[' => depth += 1, b')' | b']' => depth -= 1, _ => return false }
                depth == 0
            });
            // otherwise it is never closed, so it is just text
            if let Some((close, _)) = close {
                if i > from { pieces.push(&text[from..i]); }
                pieces.push(&text[i..=close]);
                (from, i) = (close + 1, close);
            }
        }
        i += 1;
    }
    if from < text.len() { pieces.push(&text[from..]); }
    pieces
}

type Piece = (&'static str, String);
fn read_credit(text: &str) -> Option<Piece> {
    let one = text.one_spaced();
    let inner = one.trimmed();
    [
        ("feat", "feat.", re!(r"(?i)^(?:feat(?:uring|\.)?|ft\.?) (.+)$")),
        ("with", "with", re!(r"^(?:with |w/ ?|[Cc]ollaboration with )(.+)$")),
        ("prod", "prod.", re!(r"(?i)^prod(?:uced by|\.)? (.+)$")),
        ("ref", "ref.", re!(r"(?i)^ref\. ?(.+)$")),
    ].into_iter().find_map(|(id, word, pattern)| pattern.captures(inner).map(|found| (id, format!("({word} {})", &found[1]))))
}
fn bracketed(text: &str) -> Option<&str> {
    text.strip_prefix(['(', '['])?.strip_suffix([')', ']'])
}

fn title_pieces(song: &Song) -> Vec<Piece> {
    let (heading, credits) = split_song_name(song);
    let mut parts: Vec<Piece> = Vec::new();
    for piece in bracket_pieces(&heading) {
        let boxed = bracketed(piece);
        if boxed.is_some_and(|inner| re!(r"(?i)^[\s\x{feff}]*v[\s\x{feff}]?[0-9?]").is_match(inner)) { parts.push(("version", piece.into())); }
        else if let Some(credit) = boxed.and_then(read_credit) { parts.push(credit); }
        else if boxed.is_some() && piece.starts_with('[') { parts.push(("tag", piece.into())); }
        else if let Some(bare) = re!(r"(?i)^(.*\S)[\s\x{feff}]+((?:feat\.|ft\.|prod\.)[\s\x{feff}]*\S.*)$").captures(piece) {
            parts.push(("title", bare[1].into()));
            parts.push(read_credit(&bare[2]).unwrap_or(("title", bare[2].into())));
        } else { parts.push(("title", piece.into())); }
    }
    for piece in bracket_pieces(&credits) {
        if let Some(inner) = bracketed(piece) {
            parts.push(read_credit(inner).unwrap_or_else(|| ("alt", format!("({})", inner.one_spaced().trimmed()))));
        } else {
            for line in piece.cut_lines().iter().map(|l| l.trimmed()).filter(|l| !l.is_empty()) {
                let bare = line.strip_prefix('(').unwrap_or(line);
                let bare = bare.strip_suffix(')').unwrap_or(bare);
                parts.push(read_credit(bare).unwrap_or(("other", line.into())));
            }
        }
    }
    parts
}

fn shown_text(text: &str, rules: &TitleRules) -> String { if rules.hide_emoji { strip_emoji(text) } else { text.into() } }

pub fn song_heading(song: &Song, rules: &TitleRules) -> String {
    let kept: Vec<String> = title_pieces(song).into_iter().filter(|(id, _)| *id == "title" || rules.shown(id)).map(|p| p.1).collect();
    let mut title = kept.join(" ").one_spaced().trimmed().to_string();
    if !rules.shown("lead") {
        // an emoji in front stays in front
        let mark = re!(&format!(r"^[\s{SYMBOLS}]*")).find(&title).map_or(0, |m| m.end());
        if let Some(lead) = re!(r"^([^(\[]+?[\s\x{feff}]+[-–—][\s\x{feff}]+)\S").captures(&title[mark..]) {
            title = format!("{}{}", &title[..mark], &title[mark + lead[1].len()..]);
        }
    }
    shown_text(if title.is_empty() { split_song_name(song).0 } else { title }.as_str(), rules)
}
/// For narrow places: when the title is long, its producers go on a line of their own.
pub fn split_heading(song: &Song, rules: &TitleRules) -> (String, String) {
    let title = song_heading(song, rules);
    let producers = title_pieces(song).iter().filter(|(id, _)| *id == "prod").map(|(_, text)| shown_text(bracketed(text).unwrap_or(text), rules)).collect::<Vec<_>>().join(", ");
    if !rules.shown("prod") || producers.is_empty() || title.units() <= 30 { return (title, String::new()); }
    let without = TitleRules { on: std::array::from_fn(|n| rules.on[n] && TITLE_PARTS[n].id != "prod"), ..rules.clone() };
    (song_heading(song, &without), producers)
}
/// What the heading leaves out, one credit a line.
pub fn song_credits(song: &Song, rules: &TitleRules) -> String {
    title_pieces(song).iter().filter(|(id, _)| *id == "other" || ["feat", "with", "prod", "ref", "alt"].contains(id) && !rules.shown(id))
        .map(|(_, text)| shown_text(text, rules)).collect::<Vec<_>>().join("\n")
}
/// Two lines for lists: what the tracker says, or the short heading when that setting is on.
pub fn list_title(song: &Song, rules: &TitleRules) -> (String, String) {
    if rules.shown("lists") {
        return (song_heading(song, rules), String::new());
    }
    let (title, rest) = split_song_name(song);
    (shown_text(&title, rules), shown_text(&rest.replace('\n', " "), rules))
}
/// The tags a saved file gets: title, producer line, and the file's name.
pub fn file_tags(song: &Song) -> (String, String, String) {
    let producer = re!(r"(?i)\((prod\.[^)]*)\)\s*$");
    let clean = strip_emoji(&song.name);
    let whole = clean.trimmed();
    let comment = producer.captures(whole).map_or(String::new(), |found| found[1].trimmed().into());
    let title = re!(r"[\s\-–—]+$").replace(&producer.replace(whole, ""), "").replace('\n', " ").trimmed().to_string();
    let title = if title.is_empty() { "song".into() } else { title };
    let name = format!("{title} {}", if comment.is_empty() { String::new() } else { format!("({comment})") });
    let name = re!(r#"[\\/:*?"<>|\s]+"#).replace_all(&name, " ").trimmed().to_string();
    (title, comment, name)
}
