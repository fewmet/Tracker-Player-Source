use super::{song::{EraSort, ShowRules, Song, Songs}, text::{random, re, shuffled}};
use std::{collections::{HashMap, HashSet}, sync::Arc};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Origin { Manual, Playlist, Auto }
#[derive(Clone, Debug)]
pub struct Item { pub song: Arc<Song>, pub origin: Origin }
const SIZE: usize = 10;

/// What plays next, with the site's rules. Knows nothing about sound: what must start now is handed back.
pub struct PlayQueue {
    pub items: Vec<Item>,
    pub current: Option<Arc<Song>>,
    pub shuffle: bool,
    /// The eras the music stays in; empty means all of them.
    pub eras: Vec<String>,
    pub era_sort: EraSort,
    pub playlist: Option<(String, String)>,
    pub mix: Songs,
    rules: ShowRules,
    visible: Songs,
    played: HashSet<String>,
    dismissed: HashSet<String>,
    back: Songs,
}
type Starts = Option<Arc<Song>>;

fn place(songs: &[Arc<Song>]) -> HashMap<&str, usize> { songs.iter().enumerate().map(|(n, s)| (s.key.as_str(), n)).collect() }

impl Default for PlayQueue {
    fn default() -> Self {
        PlayQueue { items: vec![], current: None, shuffle: true, eras: vec![], era_sort: EraSort::Tracker, playlist: None, mix: vec![], rules: ShowRules::default(), visible: vec![], played: HashSet::new(), dismissed: HashSet::new(), back: vec![] }
    }
}
impl PlayQueue {
    pub fn era(&self) -> Option<String> {
        if self.eras.len() > 1 { Some(format!("{} eras", self.eras.len())) } else { self.eras.first().cloned() }
    }
    /// Everything playable in the place the music comes from.
    fn pool(&self) -> Songs {
        let all = self.everything();
        if !self.shuffle || all.iter().any(|s| s.section != "Released") { return all; }
        // the Released tab also lists throwaways and the like, which never came out: only played when there is nothing else
        let out: Songs = all.iter().filter(|s| !re!("(?i)throwaway|production|other").is_match(&s.kind)).cloned().collect();
        if out.is_empty() { all } else { out }
    }
    fn everything(&self) -> Songs {
        let playable = |songs: &Songs| -> Songs { songs.iter().filter(|s| self.rules.playable(s)).cloned().collect() };
        if !self.mix.is_empty() { return playable(&self.mix); }
        let all = playable(&self.visible);
        let in_era: Songs = all.iter().filter(|s| self.eras.contains(&s.era)).cloned().collect();
        if in_era.is_empty() { all } else if self.eras.len() == 1 { self.era_sort.sorted(&in_era) } else { in_era }
    }
    fn only(&mut self, keep: &[Origin]) { self.items.retain(|item| keep.contains(&item.origin)); }

    /// Another tracker, section or setting: what was added by hand (or by a playlist) stays.
    pub fn set_songs(&mut self, list: &[Arc<Song>], rules: ShowRules) {
        self.rules = rules;
        self.visible = rules.visible(list);
        if self.mix.is_empty() { self.only(&[Origin::Manual, Origin::Playlist]); }
        self.dismissed.clear();
        self.fill();
    }
    pub fn leave_era(&mut self) { self.eras.clear(); }
    /// An era playing in order goes on in the new order.
    pub fn sort_era(&mut self, how: EraSort) {
        self.era_sort = how;
        if self.eras.len() == 1 && !self.shuffle && self.playlist.is_none() {
            self.only(&[Origin::Manual]);
            self.fill();
        }
    }

    fn fill(&mut self) {
        if self.playlist.is_some() || self.items.len() >= SIZE { return; }
        let pool = self.pool();
        let mut taken: HashSet<String> = self.items.iter().map(|i| i.song.key.clone()).chain(self.current.iter().map(|s| s.key.clone())).collect();
        let mut open: Songs = pool.iter().filter(|s| !taken.contains(&s.key) && !self.dismissed.contains(&s.key) && (!self.shuffle || !self.played.contains(&s.key))).cloned().collect();
        if !self.shuffle {
            let order = place(&pool);
            let from = self.current.as_ref().and_then(|s| order.get(s.key.as_str())).map_or(0, |n| n + 1);
            open.sort_by_key(|s| (order[s.key.as_str()] + pool.len() - from) % pool.len());
        }
        while self.items.len() < SIZE && !open.is_empty() {
            let song = open.remove(if self.shuffle { random(open.len()) } else { 0 });
            if taken.insert(song.key.clone()) { self.items.push(Item { song, origin: Origin::Auto }); }
        }
    }

    fn start(&mut self, song: Arc<Song>, remember: bool) -> Starts {
        if remember && let Some(current) = self.current.take() {
            self.back.push(current);
            if self.back.len() > 200 { self.back.remove(0); }
        }
        self.current = Some(song.clone());
        self.played.insert(song.key.clone());
        self.items.retain(|item| item.origin != Origin::Auto || item.song != song);
        self.fill();
        Some(song)
    }
    pub fn play_song(&mut self, song: &Arc<Song>) -> Starts {
        if self.rules.playable(song) { self.start(song.clone(), true) } else { None }
    }
    pub fn next(&mut self) -> Starts {
        if !self.items.is_empty() {
            let first = self.items.remove(0);
            return self.start(first.song, true);
        }
        self.exit_playlist();
        let pool = self.pool();
        if pool.is_empty() { return None; }
        if !self.shuffle {
            let at = pool.iter().position(|s| Some(s) == self.current.as_ref()).map_or(0, |n| n + 1);
            return self.start(pool[at % pool.len()].clone(), true);
        }
        let open = |played: &HashSet<String>| -> Songs { pool.iter().filter(|s| !played.contains(&s.key)).cloned().collect() };
        let mut left = open(&self.played);
        if left.is_empty() {
            // every song was heard: start over
            self.played = self.current.iter().map(|s| s.key.clone()).collect();
            left = open(&self.played);
        }
        let from = if left.is_empty() { &pool } else { &left };
        self.start(from[random(from.len())].clone(), true)
    }
    /// [history] is the listening history, newest first.
    pub fn previous(&mut self, history: &[Arc<Song>]) -> Starts {
        let song = self.back.pop().or_else(|| history.iter().find(|s| Some(*s) != self.current.as_ref()).cloned())?;
        self.start(song, false)
    }
    /// A song that would not load is not worth going back to.
    pub fn forget_last(&mut self) { self.back.pop(); }

