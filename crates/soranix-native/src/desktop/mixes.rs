//! Mixed playlists: lists of Soranix's own, with songs of every service. And what there is to
//! know about one song.
use super::*;
use std::collections::HashSet;

/// The op of a list that is one of these playlists (see `Library::source_of`).
pub(super) const MIX: &str = "mix";

/// A name nobody uses yet: "Party", then "Party (2)".
pub(super) fn free_name(taken: &[MixedPlaylist], name: &str) -> String {
    let free = |n: &str| taken.iter().all(|m| m.name != n);
    if free(name) {
        return name.into();
    }
    (2..)
        .map(|i| format!("{name} ({i})"))
        .find(|n| free(n))
        .unwrap()
}
/// (Files have no id of their own.)
fn same(s: &SavedTrack, t: &Track) -> bool {
    s.service == t.service && s.id == t.id && (t.service != 0 || s.uri == t.uri.as_str())
}
fn mixed_rows(tracks: &[SavedTrack]) -> Vec<Track> {
    tracks.iter().enumerate().filter_map(|(i, saved)| {
        let mut track = saved.to_track()?;
        // Sorting, filtering and unreadable saved entries can change the displayed row number.
        track.spot = Some(reorder::Spot::At(i));
        Some(track)
    }).collect()
}
fn saved_index(tracks: &[SavedTrack], picked: &Track) -> Option<usize> {
    let Some(reorder::Spot::At(i)) = picked.spot else { return None };
    tracks.get(i).filter(|s| same(s, picked)).map(|_| i)
}
fn remove_picked(tracks: &mut Vec<SavedTrack>, picked: &[Track]) {
    let gone: HashSet<_> = picked.iter().filter_map(|t| saved_index(tracks, t)).collect();
    let mut i = 0;
    tracks.retain(|_| {
        let keep = !gone.contains(&i);
        i += 1;
        keep
    })
}
/// Move one song up (-1) or down (1) in a list. The place it has now, if it moved.
fn shift(songs: &mut [SavedTrack], at: usize, by: isize) -> Option<usize> {
    let to = at.checked_add_signed(by).filter(|to| *to < songs.len())?;
    songs.swap(at, to);
    Some(to)
}
fn move_picked(songs: &mut [SavedTrack], picked: &Track, by: isize) -> Option<usize> {
    let at = saved_index(songs, picked)?;
    shift(songs, at, by)
}
impl App {
    fn change_mix<T>(&self, name: &str, f: impl FnOnce(&mut MixedPlaylist) -> T) -> Option<T> {
        let done = {
            let mut cfg = self.cfg.borrow_mut();
            cfg.mixed_playlists
                .iter_mut()
                .find(|m| m.name == name)
                .map(f)
        };
        self.save();
        done
    }
    pub(super) fn add_to_mix(&self, name: &str, songs: &[Track]) {
        self.change_mix(name, |m| {
            m.tracks.extend(songs.iter().map(SavedTrack::from_track))
        });
    }
    /// Keeps songs under a new name, and gives the name it got.
    pub(super) fn new_mix(self: &Rc<Self>, name: &str, songs: &[Track]) -> String {
        let name = {
            let mut cfg = self.cfg.borrow_mut();
            let name = free_name(&cfg.mixed_playlists, name);
            cfg.mixed_playlists.push(MixedPlaylist {
                name: name.clone(),
                tracks: songs.iter().map(SavedTrack::from_track).collect(),
            });
            name
        };
        self.save();
        self.mixes_changed();
        name
    }
    /// The side bar again, after a mixed playlist came, went or got another name.
    fn mixes_changed(self: &Rc<Self>) {
        match self.svc() {
            SP => self.render_sp_sidebar(),
            _ => self.pack_mixed_playlists(),
        }
    }
    /// Asks for a name and keeps songs under it; the name it got.
    pub(super) fn ask_mix(self: &Rc<Self>, songs: &[Track]) -> Option<String> {
        let title = popup::tr(self.language(), "New list");
        let label = popup::tr(self.language(), "Playlist name");
        let v = self.prompt(&title, &[&label], false)?;
        let name = v[0].as_str().unwrap_or("").trim();
        (!name.is_empty()).then(|| self.new_mix(name, songs))
    }
    pub(super) fn save_up_next(self: &Rc<Self>) {
        // Playback can advance while the name prompt is open.
        let songs: Vec<_> = self.p.borrow().queue.upcoming_tracks().cloned().collect();
        if songs.is_empty() {
            return;
        }
        if let Some(name) = self.ask_mix(&songs) {
            let text =
                popup::tr(self.language(), "Saved {name} to My lists").replace("{name}", &name);
            self.say(&text, 3000);
        }
    }
    /// Moves a song of a list up (-1) or down (1), or takes it out. Its new place.
    pub(super) fn change_song(
        self: &Rc<Self>,
        name: &str,
        row: usize,
        by: Option<isize>,
    ) -> Option<usize> {
        let to = self.change_mix(name, |m| match by {
            _ if row >= m.tracks.len() => None,
            Some(by) => shift(&mut m.tracks, row, by),
            None => {
                m.tracks.remove(row);
                m.tracks.len().checked_sub(1).map(|last| row.min(last))
            }
        });
        if self.lib.open_mix().as_deref() == Some(name) {
            self.open_mixed_playlist(name)
        }
        to.flatten()
    }
    /// The new name, when it got one.
    pub(super) fn rename_mix(self: &Rc<Self>, name: &str) -> Option<String> {
        let title = format!("Rename {name}");
        let v = self.prompt_with_values(&title, &["New name"], false, &[name])?;
        let new = v[0].as_str().unwrap_or("").trim().to_owned();
        if new.is_empty() || new == name {
            return None;
        }
        let new = free_name(&self.cfg.borrow().mixed_playlists, &new);
        self.change_mix(name, |m| m.name.clone_from(&new));
        self.mixes_changed();
        if self.lib.open_mix().as_deref() == Some(name) {
            self.open_mixed_playlist(&new)
        }
        self.status(&format!("Renamed to {new}"));
        Some(new)
    }
    pub(super) fn delete_mix(self: &Rc<Self>, name: &str) {
        if !self.confirm(&format!(
            "Delete the mixed playlist \"{name}\"? This can't be undone."
        )) {
            return;
        }
        self.cfg
            .borrow_mut()
            .mixed_playlists
            .retain(|m| m.name != name);
        self.save();
        self.mixes_changed();
        self.status(&format!("Deleted {name}"))
    }
    /// The menu of a mixed playlist in the side bar.
    pub(super) fn mix_menu(self: &Rc<Self>, name: &str) {
        let mut items: Actions = vec![];
        let (a, n) = (self.clone(), name.to_owned());
        items.push(("Open".into(), Box::new(move || a.open_mixed_playlist(&n))));
        for (k, label) in ["Play", "Add to queue", "Add to Soranix playlist"]
            .iter()
            .enumerate()
        {
            let (a, n) = (self.clone(), name.to_owned());
            items.push((
                label.to_string(),
                Box::new(move || {
                    let songs = a.mix_songs(&n);
                    match (songs.is_empty(), k) {
                        (true, _) => a.status("This playlist is empty"),
                        (_, 0) => a.play_apart(songs, Some(0)),
                        (_, 1) => a.queue_tracks(songs),
                        _ => a.add_to_list(songs),
                    }
                }),
            ));
        }
        let (a, n) = (self.clone(), name.to_owned());
        items.push((
            "Download…".into(),
            Box::new(move || a.download_songs(a.mix_songs(&n), Some(n.clone()))),
        ));
        self.mix_edits(&mut items, name);
        menu(items)
    }
    fn mix_edits(self: &Rc<Self>, items: &mut Actions, name: &str) {
        let (a, n) = (self.clone(), name.to_owned());
        items.push((
            "Rename…".into(),
            Box::new(move || {
                a.rename_mix(&n);
            }),
        ));
        let (a, n) = (self.clone(), name.to_owned());
        items.push(("Delete…".into(), Box::new(move || a.delete_mix(&n))));
    }
    pub(super) fn mix_songs(&self, name: &str) -> Vec<Track> {
        let cfg = self.cfg.borrow();
        cfg.mixed_playlists
            .iter()
            .find(|m| m.name == name)
            .map(|m| mixed_rows(&m.tracks))
            .unwrap_or_default()
    }
    pub(super) fn open_mixed_playlist(self: &Rc<Self>, name: &str) {
        let rows = self.mix_songs(name);
        self.lib.request_id();
        let count = rows.len();
        self.lib.show(rows, name);
        self.lib.count.set_text("Mixed playlist");
        self.lib.is_mix(name);
        self.status(&match count {
            0 => "Empty. Right-click any song, then Add to mixed playlist.".into(),
            1 => "1 item".into(),
            n => format!("{n} items"),
        });
    }
    /// What can be done with the songs picked in the mixed playlist that is open.
    pub(super) fn mix_items(self: &Rc<Self>, items: &mut Actions, songs: &[Track]) {
        let Some(name) = self.lib.open_mix() else {
            return;
        };
        let version = self.lib.rows_version();
        if !songs.is_empty() {
            let (a, n, gone) = (self.clone(), name.clone(), songs.to_vec());
            items.push((
                "Remove from this playlist".into(),
                Box::new(move || {
                    if a.lib.rows_version() != version {
                        return;
                    }
                    a.change_mix(&n, |m| {
                        remove_picked(&mut m.tracks, &gone)
                    });
                    a.open_mixed_playlist(&n)
                }),
            ));
        }
        if let [one] = songs {
            for (label, by) in [("Move up", -1), ("Move down", 1)] {
                let (a, n, t) = (self.clone(), name.clone(), one.clone());
                items.push((
                    label.into(),
                    Box::new(move || {
                        if a.lib.rows_version() != version {
                            return;
                        }
                        let place = a.change_mix(&n, |m| move_picked(&mut m.tracks, &t, by));
                        if let Some(at) = place.flatten() {
                            a.open_mixed_playlist(&n);
                            let row = a.lib.rows.borrow().iter()
                                .position(|t| t.spot == Some(reorder::Spot::At(at)));
                            if let Some(row) = row {
                                a.lib.table.select(row);
                            }
                        }
                    }),
                ));
            }
        }
        self.mix_edits(items, &name)
    }
}
#[test]
fn names_and_places() {
    let song = |id: &str| {
        SavedTrack::from_track(&Track {
            id: id.into(),
            ..Track::empty()
        })
    };
    let list = |name: &str| MixedPlaylist {
        name: name.into(),
        tracks: vec![song("a"), song("b"), song("c")],
    };
    let taken = [list("Party"), list("Party (2)")];
    assert_eq!(free_name(&taken, "Party"), "Party (3)");
    assert_eq!(free_name(&taken, "Calm"), "Calm");
    let mut m = list("x");
    assert_eq!(shift(&mut m.tracks, 0, -1), None);
    assert_eq!(shift(&mut m.tracks, 0, 1), Some(1));
    assert_eq!(shift(&mut m.tracks, 2, 1), None);
    let ids: Vec<_> = m.tracks.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["b", "a", "c"]);
}

