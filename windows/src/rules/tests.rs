//! Every rule must give the answer the site itself gave.

use super::{design::*, lyrics::*, path::*, queue::*, saved::*, song::*, text::*, titles::*};
use serde_json::{Value, json};
use std::{collections::{BTreeSet, HashSet}, io::Read, sync::{Arc, LazyLock}};

static SITE: LazyLock<Value> = LazyLock::new(|| {
    let mut text = String::new();
    flate2::read::GzDecoder::new(&include_bytes!("../../fixtures/site.json.gz")[..]).read_to_string(&mut text).unwrap();
    serde_json::from_str(&text).unwrap()
});
fn list(name: &str) -> Songs { SITE["lists"][name].as_array().unwrap().iter().cloned().map(Song::new).collect() }
fn keys(songs: &[Arc<Song>]) -> Value { songs.iter().map(|s| s.key.clone()).collect() }

#[test]
fn small_ones() {
    assert_eq!([0.0, 30.0, 100.0, 600.0].map(scrobble_at), [20.0, 20.0, 50.0, 240.0]);
    assert_eq!([clock(0.0), clock(125.9), clock(f64::NAN)], ["0:00", "2:05", "0:00"]);
}
#[test]
fn songs_and_eras() {
    for (name, check) in SITE["checks"].as_object().unwrap() {
        for (label, rules) in [("usual", ShowRules::default()), ("hidden", ShowRules { hide_snippets: true, hide_partial: true, ..Default::default() }), ("all", ShowRules { show_unavailable: true, ..Default::default() })] {
            let wanted = &check["settings"][label];
            let visible = rules.visible(&list(name));
            assert_eq!(wanted["visible"], keys(&visible), "{name} {label}");
            assert_eq!(wanted["playable"], visible.iter().filter(|s| rules.playable(s)).count());
            for (era, wanted) in eras_of(&visible).iter().zip(wanted["eras"].as_array().unwrap()) {
                assert_eq!([field(wanted, "era"), field(wanted, "text"), field(wanted, "more"), wanted["year"].as_i64().unwrap_or(0).to_string()], [era.name.clone(), era.count_text(), era.more().to_string(), era.year.to_string()]);
            }
        }
    }
}
#[test]
fn sorting_inside_an_era() {
    let songs = [["b", "Snippet", "Lossless", "0:30"], ["★ C", "OG File", "CD Quality", "2:00"], ["a", "Full", "High Quality", "3:10"], ["Ä2", "OG File", "Lossless", ""], ["d", "Rumored", "", "9:00"], ["e", "OG File", "CD Quality", "2:00"]]
        .map(|s| Song::new(json!({"name": s[0], "availableLength": s[1], "quality": s[2], "length": s[3], "era": "x"})));
    for (key, wanted) in [("tracker", "b★aÄde"), ("leak", "Ä★eabd"), ("quality", "Äb★ead"), ("length", "a★ebÄd"), ("name", "aÄb★de")] {
        assert_eq!(wanted, EraSort::of(key).sorted(&songs).iter().map(|s| s.name.chars().next().unwrap()).collect::<String>(), "{key}");
    }
    let mut queue = PlayQueue::default();
    queue.set_songs(&songs, ShowRules::default());
    queue.sort_era(EraSort::Leak);
    assert_eq!("Ä2", queue.play_all(&["x".into()], false).unwrap().name);
    queue.sort_era(EraSort::Name);
    assert_eq!("b", queue.items[0].song.name);
}
#[test]
fn songs_that_are_out_can_be_left_out() {
    let songs = [Song::new(json!({"name": "Power trip [V1]", "isOut": true})), Song::new(json!({"name": "Swerve"}))];
    let rules = ShowRules { hide_released: true, ..Default::default() };
    assert_eq!((1, false), (rules.visible(&songs).len(), rules.playable(&songs[0])));
    assert_eq!(2, ShowRules::default().visible(&songs).len());
}
#[test]
fn titles() {
    let rules = TitleRules::default();
    for (name, check) in SITE["checks"].as_object().unwrap() {
        for (song, wanted) in list(name).iter().zip(check["titles"].as_array().unwrap()) {
            assert_eq!(*wanted, json!([song_heading(song, &rules), song_credits(song, &rules), strip_emoji(&song.name), song.unavailable, track_seconds(&song.length)]), "{}", song.name);
        }
    }
    let long = TitleRules { on: std::array::from_fn(|n| TITLE_PARTS[n].on || TITLE_PARTS[n].id == "prod"), ..Default::default() };
    for (name, check) in SITE["checks"].as_object().unwrap() {
        for (song, wanted) in list(name).iter().zip(check["headings"].as_array().unwrap()) { assert_eq!(*wanted, json!(split_heading(song, &long)), "{}", song.name); }
    }
    let song = Song::new(json!({"name": "🏆 Yeat - Bak (feat. Lil Uzi)\n(prod. Bnyx/Nest)"}));
    let lead = TitleRules { on: std::array::from_fn(|n| ["lists"].contains(&TITLE_PARTS[n].id)), hide_emoji: true };
    assert_eq!(("Bak".to_string(), String::new()), list_title(&song, &lead));
    assert_eq!("Yeat - Bak (feat. Lil Uzi) (prod. Bnyx Nest)", file_tags(&song).2);
}
#[test]
fn search() {
    for (name, check) in SITE["checks"].as_object().unwrap() {
        let index = SearchIndex::new(&ShowRules::default().visible(&list(name)));
        for (query, wanted) in check["search"].as_object().unwrap() {
            let found = index.find(query);
            assert_eq!(*wanted, keys(&found[..found.len().min(60)]), "{name}: {query}");
        }
    }
}
#[test]
fn covers() {
    for (artist, saved) in SITE["covers"].as_object().unwrap() {
        let covers = Covers::new(&Links::new(&saved["found"]), &Links::new(&saved["hand"]));
        let moving = Links::new(&saved["moving"]);
        let eras = eras_of(&ShowRules::default().visible(&list(artist)));
        assert_eq!(eras.len(), saved["answers"].as_array().unwrap().len());
        for (era, wanted) in eras.iter().zip(saved["answers"].as_array().unwrap()) {
            assert_eq!(*wanted, json!([era.name, covers.of(&era.name, Some(&era.songs[0])), moving_cover(&moving, &era.name)]));
        }
    }
}
#[test]
fn words_in_time() {
    for saved in SITE["lyrics"].as_array().unwrap() {
        let (name, wanted) = (&saved["name"], &saved["answer"]);
        let timed = time_lyrics(&saved["lyrics"], saved["seconds"].as_f64().unwrap(), &saved["times"]);
        assert_eq!(json!([wanted["fromVoice"], wanted["exact"]]), json!([timed.from_voice, timed.exact]), "{name}");
        let rows = wanted["rows"].as_array().unwrap();
        assert_eq!(rows.len(), timed.rows.len(), "{name}");
        for (i, (row, mine)) in rows.iter().zip(&timed.rows).enumerate() {
            let near = |a: &Value, b: f64| assert!((a.as_f64().unwrap() - b).abs() < 0.001, "{name} row {i}: {a} {b}");
            assert_eq!(row["main"], mine.main, "{name}");
            near(&row["t"], mine.t);
            assert_eq!(row["words"].as_array().map(|w| w.iter().map(|t| t.as_f64().unwrap()).collect::<Vec<_>>()), mine.words, "{name} row {i}");
            assert_eq!(row["adlibs"].as_array().unwrap().len(), mine.adlibs.len());
            for (a, b) in row["adlibs"].as_array().unwrap().iter().zip(&mine.adlibs) {
                assert_eq!(a["text"], b.text);
                near(&a["t"], b.t);
            }
        }
        // following the words never goes back
        let mut last = (None, 0.0);
        for tenth in 0..(saved["seconds"].as_f64().unwrap() * 10.0) as u32 {
            let time = tenth as f64 / 10.0;
            let Some(at) = line_at(&timed.rows, time) else { continue };
            let sung = letters(&timed.rows[at], time);
            assert!(sung >= 0.0 && sung <= timed.rows[at].main.units() as f64 + 0.001 && (last.0 != Some(at) || sung >= last.1), "{name} {time}");
            last = (Some(at), sung);
        }
    }
}
/// IDGAF alone, with Ken Carson, with Drake and in part, a half-heard song, both HO TELs, two songs that play a part again, and three with a verse the listener missed (made by fixtures/versions.js in the phone apps' folder).
#[test]
fn every_version_gets_its_own_words() {
    let saved: Value = serde_json::from_str(include_str!("../../fixtures/versions.json")).unwrap();
    let names = ["geniusKen", "geniusHotel2", "drake", "hotel1", "die", "typez", "turnty", "rich", "narcoticz"];
    let texts = names.map(|name| saved["lyrics"][name].as_str().unwrap());
    for (name, answer) in saved["answers"].as_object().unwrap() {
        let times = json!({"ears": saved["ears"][name]});
        let seconds = saved["seconds"][name].as_f64().unwrap_or(0.0);
        let best = choose_lyrics(&texts, &times, seconds);
        assert_eq!(answer["best"].as_str(), best.as_ref().map(|b| names[b.index]), "{name}");
        assert_eq!(answer["text"], best.as_ref().map_or("", |b| &b.text), "{name}");
        assert!((answer["score"].as_f64().unwrap() - best.as_ref().map_or(0.0, |b| b.score)).abs() < 0.0001, "{name}");
        assert_eq!(answer["heard"], heard_lyrics(&times), "{name}");
        assert!(time_lyrics(&json!({"lyrics": best.map_or_else(|| heard_lyrics(&times), |b| b.text)}), 0.0, &times).from_voice, "{name}");
        assert_eq!(answer["times"], json!(heard_times(answer["text"].as_str().unwrap(), &times)), "{name}");
    }
    let words = genius_lyrics(saved["genius"]["script"].as_str().unwrap());
    assert_eq!(saved["genius"]["lines"], json!(words.split('\n').filter(|l| !l.is_empty()).collect::<Vec<_>>()));
    assert_eq!("", genius_lyrics("<!DOCTYPE html>"));
    assert!(choose_lyrics(&[""], &json!({"ears": saved["ears"]["open"]}), 0.0).is_none());
}
#[test]
fn shuffling_released_leaves_throwaways_out() {
    let songs = |kinds: &[&str]| -> Songs { kinds.iter().enumerate().map(|(n, kind)| Song::new(json!({"name": format!("s{n}"), "section": "Released", "era": "x", "type": kind, "link": format!("/stream/{n}")}))).collect() };
    let mut queue = PlayQueue::default();
    queue.set_songs(&songs(&["Album Track", "Hosted Throwaway", "Feature", "SoundCloud Throwaway"]), ShowRules::default());
    queue.play_all(&[], true);
    let names: BTreeSet<String> = queue.current.iter().chain(queue.items.iter().map(|i| &i.song)).map(|s| s.name.clone()).collect();
    assert_eq!(BTreeSet::from(["s0".to_string(), "s2".to_string()]), names);
    queue.play_all(&[], false);
    assert_eq!(3, queue.items.len());
    queue.set_songs(&songs(&["Hosted Throwaway", "Other"]), ShowRules::default());
    queue.play_all(&[], true);
    assert_eq!(1, queue.items.len());
}
#[test]
fn large_covers() {
    for (small, large) in [("/sheet-image?artist=ken&era=X&v=2", "/sheet-image?artist=ken&era=X&v=2&large=1"), ("https://a/600x600bb.jpg", "https://a/1200x1200bb.jpg"), ("https://a/b.png", "https://a/b.png"), ("", "")] { assert_eq!(large, large_cover(small)); }
}
#[test]
fn queue() {
    let all = list("ken");
    let playable: Songs = ShowRules::default().visible(&all).into_iter().filter(|s| s.unavailable.is_empty()).collect();
    let mut queue = PlayQueue::default();
    queue.set_songs(&all, ShowRules::default());
    assert_eq!(10, queue.items.len());
    let order = |queue: &PlayQueue| queue.items.iter().take(10).map(|i| i.song.key.clone()).collect::<Vec<_>>();
    let (third, before) = (queue.items[2].clone(), order(&queue));
    queue.remove(2);
    assert!(!queue.items.iter().any(|i| i.song == third.song));
    queue.restore(third, 2);
    assert_eq!(before, order(&queue));
    let era = playable[0].era.clone();
    let mut in_era: Songs = playable.iter().filter(|s| s.era == era).cloned().collect();
    let mut heard: Songs = queue.play_all(&[era.clone()], false).into_iter().collect();
    for _ in &in_era { heard.extend(queue.next()); }
    in_era.push(in_era[0].clone());
    assert_eq!(in_era, heard);
    // several picked eras: every song of theirs, and none of another
    let names: Vec<String> = playable.iter().map(|s| s.era.clone()).collect::<BTreeSet<_>>().into_iter().take(3).collect();
    let both: HashSet<String> = playable.iter().filter(|s| names.contains(&s.era)).map(|s| s.key.clone()).collect();
    let mut heard: HashSet<String> = queue.play_all(&names, true).iter().map(|s| s.key.clone()).collect();
    assert_eq!(Some("3 eras".to_string()), queue.era());
    for _ in 1..both.len() { heard.extend(queue.next().map(|s| s.key.clone())); }
    assert_eq!(both, heard);
    let unique: HashSet<String> = playable.iter().map(|s| s.key.clone()).collect();
    let mut heard: HashSet<String> = queue.play_all(&[], true).iter().map(|s| s.key.clone()).collect();
    for _ in 1..unique.len() { heard.extend(queue.next().map(|s| s.key.clone())); }
    assert_eq!(unique, heard);
    queue.play_all(&[era], false);
    queue.add(&playable[5], false);
    queue.play_all(&[], false);
    assert_eq!(playable[5], queue.items[0].song);
    queue.clear_manual();
    let three = playable[20..23].to_vec();
    let mut heard: Songs = queue.play_playlist("a", "A", &three, Some(&three[1]), Some(false)).into_iter().collect();
    heard.extend(queue.next());
    heard.extend(queue.next());
    assert_eq!(vec![three[1].clone(), three[2].clone(), three[0].clone()], heard);
    assert_eq!(Some(three[2].clone()), queue.previous(&[]));
    queue.next();
    assert!(queue.playlist.is_none() && !queue.items.is_empty());
}
#[test]
fn nothing_saved_is_ever_lost() {
    let one = |id: &str, songs: usize| json!({"id": id, "name": id, "songs": (0..songs).map(|n| json!({"name": n.to_string()})).collect::<Vec<_>>()});
    let all = |lists: &[Value]| Value::Array(lists.into()).to_string();
    let before = all(&[one("a", 0), one("b", 0), one("c", 0), one("d", 0), one("e", 0)]);
    // here: b deleted, c changed, d deleted, n new. elsewhere: a changed, d changed, e deleted, z new
    let (here, there) = (all(&[one("a", 0), one("c", 1), one("e", 0), one("n", 0)]), all(&[one("a", 2), one("b", 0), one("c", 0), one("d", 3), one("z", 0)]));
    assert_eq!(all(&[one("a", 2), one("c", 1), one("n", 0), one("d", 3), one("z", 0)]), both_changes(&here, &there, &before));
    let kept = |list: &[(&str, &str)]| -> Kept { list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() };
    let names = |list: &[&str]| -> HashSet<String> { list.iter().map(|k| k.to_string()).collect() };
    let a = all(&[one("a", 0)]);
    assert_eq!("[]", combine(&kept(&[("trackerPlaylists", &a)]), &kept(&[("trackerPlaylists", "[]")]), &names(&["trackerPlaylists"]), false, &kept(&[("trackerPlaylists", &a)]))["trackerPlaylists"]);

    let account = kept(&[("trackerPlaylists", r#"[{"id":"a","name":"Mine","songs":[{"name":"x","added":"by a newer site"}]}]"#), ("trackerPlaylists:ken", "[]"), ("trackerHideEmoji", "1")]);
    let mut device = account.clone();
    device.insert("trackerHideEmoji".into(), "0".into());
    assert_eq!(device, combine(&account, &device, &names(&["trackerHideEmoji"]), false, &Kept::new()));
    assert_eq!(account, combine(&account, &device, &HashSet::new(), false, &Kept::new()));
    let phone = kept(&[("trackerPlaylists", r#"[{"id":"b","name":"Phone","songs":[]},{"id":"c","name":"mine","songs":[]}]"#), ("trackerHideEmoji", "0"), ("trackerMixArtists", "[]")]);
    let both = combine(&account, &phone, &phone.keys().cloned().collect(), true, &Kept::new());
    let lists: Value = serde_json::from_str(&both["trackerPlaylists"]).unwrap();
    assert_eq!(json!(["Mine", "Phone"]), json!([lists[0]["name"], lists[1]["name"]]));
    assert_eq!("by a newer site", lists[0]["songs"][0]["added"]);
    assert_eq!(["1", "[]", "[]"], ["trackerHideEmoji", "trackerMixArtists", "trackerPlaylists:ken"].map(|k| both[k].as_str()));
    assert!(synced("trackerPlaylists:ken") && !synced("trackerVolume") && !synced("trackerPlaylists:"));
}
#[test]
fn customize() {
    let answers: Value = serde_json::from_str(include_str!("../../fixtures/design.json")).unwrap();
    for one in answers["colors"].as_array().unwrap() {
        let colors = |v: &Value| -> Colors { serde_json::from_value(v.clone()).unwrap() };
        let from = colors(&one["from"]);
        assert_eq!(colors(&one["to"]), readable(&from));
        assert_eq!(one["ink"], ink_on(&from.accent));
        assert_eq!(one["blend"], blend(&from.accent, &from.bg, 0.35));
    }
    for (i, one) in answers["states"].as_array().unwrap().iter().enumerate() {
        let mine = DESIGN.clean(&one["from"]);
        assert_eq!(serde_json::from_value::<State>(one["to"].clone()).unwrap(), mine, "{i}");
        assert_eq!(mine, DESIGN.clean(&serde_json::to_value(&mine).unwrap()), "read back {i}");
    }
    for theme in &DESIGN.themes {
        for slot in &DESIGN.slots {
            let base = DESIGN.base(&slot.id, None, theme);
            assert!(base.t == "style" || DESIGN.shape(base.v.as_ref().unwrap()).is_some(), "{} {}", theme.id, slot.id);
        }
    }
}
/// Every design here against every one in the account, with the answers of the site's own sync.
#[test]
fn meetings() {
    use super::design_sync::*;
    let all: Value = serde_json::from_str(include_str!("../../fixtures/design-sync.json")).unwrap();
    let now = all["now"].as_u64().unwrap();
    let cases = all["cases"].as_array().unwrap();
    assert!(cases.len() > 300);
    for (i, one) in cases.iter().enumerate() {
        let at = |list: &str, n: &Value| all[list][n.as_u64().unwrap() as usize].clone();
        let mut said = one["reply"].clone();
        if said["there"].is_u64() {
            said["design"] = at("designs", &said["there"]);
            if let Some(lyrics) = said.get("lyrics").cloned() { said["design"]["lyrics"] = lyrics; }
        }
        let sync: Sync = serde_json::from_value(at("syncs", &one["sync"])).unwrap();
        let mine = meet(&DESIGN.clean(&at("designs", &one["state"])), &sync, all["user"].as_str().unwrap(), one["own"] == true, Reply::read(&said).unwrap(), now);
        let mut lyrics: Lyrics = serde_json::from_value(all["device"].clone()).unwrap();
        if let Some(theirs) = &mine.lyrics { lyrics.take(theirs); }
        let to = &one["to"];
        assert_eq!(serde_json::from_value::<State>(to["state"].clone()).unwrap(), mine.state, "state {i}");
        assert_eq!(serde_json::from_value::<Sync>(to["sync"].clone()).unwrap(), mine.sync, "sync {i}");
        assert_eq!(serde_json::from_value::<Lyrics>(to["lyrics"].clone()).unwrap(), lyrics, "lyrics {i}");
        assert_eq!(to["send"], mine.send, "send {i}");
        assert_eq!(mine.state, DESIGN.clean(&upload(&mine.state, &lyrics, &mine.sync, now).0["design"]), "upload {i}");
    }
}
#[test]
fn paths() {
    // a circle out of two arcs: every point of it lies 10 from its middle
    let mut at = (0.0, 0.0);
    for step in svg_path("M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0z") {
        match step {
            Step::Move(x, y) => at = (x, y),
            Step::Curve([a, b, c, d, e, f]) => {
                for n in 1..=8 {
                    let t = n as f64 / 8.0;
                    let k = [(1.0 - t).powi(3), 3.0 * (1.0 - t).powi(2) * t, 3.0 * (1.0 - t) * t * t, t.powi(3)];
                    assert!((10.0 - (k[0] * at.0 + k[1] * a + k[2] * c + k[3] * e - 12.0).hypot(k[0] * at.1 + k[1] * b + k[2] * d + k[3] * f - 12.0)).abs() < 0.01);
                }
                at = (e, f);
            }
            _ => {}
        }
    }
    use Step::*;
    assert_eq!(vec![Move(1.0, 2.0), Line(4.0, 6.0), Line(4.0, 1.0), Line(0.0, 1.0), Close, Move(2.0, 3.0)], svg_path("m1 2 3,4V1H0z m1 1"));
    assert_eq!(svg_path("M0 0A5 5 0 0 1 10 0"), svg_path("M0 0a5 5 0 0110 0"));
    assert_eq!(vec![Move(0.0, 0.0), Curve([1.0, 1.0, 2.0, 1.0, 3.0, 0.0]), Curve([4.0, -1.0, 5.0, -1.0, 6.0, 0.0])], svg_path("M0 0C1 1 2 1 3 0S5-1 6 0"));
    // every drawing is read to its end and stays near its own box
    let drawings = DESIGN.slots.iter().flat_map(|s| s.shapes.iter().map(|d| (d.clone(), s.size))).chain(DESIGN.shapes.iter().flat_map(|s| s.shapes.iter().map(|d| (d.clone(), 24.0))))
        .chain(DESIGN.rings.values().chain([&DESIGN.bell]).map(|d| (Drawing { d: d.clone(), fill: true, stroke: 0.0, round: false, joined: false, even: None, m: None }, 24.0)));
    for (one, size) in drawings {
        let steps = svg_path(&one.d);
        assert_eq!(one.d.matches(['z', 'Z']).count(), steps.iter().filter(|s| **s == Close).count(), "{}", one.d);
        assert!(steps.len() > 1);
        let m = one.m.clone().unwrap_or(vec![1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        for step in steps {
            let (Move(x, y) | Line(x, y) | Curve([_, _, _, _, x, y])) = step else { continue };
            let (px, py) = (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
            assert!((-1.0..=size + 1.0).contains(&px) && (-1.0..=size + 1.0).contains(&py), "{px} {py} {}", one.d);
        }
    }
}
