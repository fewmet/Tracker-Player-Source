use super::text::{Text, decomposed, field, re};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct Adlib { pub text: String, pub t: f64, after: Option<usize> }
#[derive(Clone, Debug)]
pub struct Row {
    pub t: f64,
    sung: f64,
    pub main: String,
    pub adlibs: Vec<Adlib>,
    pub words: Option<Vec<f64>>,
    pub end: f64,
    /// The words of the row, kept so following them costs nothing.
    pub texts: Vec<String>,
}
struct Line { t: f64, text: String }
#[derive(Clone)]
struct Heard {
    word: String,
    from: i64,
    to: i64,
    /// For words of timed lyrics, where only lines have a known moment: 2 opens a line, 1 is early in a line
    /// sung at a normal pace, 0 later in one, -1 can be anywhere.
    sure: i8,
}

/// Pulls the (ad-libs) out of a line.
fn split_adlibs(text: &str) -> (String, Vec<(String, f64, usize)>) {
    let bracket = re!(r"\([^()]*(?:\)|$)");
    let adlibs = bracket.find_iter(text).filter(|found| re!(r"[^()\s]").is_match(found.as_str())).map(|found| {
        let ahead = &text[..found.start()];
        let before = re!(r"\([^()]*\)").replace_all(ahead, " ").one_spaced();
        let before = before.trimmed();
        (found.as_str().to_string(), ahead.units() as f64 / text.units() as f64, if before.is_empty() { 0 } else { before.split(' ').count() })
    }).collect();
    let main = bracket.replace_all(text, " ").one_spaced();
    let main = re!(r" ([,.!?;:])").replace_all(&main, "$1");
    let main = re!(r"^[\s,.;:]+").replace(&main, "").trimmed().to_string();
    (main, adlibs)
}
fn rows_of(lines: &[Line]) -> Vec<Row> {
    let (mut rows, mut before): (Vec<Row>, bool) = (Vec::new(), false);
    for (i, line) in lines.iter().enumerate() {
        let (main, adlibs) = split_adlibs(&line.text);
        let next = lines.get(i + 1).map_or(f64::INFINITY, |l| l.t);
        let sung = (next - line.t).min(0.3 + line.text.units() as f64 * 0.065);
        let alone = main.is_empty() && !adlibs.is_empty() && before;
        let timed = adlibs.into_iter().map(|(text, at, after)| Adlib { text, t: line.t + at * sung, after: (!alone).then_some(after) });
        if alone {
            rows.last_mut().unwrap().adlibs.extend(timed);
        } else {
            rows.push(Row { t: line.t, sung, adlibs: timed.collect(), words: None, end: 0.0, texts: main.split(' ').map(Into::into).collect(), main: main.clone() });
        }
        before = !main.is_empty();
    }
    rows
}
fn text_rows(text: &str) -> Vec<Row> {
    let lines: Vec<Line> = text.cut_lines().iter().map(|l| l.trimmed()).filter(|l| !l.is_empty() && !re!(r"^\[.*\]$").is_match(l)).enumerate().map(|(n, l)| Line { t: n as f64, text: l.into() }).collect();
    let mut rows = rows_of(&lines);
    // an ad-lib that had a line to itself comes after every word of the line above
    for adlib in rows.iter_mut().flat_map(|r| &mut r.adlibs) {
        adlib.after.get_or_insert(usize::MAX);
    }
    rows
}