#[cfg(test)]
fn mix_with_repeated_songs_and_an_unreadable_entry() -> Vec<SavedTrack> {
    let first = Track { service: YT, id: "one".into(), title: "First copy".into(), ..Track::empty() };
    let other = Track { id: "two".into(), title: "Another song".into(), ..first.clone() };
    let last = Track { title: "Last copy".into(), ..first.clone() };
    let invalid = Track { service: NAMES.len(), ..Track::empty() };
    [invalid, first, other, last]
        .iter()
        .map(SavedTrack::from_track)
        .collect()
}

#[test]
fn removing_a_picked_occurrence_keeps_the_other_copies() {
    let mut saved = mix_with_repeated_songs_and_an_unreadable_entry();
    let mut displayed = mixed_rows(&saved);
    assert_eq!(displayed.len(), 3);
    displayed.reverse();
    remove_picked(&mut saved, &displayed[..1]);
    let titles: Vec<_> = saved.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles, ["", "First copy", "Another song"]);
    remove_picked(&mut saved, &displayed[1..]);
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].service, NAMES.len());
}

#[test]
fn moving_a_picked_occurrence_keeps_the_other_copies_in_place() {
    let mut saved = mix_with_repeated_songs_and_an_unreadable_entry();
    let displayed = mixed_rows(&saved);
    let picked = displayed.last().unwrap();
    assert_eq!(move_picked(&mut saved, picked, -1), Some(2));
    let titles: Vec<_> = mixed_rows(&saved).into_iter().map(|t| t.title).collect();
    assert_eq!(titles, ["First copy", "Last copy", "Another song"]);
    assert_eq!(move_picked(&mut saved, picked, -1), None);
}

