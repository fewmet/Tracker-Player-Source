use serde_json::Value;

/// A pattern that is prepared the first time it is used.
macro_rules! re {
    ($text:expr) => {{
        static MADE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new($text).unwrap());
        &*MADE
    }};
}
pub(crate) use re;

/// Text of a field, also when the site wrote a number.
pub fn field(value: &Value, key: &str) -> String {
    match &value[key] {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

pub trait Text {
    /// Without the spaces around it, as a browser counts them.
    fn trimmed(&self) -> &str;
    /// Every run of spaces as one.
    fn one_spaced(&self) -> String;
    /// How long a browser says it is.
    fn units(&self) -> usize;
    fn cut_lines(&self) -> Vec<String>;
}
impl Text for str {
    fn trimmed(&self) -> &str { self.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}') }
    fn one_spaced(&self) -> String { re!(r"[\s\x{feff}]+").replace_all(self, " ").into_owned() }
    fn units(&self) -> usize { self.encode_utf16().count() }
    fn cut_lines(&self) -> Vec<String> { self.replace("\r\n", "\n").split('\n').map(Into::into).collect() }
}

/// Letters and their accents apart. [plainer] also turns fancy letters into plain ones.
pub fn decomposed(text: &str, plainer: bool) -> String {
    use windows::Win32::Globalization::{NormalizationD, NormalizationKD, NormalizeString};
    if text.is_ascii() {
        return text.into();
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut out = vec![0; wide.len() * 18 + 16]; // the longest any letter gets
    let n = unsafe { NormalizeString(if plainer { NormalizationKD } else { NormalizationD }, &wide, Some(&mut out)) };
    if n > 0 { String::from_utf16_lossy(&out[..n as usize]) } else { text.into() }
}

/// When a song counts as heard, in seconds: half of it, but never before 20 seconds nor after 4 minutes.
pub fn scrobble_at(length: f64) -> f64 {
    if length > 0.0 { (length / 2.0).clamp(20.0, 240.0) } else { 20.0 }
}
/// "2:03" in seconds, 0 when it is not a length.
pub fn track_seconds(text: &str) -> u32 {
    let clean = text.replacen('+', "", 1);
    let parts: Option<Vec<u32>> = clean.trimmed().split(':').map(|part| if part.trimmed().is_empty() { Some(0) } else { part.trimmed().parse().ok() }).collect();
    parts.filter(|p| (2..=3).contains(&p.len())).map_or(0, |p| p.iter().fold(0, |sum, n| sum * 60 + n))
}
pub fn clock(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "0:00".into();
    }
    format!("{}:{:02}", seconds as u64 / 60, seconds as u64 % 60)
}
/// A number below [size], different every time.
pub fn random(size: usize) -> usize {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish() as usize % size.max(1)
}
pub fn shuffled<T>(mut list: Vec<T>) -> Vec<T> {
    for i in (1..list.len()).rev() {
        list.swap(i, random(i + 1));
    }
    list
}