    fn exit_playlist(&mut self) {
        if self.playlist.take().is_some() { self.only(&[Origin::Manual, Origin::Auto]); }
    }
    fn fresh(&mut self, eras: Vec<String>) {
        self.mix.clear();
        self.exit_playlist();
        self.only(&[Origin::Manual]);
        self.dismissed.clear();
        self.played.clear();
        self.eras = eras;
    }
    pub fn play_all(&mut self, eras: &[String], shuffle: bool) -> Starts {
        self.fresh(eras.into());
        self.shuffle = shuffle;
        let pool = self.pool();
        let song = pool.get(if shuffle { random(pool.len()) } else { 0 })?.clone();
        self.start(song, true)
    }
    pub fn play_from_era(&mut self, era: &str, song: &Arc<Song>) -> Starts {
        if !self.rules.playable(song) { return None; }
        self.fresh(vec![era.into()]);
        self.start(song.clone(), true)
    }
    pub fn start_mix(&mut self, pool: &[Arc<Song>]) -> Starts {
        let playable: Songs = pool.iter().filter(|s| self.rules.playable(s)).cloned().collect();
        let song = playable.get(random(playable.len()))?.clone();
        self.fresh(vec![]);
        self.mix = playable;
        self.shuffle = true;
        self.start(song, true)
    }
    pub fn stop_mix(&mut self) {
        self.mix.clear();
        self.only(&[Origin::Manual, Origin::Playlist]);
        self.played.clear();
        self.fill();
    }
    pub fn play_playlist(&mut self, id: &str, name: &str, songs: &[Arc<Song>], from: Option<&Arc<Song>>, shuffle: Option<bool>) -> Starts {
        let mut order: Songs = songs.iter().filter(|s| self.rules.playable(s)).cloned().collect();
        if order.is_empty() { return None; }
        self.fresh(vec![]);
        self.shuffle = shuffle.unwrap_or(self.shuffle);
        if let Some(from) = from {
            let at = order.iter().position(|s| s == from).unwrap_or(0);
            order.rotate_left(at);
            if self.shuffle {
                let rest = shuffled(order.split_off(1));
                order.extend(rest);
            }
        } else if self.shuffle {
            order = shuffled(order);
        }
        self.playlist = Some((id.into(), name.into()));
        self.items.extend(order[1..].iter().map(|song| Item { song: song.clone(), origin: Origin::Playlist }));
        self.start(order[0].clone(), true)
    }
    /// `order` is the open playlist's own order, needed to put its songs back in line.
    pub fn set_shuffle(&mut self, on: bool, order: &[Arc<Song>]) {
        self.shuffle = on;
        if self.playlist.is_none() {
            self.only(&[Origin::Manual, Origin::Playlist]);
            return self.fill();
        }
        let order: Songs = order.iter().filter(|s| self.rules.playable(s)).cloned().collect();
        let (mut rest, others): (Vec<Item>, Vec<Item>) = self.items.drain(..).partition(|i| i.origin == Origin::Playlist);
        let spot = place(&order);
        let at = self.current.as_ref().and_then(|s| spot.get(s.key.as_str())).copied().unwrap_or(0);
        if on { rest = shuffled(rest); } else { rest.sort_by_key(|item| spot.get(item.song.key.as_str()).map_or(usize::MAX, |n| (n + spot.len() - at) % spot.len())); }
        self.items = others;
        self.items.extend(rest);
    }
    pub fn add(&mut self, song: &Arc<Song>, next: bool) {
        if !self.rules.playable(song) { return; }
        self.items.retain(|item| item.song != *song);
        self.dismissed.remove(&song.key);
        let at = if next { 0 } else { self.items.iter().position(|i| i.origin != Origin::Manual).unwrap_or(self.items.len()) };
        self.items.insert(at, Item { song: song.clone(), origin: Origin::Manual });
        self.fill();
    }
    pub fn play_at(&mut self, index: usize) -> Starts {
        let song = self.items.get(index)?.song.clone();
        self.items.drain(..=index);
        self.start(song, true)
    }
    pub fn remove(&mut self, index: usize) {
        if index < self.items.len() {
            self.dismissed.insert(self.items.remove(index).song.key.clone());
            self.fill();
        }
    }
    /// Undoes `remove`.
    pub fn restore(&mut self, item: Item, index: usize) {
        self.dismissed.remove(&item.song.key);
        self.items.retain(|other| other.song != item.song);
        self.items.insert(index.min(self.items.len()), item);
    }
    /// Moving a row makes it one the listener picked.
    pub fn move_item(&mut self, from: usize, to: usize) {
        if from < self.items.len() && to < self.items.len() && from != to {
            let song = self.items.remove(from).song;
            self.items.insert(to, Item { song, origin: Origin::Manual });
        }
    }
    pub fn clear_manual(&mut self) {
        self.only(&[Origin::Playlist, Origin::Auto]);
        self.fill();
    }
}