#[test]
fn saving_up_next_preserves_the_shown_order_and_repeated_songs() {
    let song = |title: &str| Track { title: title.into(), ..Track::empty() };
    let queued = Track { service: YT, id: "queued".into(), ..song("Queued") };
    let mut q = Queue::default();
    assert!(q.upcoming_tracks().next().is_none());
    q.replace(vec![song("Current"), song("Earlier"), song("Later")]);
    q.toggle_shuffle();
    q.play_next(vec![queued.clone(), queued]);
    let later = q.upcoming_tracks().position(|t| t.title == "Later").unwrap();
    q.move_next(later, 2);

    let songs: Vec<_> = q.upcoming_tracks().cloned().collect();
    assert_eq!(q.current().unwrap().title, "Current");
    assert!(q.advance(false, true));
    assert_eq!(q.current().unwrap().title, "Queued");
    assert_eq!(q.upcoming_tracks().count(), 3);

    let saved = MixedPlaylist {
        name: "For later".into(),
        tracks: songs.iter().map(SavedTrack::from_track).collect(),
    };
    let restored: MixedPlaylist =
        serde_json::from_value(serde_json::to_value(saved).unwrap()).unwrap();
    let tracks: Vec<_> = restored.tracks.iter().map(|t| t.to_track().unwrap()).collect();
    let titles: Vec<_> = tracks.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles, ["Queued", "Queued", "Later", "Earlier"]);
    assert_eq!((tracks[0].service, tracks[0].id.as_str()), (YT, "queued"));
}