fn alike(a: &[u8], b: &[u8]) -> f64 {
    if a == b { return if a.len() > 3 { 2.0 } else { 1.3 }; }
    if a.len().min(b.len()) < 3 { return -1.0; }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut next = vec![i + 1];
        for (j, y) in b.iter().enumerate() {
            next.push((row[j + 1] + 1).min(next[j] + 1).min(row[j] + usize::from(x != y)));
        }
        row = next;
    }
    let same = 1.0 - row[b.len()] as f64 / a.len().max(b.len()) as f64;
    if same >= 0.75 { 1.0 } else if same >= 0.6 { 0.4 } else { -1.0 }
}
fn plain_word(word: &str) -> Vec<u8> {
    let mut text = decomposed(&word.to_lowercase(), true);
    if let Some(found) = re!(r"(in['’])(?:[^a-z]|$)").captures(&text).and_then(|c| c.get(1)).map(|m| m.range()) {
        text.replace_range(found, "ing");
    }
    text.bytes().filter(|b| b.is_ascii_digit() || b.is_ascii_lowercase()).collect()
}
/// Every different word once, and which of them each word is.
fn numbered(words: Vec<Vec<u8>>) -> (Vec<usize>, Vec<Vec<u8>>) {
    let (mut known, mut unique) = (HashMap::new(), Vec::new());
    let ids = words.into_iter().map(|word| *known.entry(word.clone()).or_insert_with(|| { unique.push(word); unique.len() - 1 })).collect();
    (ids, unique)
}
/// The heard word for each of the lyrics' words. [part]: only a stretch of the lyrics is sung, so what lies before and after it costs nothing.
fn find_words(words: &[&str], heard: &[Heard], part: bool) -> Vec<Option<Heard>> {
    let (a, a_words) = numbered(words.iter().map(|w| plain_word(w)).collect());
    let (b, b_words) = numbered(heard.iter().map(|h| plain_word(&h.word)).collect());
    // every pair of different words is compared once
    let mut known = vec![f64::NAN; a_words.len() * b_words.len()];
    let mut like = |i: usize, j: usize| -> f64 {
        let (x, y) = (a[i], b[j]);
        let at = x * b_words.len() + y;
        if known[at].is_nan() { known[at] = if a_words[x].is_empty() || b_words[y].is_empty() { -1.0 } else { alike(&a_words[x], &b_words[y]) }; }
        known[at]
    };
    let wide = b.len() + 1;
    let (mut score, mut step) = (vec![0f32; (a.len() + 1) * wide], vec![0u8; (a.len() + 1) * wide]);
    for i in 0..=a.len() {
        for j in 0..=b.len() {
            if j == 0 && (i == 0 || part) { continue; }
            let at = i * wide + j;
            let both = if i > 0 && j > 0 { score[at - wide - 1] as f64 + like(i - 1, j - 1) } else { f64::NEG_INFINITY };
            let up = if i > 0 { score[at - wide] as f64 - 0.12 } else { f64::NEG_INFINITY };
            let left = if j > 0 { score[at - 1] as f64 - 0.12 } else { f64::NEG_INFINITY };
            let best = both.max(up).max(left);
            step[at] = if both == best { 0 } else if up == best { 1 } else { 2 };
            score[at] = best as f32;
        }
    }
    let (mut found, mut spot, mut i, mut j): (Vec<Option<Heard>>, _, _, _) = (vec![None; a.len()], vec![0usize; a.len()], a.len(), b.len());
    if part {
        for n in 0..a.len() { if score[n * wide + b.len()] > score[i * wide + b.len()] { i = n; } }
    }
    while i > 0 && j > 0 {
        let step = step[i * wide + j];
        if step == 0 && like(i - 1, j - 1) > 0.0 { (found[i - 1], spot[i - 1]) = (Some(heard[j - 1].clone()), j); }
        if step != 2 { i -= 1; }
        if step != 1 { j -= 1; }
    }
    // a word only counts when its neighbours were heard around the same time. Slowly sung words
    // are far apart in time, but still come right after each other
    (0..found.len()).map(|at| {
        let hit = found[at].as_ref()?;
        let near = (at.saturating_sub(4)..=(at + 4).min(found.len() - 1)).filter(|o| *o != at && found[*o].as_ref().is_some_and(|h| {
            let (apart, far) = ((h.from - hit.from).abs(), o.abs_diff(at));
            apart <= 35 + 75 * far as i64 || spot[*o].abs_diff(spot[at]) <= far + 1 && apart <= 500 * far as i64
        })).count();
        (near >= 2).then(|| hit.clone())
    }).collect()
}

fn js_round(value: f64) -> i64 { (value + 0.5).floor() as i64 }

/// The timed lyrics of the cut nearest in length, as words with a moment each, like the heard ones.
fn timed_words(synced: &[(f64, String)], seconds: f64) -> Vec<Heard> {
    let Some((_, lrc)) = synced.iter().min_by(|a, b| (a.0 - seconds).abs().total_cmp(&(b.0 - seconds).abs())) else { return Vec::new() };
    let rows = rows_of(&parse_lrc(lrc));
    let mut words = Vec::new();
    for (n, row) in rows.iter().enumerate().filter(|(_, row)| !row.main.is_empty()) {
        let pace = row.sung * 100.0 / row.texts.len() as f64;
        let steady = rows.get(n + 1).is_some_and(|next| next.t - row.t <= row.sung * 1.5);
        for (i, word) in row.texts.iter().enumerate() {
            let at = |i: usize| js_round(row.t * 100.0 + i as f64 * pace);
            words.push(Heard { word: word.clone(), from: at(i), to: at(i + 1), sure: if i == 0 { 2 } else if !steady { -1 } else { i8::from(i < 3) } });
        }
    }
    words
}

/// How far the timed lyrics have to move at each word, None when that isn't clear, and whether both sides of the word say so.
fn moves(best: &[Option<Heard>], hits: &[Option<Heard>], line_of: &[usize], silent: &[bool]) -> Vec<(bool, Option<i64>)> {
    let near = |order: &mut dyn Iterator<Item = usize>| {
        let (mut last, mut at): (Vec<i64>, _) = (Vec::new(), vec![None; best.len()]);
        for i in order {
            if last.len() >= 2 {
                let mut sorted = last.clone();
                sorted.sort_unstable();
                at[i] = Some(sorted[last.len() / 2]);
            }
            if let (Some(heard), Some(hit)) = (&best[i], &hits[i]) && hit.sure > 0 && !silent[line_of[i]] {
                last.push(heard.from - hit.from);
                if last.len() > 3 { last.remove(0); }
            }
        }
        at
    };
    let (before, after) = (near(&mut (0..best.len())), near(&mut (0..best.len()).rev()));
    before.into_iter().zip(after).map(|pair| match pair {
        // another move on each side means that one of the two cuts has something extra in between
        (Some(a), Some(b)) => (true, ((a - b).abs() <= 150).then(|| js_round((a + b) as f64 / 2.0))),
        (a, b) => (false, a.or(b)),
    }).collect()
}
/// Lines nobody heard, or that were heard in the wrong place, get their moment from timed lyrics.
/// Those may be of another cut: they are moved by as much as the lines around are apart in the two.
fn fill_from_timed(best: &mut [Option<Heard>], words: &[&str], line_of: &[usize], mut silent: Vec<bool>, timed: &[Heard], sure: &[bool]) {
    let hits = find_words(words, timed, false);
    if keep_to_lines(best, &hits, line_of, sure) { return; }
    let wrong: Vec<usize> = moves(best, &hits, line_of, &silent).into_iter().enumerate().filter(|(i, step)| match (step, &best[*i], &hits[*i]) {
        ((true, Some(by)), Some(heard), Some(hit)) if hit.sure >= 0 => (heard.from - hit.from - by).abs() > if hit.sure > 0 { 100 } else { 150 },
        _ => false,
    }).map(|(i, _)| line_of[i]).collect();
    for line in wrong { silent[line] = true; }
    let step = moves(best, &hits, line_of, &silent);
    for i in 0..words.len() { if silent[line_of[i]] { best[i] = None; } }
    let (next, mut done) = (next_heard(best), -1);
    for i in 0..words.len() {
        if best[i].is_none() && let (Some(hit), Some(by)) = (&hits[i], step[i].1) && (silent[line_of[i]] || hit.sure == 2) {
            let from = hit.from + by;
            if from > done && from < next[i] { best[i] = Some(Heard { word: hit.word.clone(), from, to: (hit.to + by).min(next[i]), sure: 0 }); }
        }
        if let Some(hit) = &best[i] { done = hit.from; }
    }
}
/// When the timed lyrics run alongside the song from start to end, only moved by one amount, their lines say where a word can be.
/// What was heard outside its own line was heard at the wrong moment, unless both listens heard it there (sure).
fn keep_to_lines(best: &mut [Option<Heard>], hits: &[Option<Heard>], line_of: &[usize], sure: &[bool]) -> bool {
    let opens: Vec<(usize, &Heard)> = hits.iter().enumerate().filter_map(|(i, hit)| Some((i, hit.as_ref().filter(|hit| hit.sure == 2 && (i == 0 || line_of[i] != line_of[i - 1]))?))).collect();
    let apart: Vec<i64> = opens.iter().filter_map(|(i, hit)| Some(best[*i].as_ref()?.from - hit.from)).collect();
    let beside = |one: i64, list: &[i64]| list.iter().copied().filter(|other| (other - one).abs() <= 20).collect::<Vec<_>>();
    let mut most = Vec::new();
    for one in &apart { let now = beside(*one, &apart); if now.len() > most.len() { most = now; } }
    if most.len() < 6 || (most.len() as f64) < apart.len() as f64 * 0.4 { return false; }
    most.sort();
    let by = most[most.len() / 2];
    // lines in a row that agree on another amount: this is another cut, with something added or left out
    if apart.windows(5).any(|five| (five[0] - by).abs() > 40 && beside(five[0], five).len() == 5) { return false; }

    let (mut starts, mut first, mut end) = (HashMap::new(), HashMap::new(), HashMap::new());
    for (i, hit) in opens {
        let at = hit.from + by;
        if best[i].as_ref().is_none_or(|heard| !sure[i] && (heard.from - at).abs() > 60) { best[i] = Some(Heard { word: hit.word.clone(), from: at, to: hit.to + by, sure: 0 }); }
        if let Some(heard) = &best[i] { starts.insert(line_of[i], heard.from); }
    }
    for (i, line) in line_of.iter().enumerate() { first.entry(*line).or_insert(i); end.insert(*line, i + 1); }
    const FAST: i64 = 12; // nobody sings more words than one in this time
    let mut done = -1;
    for i in 0..best.len() {
        let (Some(at), line) = (best[i].as_ref().map(|heard| heard.from), line_of[i]) else { continue };
        let (from, to) = (starts.get(&line), starts.get(&(line + 1)));
        let outside = from.is_some_and(|from| at < from + (i - first[&line]) as i64 * FAST) || to.is_some_and(|to| at > to - (end[&line] - i) as i64 * FAST);
        let opener = i == first[&line] && from.is_some();
        if at < done || !opener && !sure[i] && outside { best[i] = None; } else { done = at; }
    }
    true
}
/// When the first heard word after each word starts.
fn next_heard(best: &[Option<Heard>]) -> Vec<i64> {
    let (mut next, mut at) = (vec![0; best.len()], i64::MAX);
    for i in (0..best.len()).rev() {
        next[i] = at;
        if let Some(hit) = &best[i] { at = hit.from; }
    }
    next
}

/// How long a word takes in this song, with the breaths between lines. In hundredths of a second.
fn pace_of(hits: &[Option<Heard>]) -> f64 {
    let (mut time, mut words, mut last) = (0, 0, None::<(usize, i64)>);
    for (i, hit) in hits.iter().enumerate() {
        let Some(hit) = hit else { continue };
        if let Some((n, at)) = last && hit.from - at <= 300 + 60 * (i - n) as i64 { time += hit.from - at; words += i - n; }
        last = Some((i, hit.from));
    }
    if words < 20 { 30.0 } else { (time as f64 / words as f64).clamp(15.0, 60.0) }
}

/// The listener can miss a whole verse that is sung. Words it did not hear count as missed, not as left out
/// of the song, when there is time to sing them and hardly anything else was heard in that time.
fn missed_there(size: usize, from: i64, to: i64, ears: &[Vec<Heard>], pace: f64) -> bool {
    size as f64 * pace * 0.8 <= to.saturating_sub(from) as f64 && ears.iter().all(|heard| (heard.iter().filter(|h| h.from >= from && h.to <= to).count() as f64) < size as f64 * 0.4)
}

/// A word or two heard by chance can leave the lines beside them no time at all: then those are not heard either.
fn drop_chance(best: &mut [Option<Heard>]) {
    let count = best.len() as i64;
    let mut i = 0;
    while i < count {
        if best[i as usize].is_some() { i += 1; continue; }
        let after = |best: &[Option<Heard>], n: i64| (n..count).find(|k| best[*k as usize].is_some()).unwrap_or(count);
        let (mut from, mut to) = (i - 1, after(best, i));
        let (size, next) = (to - i, to);
        let room = |best: &[Option<Heard>], a: i64, b: i64| (best[b as usize].as_ref().unwrap().from - if a < 0 { 0 } else { best[a as usize].as_ref().unwrap().to }) as f64 / (b - a - 1) as f64;
        let mut chance = Vec::new();
        while size >= 4 && from >= 0 && to < count && chance.len() < 8 && room(best, from, to) < 8.0 {
            let a = (0..from).rev().find(|k| best[*k as usize].is_some()).unwrap_or(-1);
            let b = after(best, to + 1);
            if b == count || room(best, a, to) >= room(best, from, b) { chance.push(from); from = a; } else { chance.push(to); to = b; }
        }
        if !chance.is_empty() && room(best, from, to) >= 8.0 { for one in chance { best[one as usize] = None; } }
        i = next.max(to) + 1;
    }
}

/// When each word of each line is sung (hundredths of a second, last one is the line's end), or None when the lyrics are not what is sung.
fn times_by_ear(lines: &[&str], ears: &[Vec<Heard>], timed: &[Heard]) -> Option<Vec<Vec<i64>>> {
    let split: Vec<Vec<&str>> = lines.iter().map(|l| if l.is_empty() { vec![] } else { l.split(' ').collect() }).collect();
    let words = split.concat();
    let line_of: Vec<usize> = split.iter().enumerate().flat_map(|(i, line)| line.iter().map(move |_| i)).collect();
    let hits = |list: &[Option<Heard>]| list.iter().flatten().count();
    let mut ranked: Vec<_> = ears.iter().map(|heard| find_words(&words, heard, false)).collect();
    ranked.sort_by_key(|list| std::cmp::Reverse(hits(list)));
    let mut ranked = ranked.into_iter();
    let mut best = ranked.next()?;
    let mut sure = vec![false; words.len()];
    if let Some(other) = ranked.next() {
        for i in 0..words.len() { sure[i] = matches!((&best[i], &other[i]), (Some(a), Some(b)) if (a.from - b.from).abs() <= 10); }
        let (next, mut done) = (next_heard(&best), -1);
        for i in 0..words.len() {
            if best[i].is_none() && let Some(hit) = &other[i] && hit.from > done && hit.from < next[i] { best[i] = Some(hit.clone()); }
            if let Some(hit) = &best[i] { done = hit.from; }
        }
    }
    // verses the listener missed say nothing about whether these are the words of this song
    let (whole_pace, mut missed, mut i) = (pace_of(&best), vec![false; words.len()], 0);
    while i < words.len() {
        let to = (i..words.len()).find(|n| best[*n].is_some()).unwrap_or(words.len());
        let (from, until) = (if i > 0 { best[i - 1].as_ref().map_or(0, |h| h.to) } else { 0 }, best.get(to).and_then(Option::as_ref).map_or(i64::MAX, |h| h.from));
        if to - i >= 12 && missed_there(to - i, from, until, ears, whole_pace) { missed[i..to].fill(true); }
        i = to + 1;
    }
    let (mut first, mut lines_hit, mut lines_missed, mut silent) = (0, 0, 0, Vec::new());
    for line in &split {
        let part = hits(&best[first..first + line.len()]) as f64 / line.len().max(1) as f64;
        if part >= 0.34 { lines_hit += 1; } else if !line.is_empty() && missed[first..first + line.len()].iter().all(|m| *m) { lines_missed += 1; }
        silent.push(!line.is_empty() && part < 0.25);
        first += line.len();
    }
    let (found, asked) = (hits(&best), missed.iter().filter(|m| !**m).count().max(1));
    if found < 12 && lines_missed > 0 || (found as f64 / asked as f64) < 0.4 || (lines_hit as f64 / (split.iter().filter(|l| !l.is_empty()).count() - lines_missed) as f64) < 0.55 { return None; }
    // several words at one moment: the listener knew the words there, but not when they were sung
    let heaped: Vec<usize> = (1..best.len().saturating_sub(1)).filter(|i| matches!((&best[i - 1], &best[*i], &best[i + 1]), (Some(a), Some(_), Some(b)) if b.from - a.from < 12)).collect();
    for i in heaped { best[i - 1..=i + 1].fill(None); }
    if !timed.is_empty() { fill_from_timed(&mut best, &words, &line_of, silent, timed, &sure); }
    drop_chance(&mut best);
    // words nobody heard go at the pace of this song at most
    let mut paces: Vec<i64> = (1..best.len()).filter(|i| line_of[*i] == line_of[i - 1]).filter_map(|i| Some(best[i].as_ref()?.from - best[i - 1].as_ref()?.from)).collect();
    paces.sort();
    let (pace, mut i) = (if paces.len() < 20 { 30.0 } else { paces[paces.len() / 2].clamp(15, 30) as f64 }, 0);
    let (mut starts, mut ends): (Vec<_>, Vec<_>) = best.iter().map(|h| (h.as_ref().map(|h| h.from), h.as_ref().map(|h| h.to))).unzip();
    while i < words.len() {
        if starts[i].is_none() {
            let to = (i..words.len()).find(|n| starts[*n].is_some()).unwrap_or(words.len());
            let found = starts.get(to).copied().flatten();
            let from = if i > 0 { ends[i - 1].unwrap().min(found.unwrap_or(i64::MAX)) as f64 } else { (found.unwrap_or(0) as f64 - (to - i) as f64 * pace).max(0.0) };
            // a missed verse has its breaths too
            let usual = if missed[i] && missed[to - 1] { whole_pace.max(pace) } else { pace };
            let each = found.map_or(usual, |at| ((at as f64 - from).max(0.0) / (to - i) as f64).min(usual));
            // words that open the next heard word's line wait for it, or that line would start in the pause before it
            let pause = found.map_or(0.0, |at| (at as f64 - from - (to - i) as f64 * each).max(0.0));
            for k in i..to {
                let at = from + if line_of.get(to) == Some(&line_of[k]) { pause } else { 0.0 };
                let round = |n: usize| Some(js_round(at + n as f64 * each));
                (starts[k], ends[k]) = (round(k - i), round(k - i + 1));
            }
            i = to - 1;
        }
        i += 1;
    }
    first = 0;
    Some(split.iter().map(|line| {
        let mut at: Vec<i64> = starts[first..first + line.len()].iter().map(|s| s.unwrap()).collect();
        first += line.len();
        if let Some(last) = at.last() { at.push(ends[first - 1].unwrap().max(*last)); }
        at
    }).collect())
}

/// Puts exact word times on the rows. False (and nothing changed) when the times are for other lyrics.
fn use_word_times(rows: &mut [Row], words: Option<&[Vec<i64>]>, at: Option<&[f64]>) -> bool {
    let Some(words) = words.filter(|w| w.len() == rows.len()) else { return false };
    if at.is_some_and(|at| at.len() < rows.len()) { return false; }
    let fits = rows.iter().enumerate().all(|(i, row)| at.is_none_or(|at| (row.t * 100.0 - at[i]).abs() <= 1.0) && words[i].len().saturating_sub(1) == if row.main.is_empty() { 0 } else { row.texts.len() });
    if !fits { return false; }
    let mut done = 0f64;
    for i in 0..rows.len() {
        let above = if i > 0 { rows[i - 1].t + 0.05 } else { 0.0 };
        let (row, times): (_, Vec<f64>) = (&mut rows[i], words[i].iter().map(|t| *t as f64 / 100.0).collect());
        let Some((&end, sung)) = times.split_last().filter(|(_, sung)| !sung.is_empty()) else {
            // an ad-lib on its own belongs to the line after it, so it doesn't light up through a long intro
            let next = words[i + 1..].iter().find(|line| line.len() > 1).map_or(0.0, |line| line[0] as f64 / 100.0 - 2.5);
            row.t = if at.is_none() { done.max(next) } else { row.t.max(done) };
            continue;
        };
        let was = row.t;
        row.t = (sung[0] - 0.05).max(above);
        for a in &mut row.adlibs {
            a.t = match a.after {
                None => a.t + row.t - was,
                Some(n) if n >= sung.len() => end,
                Some(0) => row.t,
                Some(n) => (sung[n - 1] + sung[n]) / 2.0,
            };
        }
        (row.words, row.end, done) = (Some(sung.to_vec()), end, end);
    }
    for i in (1..rows.len()).rev() { rows[i - 1].t = rows[i - 1].t.min(rows[i].t); }
    for i in 1..rows.len() {
        let (next, row) = (rows[i].t, &mut rows[i - 1]);
        for a in &mut row.adlibs { a.t = a.t.min(next - 0.3).max(row.t); }
    }
    true
}

fn parse_lrc(text: &str) -> Vec<Line> {
    let (mut lines, mut shift) = (Vec::new(), 0.0);
    for raw in text.cut_lines() {
        if let Some(offset) = re!(r"(?i)^\s*\[offset:\s*([+-]?[0-9]+)\s*\]").captures(&raw) {
            shift = offset[1].parse::<f64>().unwrap_or(0.0) / 1000.0;
            continue;
        }
        let line = re!(r"\[[0-9]+:[0-9.:]+\]|<[0-9]+:[0-9.:]+>").replace_all(&raw, " ").one_spaced();
        for found in re!(r"\[([0-9]+):([0-9]+(?:[.:][0-9]+)?)\]").captures_iter(&raw) {
            lines.push(Line { t: found[1].parse::<f64>().unwrap_or(0.0) * 60.0 + found[2].replace(':', ".").parse::<f64>().unwrap_or(0.0), text: line.trimmed().into() });
        }
    }
    if lines.iter().all(|l| l.text.is_empty()) { return Vec::new(); }
    lines.sort_by(|a, b| a.t.total_cmp(&b.t));
    for line in &mut lines { line.t -= shift; }
    lines
}

pub fn line_at(rows: &[Row], time: f64) -> Option<usize> {
    rows.iter().take_while(|row| row.t <= time).count().checked_sub(1)
}
/// How much of a row's words have been sung, counted in letters: 0 at its start, all of them at its end.
/// How far past its last word a line is, in lines: the light goes on to the end of the last letter.
pub fn beyond(row: &Row, time: f64) -> f64 { if row.words.is_some() { (time - row.end).max(0.0) } else { ((time - row.t) / (row.sung * 0.85) - 1.0).max(0.0) } }
pub fn letters(row: &Row, time: f64) -> f64 {
    let Some(words) = &row.words else { return ((time - row.t) / (row.sung * 0.85)).clamp(0.0, 1.0) * row.main.units() as f64 };
    let i = words.iter().rposition(|t| *t <= time).unwrap_or(0);
    let (next, long) = (words.get(i + 1), row.texts[i].units() as f64);
    let (room, takes) = ((next.unwrap_or(&row.end) - words[i]).max(0.04), 0.1 + long * 0.06);
    // runs on into the next word, and waits at the end of a word only when the voice really pauses
    let pauses = room > takes + 0.35;
    let through = ((time - words[i]) / if pauses { takes } else { room }).clamp(0.0, 1.0);
    row.texts[..i].iter().map(|t| t.units() as f64 + 1.0).sum::<f64>() + if pauses || next.is_none() { long } else { long + 1.0 } * if pauses { 1.0 - (1.0 - through).powi(2) } else { through }
}
/// The line is over and the next one is far off: it doesn't stay lit through a long instrumental.
pub fn rests(rows: &[Row], index: usize, time: f64) -> bool {
    rows.get(index).is_some_and(|row| row.words.is_some() && time > row.end + 2.0 && rows.get(index + 1).is_none_or(|next| next.t > row.end + 2.4))
}

#[derive(Default, Debug)]
pub struct Timed { pub rows: Vec<Row>, pub from_voice: bool, pub exact: bool }
/// Same order of trust as the site: heard word times first, then the timed file for this length.
pub fn time_lyrics(lyrics: &Value, seconds: f64, times: &Value) -> Timed {
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let synced: Vec<(f64, String)> = list(&lyrics["synced"]).iter().filter_map(|v| Some((v["duration"].as_f64()?, v["lrc"].as_str()?.into()))).collect();
    if let Some(ears) = ears_in(times) {
        let mut rows = text_rows(&field(lyrics, "lyrics"));
        let lines: Vec<&str> = rows.iter().map(|r| r.main.as_str()).collect();
        let by_ear = if rows.is_empty() { None } else { times_by_ear(&lines, &ears, &timed_words(&synced, seconds)) };
        if by_ear.is_some_and(|by_ear| use_word_times(&mut rows, Some(&by_ear), None)) { return Timed { rows, from_voice: true, exact: true }; }
    }
    let far = |v: &(f64, String)| (v.0 - seconds).abs();
    let near = synced.iter().filter(|v| seconds > 0.0 && far(v) <= 3.0).min_by(|a, b| far(a).total_cmp(&far(b)));
    let mut rows = near.map_or(Vec::new(), |v| rows_of(&parse_lrc(&v.1)));
    let words: Option<Vec<Vec<i64>>> = times["words"].as_array().map(|rows| rows.iter().map(|row| list(row).iter().filter_map(|t| Some(t.as_f64()? as i64)).collect()).collect());
    let at: Option<Vec<f64>> = times["at"].as_array().map(|at| at.iter().filter_map(Value::as_f64).collect());
    let exact = use_word_times(&mut rows, words.as_deref(), at.as_deref());
    Timed { rows, from_voice: false, exact }
}

fn ears_in(times: &Value) -> Option<Vec<Vec<Heard>>> {
    let word = |w: &Value| Some(Heard { word: w[0].as_str().unwrap_or("").into(), from: w[1].as_f64()? as i64, to: w[2].as_f64()? as i64, sure: 0 });
    Some(times["ears"].as_array()?.iter().map(|ear| ear.as_array().map_or(Vec::new(), |ear| ear.iter().filter_map(word).collect())).collect())
}

#[cfg(test)]
pub fn heard_times(text: &str, times: &Value) -> Option<Vec<Vec<i64>>> { times_by_ear(&text_rows(text).iter().map(|row| row.main.as_str()).collect::<Vec<_>>(), &ears_in(times)?, &[]) }

// which version's words

#[derive(Debug)]
pub struct Fitting { pub index: usize, pub text: String, pub score: f64 }
#[derive(Default)]
struct Block { lines: Vec<String>, words: Vec<String>, hits: usize, room: i64, unsung: bool, missed: bool }

fn words_of(line: &str) -> Vec<String> { text_rows(line).into_iter().filter(|row| !row.main.is_empty()).flat_map(|row| row.texts).collect() }

/// Lyrics as this file sings them: a verse of another version (nobody sings it here, and there is no time for it either) is left out.
/// None when they are not this song's words.
fn fit_lyrics(text: &str, heard: &[Heard], seconds: f64) -> Option<(String, f64)> {
    let (mut blocks, mut fresh): (Vec<Block>, _) = (Vec::new(), true);
    for line in text.cut_lines().iter().map(|line| line.trimmed()) {
        if line.is_empty() { fresh = true; continue; }
        if fresh || re!(r"^\[.*\]$").is_match(line) || blocks.last().is_some_and(|block| block.lines.len() >= 4) { blocks.push(Block::default()); }
        fresh = false;
        let block = blocks.last_mut()?;
        block.words.extend(words_of(line));
        block.lines.push(line.into());
    }
    let all: Vec<&str> = blocks.iter().flat_map(|block| &block.words).map(String::as_str).collect();
    let (total, hits) = (all.len(), find_words(&all, heard, false));
    let (pace, end) = (pace_of(&hits), (seconds * 100.0).max(heard.last().map_or(0, |h| h.to) as f64) as i64);
    let mut first = 0;
    for block in &mut blocks {
        let (from, size) = (first, block.words.len());
        first += size;
        block.hits = hits[from..first].iter().flatten().count();
        if size < 6 || block.hits as f64 / size as f64 >= 0.2 { continue; }
        let before = hits[..from].iter().flatten().next_back().map_or(0, |h| h.to);
        let after = hits[first..].iter().flatten().next().map_or(i64::MAX, |h| h.from);
        block.room = after.min(end) - before;
        block.unsung = (heard.iter().filter(|h| h.from >= before && h.to <= after).count() as f64) < size as f64 * 0.4;
    }
    // a line or two is more likely to have been misheard than to be missing
    let size = |list: &[Block]| list.iter().map(|block| block.words.len()).sum::<usize>();
    let (all, mut at) = (blocks.len(), 0);
    for run in blocks.chunk_by_mut(|a, b| a.unsung && b.unsung) {
        let (i, to) = (at, at + run.len());
        at = to;
        if !run[0].unsung { continue; }
        if size(run) < 30 { run.iter_mut().for_each(|block| block.unsung = false); continue; }
        // before the first and after the last heard words, as much as there is time for
        let (room, mut low, mut high) = (run[0].room as f64, 0, run.len());
        while low < high && size(&run[low..high]) as f64 * pace * 0.8 > room { if i == 0 { low += 1; } else if to == all { high -= 1; } else { high = low; } }
        for block in &mut run[low..high] { (block.unsung, block.missed) = (false, true); }
    }
    let kept: Vec<&Block> = blocks.iter().filter(|block| !block.unsung).collect();
    let (found, count) = (kept.iter().map(|b| b.hits).sum::<usize>() as f64, kept.iter().filter(|b| !b.missed).map(|b| b.words.len()).sum::<usize>());
    let covered = found / heard.len().max(1) as f64;
    let whole = (kept.len() == blocks.len() || covered >= 0.45)
        .then(|| (kept.iter().map(|b| b.lines.join("\n")).collect::<Vec<_>>().join("\n"), found / count.max(1) as f64 * covered));
    if heard.len() as f64 >= total as f64 * 0.6 { return whole; }
    let lines: Vec<&str> = blocks.iter().flat_map(|block| &block.lines).map(String::as_str).collect();
    match (fit_part(&lines, heard, seconds), whole) {
        (Some(part), Some(whole)) if whole.1 >= part.1 => Some(whole),
        (Some(part), _) => Some(part),
        (None, whole) => whole,
    }
}

/// A snippet or a partial leak: the stretch of the lyrics that is sung in it.
fn fit_part(lines: &[&str], heard: &[Heard], seconds: f64) -> Option<(String, f64)> {
    let (line_of, words): (Vec<usize>, Vec<String>) = lines.iter().enumerate().flat_map(|(i, line)| words_of(line).into_iter().map(move |word| (i, word))).unzip();
    let hits = find_words(&words.iter().map(String::as_str).collect::<Vec<_>>(), heard, true);
    let (a, b) = (hits.iter().position(Option::is_some)?, hits.iter().rposition(Option::is_some)?);
    let found = hits.iter().flatten().count();
    let (mut from, mut to) = (line_of[a], line_of[b]);
    let covered = found as f64 / heard.len() as f64;
    let sung = found as f64 / line_of.iter().filter(|line| (from..=to).contains(*line)).count() as f64;
    // lines that had the time to be sung before or after it may just not have been heard: they stay
    let (pace, end) = (pace_of(&hits) * 0.8, (seconds * 100.0).max(heard.last()?.to as f64));
    while from > 0 && (a - line_of.iter().position(|line| *line >= from - 1)?) as f64 * pace <= hits[a].as_ref()?.from as f64 { from -= 1; }
    while to + 1 < lines.len() && (line_of.iter().rposition(|line| *line <= to + 1)? - b) as f64 * pace <= end - hits[b].as_ref()?.to as f64 { to += 1; }
    (found >= 12 && covered >= 0.45 && sung >= 0.45).then(|| (lines[from..=to].join("\n"), sung * covered))
}

/// Lyrics laid over what was heard. `at` is the place among the heard words for each word of the lyrics.
struct Laid { lines: Vec<String>, words: Vec<String>, line_of: Vec<usize>, at: Vec<Option<usize>> }

impl Laid {
    fn new(lines: Vec<String>, heard: &[Heard]) -> Laid {
        let (line_of, words): (Vec<usize>, Vec<String>) = lines.iter().enumerate().flat_map(|(i, line)| words_of(line).into_iter().map(move |word| (i, word))).unzip();
        let at = places(&words, heard, false);
        Laid { lines, words, line_of, at }
    }
    fn count(&self) -> usize { self.at.iter().flatten().count() }
}

fn places(words: &[String], heard: &[Heard], part: bool) -> Vec<Option<usize>> {
    let mut rest = heard.iter().enumerate();
    find_words(&words.iter().map(String::as_str).collect::<Vec<_>>(), heard, part).into_iter()
        .map(|hit| hit.and_then(|hit| rest.find(|(_, one)| one.from == hit.from && one.to == hit.to && one.word == hit.word)).map(|(i, _)| i)).collect()
}

/// The lines that are sung in this piece and how many words they have, or None.
fn sung_in<'a>(known: &'a Laid, piece: &[Heard]) -> Option<(&'a [String], usize)> {
    struct Sung { line: usize, size: usize, at: Vec<usize> }
    let mut all: Vec<Sung> = Vec::new();
    for (&line, at) in known.line_of.iter().zip(places(&known.words, piece, true)) {
        if all.last().is_none_or(|one| one.line != line) { all.push(Sung { line, size: 0, at: Vec::new() }); }
        let one = all.last_mut()?;
        one.size += 1;
        one.at.extend(at);
    }
    let share = |one: &Sung| one.at.len() as f64 / one.size as f64;
    let (mut first, mut last) = (all.iter().position(|one| share(one) >= 0.5)?, all.iter().rposition(|one| share(one) >= 0.5)?);
    // the line before or after can be half misheard: it belongs when its words are there to be sung
    let fits = |one: Option<&Sung>, spare: usize| one.is_some_and(|one| share(one) >= 0.3 && spare as f64 >= one.size as f64 * 0.6);
    if first > 0 && fits(all.get(first - 1), all[first].at[0]) { first -= 1; }
    if fits(all.get(last + 1), piece.len() - 1 - all[last].at.last()?) { last += 1; }
    let hits: Vec<usize> = all[first..=last].iter().flat_map(|one| one.at.iter().copied()).collect();
    let (found, size) = (hits.len() as f64, all[first..=last].iter().map(|one| one.size).sum::<usize>());
    (hits.len() >= 12 && found / size as f64 >= 0.5 && found / (hits.last()? - hits[0] + 1) as f64 >= 0.5)
        .then(|| (&known.lines[all[first].line..=all[last].line], size))
}

fn with_one_repeat(now: &Laid, known: &Laid, heard: &[Heard]) -> Option<Laid> {
    // the place in the lyrics and in what was heard, both one further so the start can be 0
    let mut marks = vec![(0, 0)];
    marks.extend(now.at.iter().enumerate().filter_map(|(i, at)| at.map(|at| (i + 1, at + 1))));
    marks.push((now.words.len() + 1, heard.len() + 1));
    for pair in marks.windows(2) {
        let ((before, from), (after, to)) = (pair[0], pair[1]);
        let free = to - from - 1;
        // words that were only misheard have lyrics waiting in the same place
        if free < 12 || (after - before - 1) as f64 > free as f64 * 0.4 { continue; }
        let place = if before > 0 { now.line_of[before - 1] + 1 } else { now.line_of.get(after - 1).copied().unwrap_or(now.lines.len()) };
        let mut start = from;
        for end in from + 1..to {
            // a long pause parts one stretch from the next
            if end < to - 1 && heard[end].from - heard[end - 1].to < 500 { continue; }
            let sung = if end - start >= 12 { sung_in(known, &heard[start..end]) } else { None };
            start = end;
            let Some((lines, size)) = sung else { continue };
            let next = Laid::new([&now.lines[..place], lines, &now.lines[place..]].concat(), heard);
            if next.count() as f64 - now.count() as f64 >= (size as f64 * 0.4).max(10.0) { return Some(next); }
        }
    }
    None
}

/// Some files play a part of the song again, which the lyrics have only once. Every stretch that was heard
/// but has no lines of its own gets a copy of the lines that are sung in it.
fn add_repeats(text: &str, heard: &[Heard]) -> String {
    let known = Laid::new(text.split('\n').map(Into::into).collect(), heard);
    let mut now = None;
    // each round adds one stretch. No file repeats itself more often than this
    for _ in 0..8 {
        let Some(next) = with_one_repeat(now.as_ref().unwrap_or(&known), &known, heard) else { break };
        now = Some(next);
    }
    now.unwrap_or(known).lines.join("\n")
}

/// Which of these lyrics are sung in the file the times were heard in, or None when none are.
pub fn choose_lyrics(texts: &[&str], times: &Value, seconds: f64) -> Option<Fitting> {
    let ears = ears_in(times)?;
    let mut best: Option<Fitting> = None;
    for (index, text) in texts.iter().enumerate() {
        let Some((text, score)) = fit_lyrics(text, ears.first()?, seconds) else { continue };
        if best.as_ref().is_some_and(|best| best.score >= score) { continue; }
        let rows = text_rows(&text);
        if times_by_ear(&rows.iter().map(|r| r.main.as_str()).collect::<Vec<_>>(), &ears, &[]).is_some() { best = Some(Fitting { index, text, score }); }
    }
    best.map(|best| Fitting { text: add_repeats(&best.text, &ears[0]), ..best })
}

/// What was heard, as lines: for a version nobody has written down.
pub fn heard_lyrics(times: &Value) -> String {
    let heard = ears_in(times).and_then(|ears| ears.into_iter().next()).unwrap_or_default();
    if heard.len() < 12 { return String::new(); }
    let (mut lines, mut line): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    for (i, word) in heard.iter().enumerate() {
        line.push(word.word.replace(['(', ')', '[', ']'], ""));
        let pause = heard.get(i + 1).map_or(i64::MAX, |next| next.from - word.to);
        if pause < 60 && !(line.len() >= 7 && pause >= 20) && line.len() < 12 { continue; }
        let text = std::mem::take(&mut line).into_iter().filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
        let mut letters = text.chars();
        if let Some(first) = letters.next() { lines.push(first.to_uppercase().chain(letters).collect()); }
    }
    lines.join("\n")
}

/// The words in the script Genius gives out for showing a song elsewhere. Empty when it holds none.
pub fn genius_lyrics(script: &str) -> String {
    let body = || {
        let packed = re!(r"JSON\.parse\('([\s\S]*?)'\)\)").captures(script)?;
        let html: String = serde_json::from_str(&re!(r"\\([\s\S])").replace_all(&packed[1], "$1")).ok()?;
        Some(re!(r#"rg_embed_body[^>]*>([\s\S]*?)<div class="rg_embed_footer"#).captures(&html)?[1].to_string())
    };
    let Some(body) = body() else { return String::new() };
    let text = re!(r"[\r\n]+").replace_all(&body, "");
    let text = re!(r"<br\s*/?>").replace_all(&text, "\n").replace("</p>", "\n\n");
    let mut text = re!(r"<[^>]*>").replace_all(&text, "").into_owned();
    for (name, mark) in [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&nbsp;", " ")] { text = text.replace(name, mark); }
    let text = re!(r"&#(x?)([0-9a-fA-F]+);").replace_all(&text, |found: &regex::Captures| {
        u32::from_str_radix(&found[2], if found[1].is_empty() { 10 } else { 16 }).ok().and_then(char::from_u32).map_or(String::new(), String::from)
    });
    text.replace("&amp;", "&").cut_lines().iter().map(|line| line.trimmed()).collect::<Vec<_>>().join("\n").trimmed().into()
}
