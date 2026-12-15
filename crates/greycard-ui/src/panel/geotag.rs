//! The Geotag from GPX sheet (jessolmstead/greycard#318): the frames
//! chosen placed on a GPX track by when they were taken.
//!
//! The sheet asks for the track (one GPX file or several, joined), the
//! zone the camera's clock was set to (each frame's own as its camera
//! recorded it, `OffsetTimeOriginal`; this computer's, taken at each
//! frame's own date; or a fixed one), a correction for a clock that was
//! off, how near in time a point must be, and whether a frame with a
//! position already takes the track's. As each is changed it shows what
//! Geotag would do: how many frames match, how many are outside the
//! track and stay as they are, how many keep a position they have, and
//! each frame's line. Nothing is written until Geotag, and the run is
//! one step for culling's undo, each frame its own place
//! (`browser::set_meta_each`).
//!
//! The matching is `greycard_edit_io::geotag`'s; a frame's capture time
//! is its camera's, moved by its shift (`panel::time_shift`), and
//! whether it has a position is what the window shows
//! (`panel::position::shown`): set here, its XMP's, or its camera's.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;

use greycard_edit::meta::{Change, Position};
use greycard_edit_io::geotag::{self, Frame, Outcome, Settings, Tally, WITHIN, WITHINS, Zone};
use greycard_edit_io::gpx::{self, Track};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::panel::browser::{chosen_frames, file_name};
use crate::panel::position::{Look, shown};
use crate::versions::Key;
use crate::worker::Worker;
use crate::{App, GeotagBar, GeotagMark, GeotagRow, GeotagTick, STATE, Shared, State, chooser, tr};

/// The most frames the sheet lists a line for: past it, the counts
/// speak for the rest.
const ROWS_SHOWN: usize = 200;

/// The drawing of the track on the sheet: its box, in pixels, as
/// `geotag-sheet.slint` sizes it, and the room kept clear at its edges
/// for a mark's dot.
const DRAWING: (f64, f64) = (820.0, 220.0);
const DRAWING_PAD: f64 = 8.0;

/// The narrowest part of the axis the bar under it zooms to, a share of
/// the axis: `TrackWindow`'s `least` in `geotag-sheet.slint`.
const LEAST: f32 = 0.01;

/// The sheet's question while it is up.
#[derive(Debug)]
pub(crate) struct Asked {
    frames: Vec<Chosen>,
    /// The tracks chosen, joined; none until one reads.
    track: Option<Track>,
    /// The plan as the sheet shows it now: one outcome a frame.
    plan: Vec<Outcome>,
    /// When each frame was taken under the plan, in milliseconds since
    /// the epoch in UTC; none for a frame with no time, and every one
    /// while the plan is empty.
    moments: Vec<Option<i64>>,
    /// The frames whose lines were clicked to leave them out, by their
    /// place among `frames`: kept through every change of the fields,
    /// so a zone tried or Replace turned on does not put them back.
    left_out: BTreeSet<usize>,
    /// Which ask this is (`Positions::geotag_asks`), and whether the
    /// frames' files are still being read for it off the window's
    /// thread ([`read_frames`]): nothing is planned until they land.
    generation: u64,
    reading: bool,
}

impl Asked {
    /// The sheet's question about `frames`, over `track`, nothing yet
    /// planned.
    fn new(frames: Vec<Chosen>, track: Option<Track>) -> Asked {
        Asked {
            frames,
            track,
            plan: Vec::new(),
            moments: Vec::new(),
            left_out: BTreeSet::new(),
            generation: 0,
            reading: false,
        }
    }
}

/// A frame whose files the sheet has yet to read, off the window's
/// thread: its XMP, for another tool's position, unless the window
/// keeps it already; and its head, for its camera's time and zone,
/// where the index has no row for it. None under a root that is
/// offline.
#[derive(Debug)]
struct Unread {
    /// Its place among the sheet's frames, and its file's.
    frame: usize,
    file: usize,
    path: PathBuf,
    xmp: bool,
    head: bool,
}

/// What was read of an [`Unread`] frame.
#[derive(Debug)]
struct Read {
    frame: usize,
    file: usize,
    path: PathBuf,
    /// Another tool's position in its XMP, when the XMP was read.
    gps: Option<Option<Position>>,
    /// Its camera's time, the index's form, and its zone, when its head
    /// was read.
    head: Option<(Option<String>, Option<i32>)>,
}

impl Unread {
    /// The files read, as asked. Slow on a share: never on the
    /// window's thread.
    fn read(self) -> Read {
        let head = self
            .head
            .then(|| greycard_library::export_record::probe_of(&self.path))
            .map(|probe| {
                let taken = probe.as_ref().and_then(|p| p.taken.as_deref());
                (
                    taken.and_then(greycard_library::normalize_taken),
                    probe.and_then(|p| p.zone),
                )
            });
        Read {
            gps: self
                .xmp
                .then(|| greycard_edit_io::xmp::gps_beside(&self.path)),
            head,
            frame: self.frame,
            file: self.file,
            path: self.path,
        }
    }
}

/// One frame as the sheet asks about it.
#[derive(Debug)]
struct Chosen {
    key: Key,
    name: String,
    /// Its capture time, its shift on it, as `geotag::utc_of` takes it.
    taken: Option<i64>,
    /// Its capture time in the index's form, for its line.
    time: String,
    /// The zone its camera's clock said it was in, minutes east of UTC:
    /// none where the file says none.
    zone: Option<i32>,
    /// The position it has already, as the window shows it: set here,
    /// its XMP's, or its camera's.
    had: Option<Position>,
}

/// How far a replaced position may move, in metres, before its line is
/// marked: past a street's width, further than a phone's or a camera's
/// GPS wanders, so a move this far is a different place, not the same
/// one fixed better.
const FAR: f64 = 50.0;

/// A distance along the ground as a line says it: whole metres under a
/// kilometre, then kilometres to a tenth.
fn distance_words(metres: f64) -> String {
    if metres < 999.5 {
        tr!("{n} m", n = metres.round() as i64)
    } else {
        tr!("{n} km", n = format!("{:.1}", metres / 1000.0))
    }
}

/// How far a frame's position moves under `outcome`, in metres, from the
/// one it had: for a frame Geotag places over a position, or one that
/// keeps its own, the track's place against it; none for any other.
fn moved_by(had: Option<Position>, outcome: Option<&Outcome>) -> Option<f64> {
    let found = match outcome? {
        Outcome::Placed {
            found,
            replacing: true,
        }
        | Outcome::Kept(found) => found,
        _ => return None,
    };
    Some(geotag::distance(had?, found.position))
}

/// Whether `outcome` replaces a position with one further than [`FAR`].
fn moves_far(had: Option<Position>, outcome: Option<&Outcome>) -> bool {
    matches!(
        outcome,
        Some(Outcome::Placed {
            replacing: true,
            ..
        })
    ) && moved_by(had, outcome).is_some_and(|m| m > FAR)
}

/// A frame's time as its line says it: the capture time and, where the
/// camera said one, the zone its clock was in, as EXIF spells it.
fn time_words(time: &str, zone: Option<i32>) -> String {
    match zone {
        Some(z) if !time.is_empty() => {
            format!("{time} {}", greycard_core::exif::zone_text(z))
        }
        _ => time.to_string(),
    }
}

/// File `file`'s row in the index, when it has one.
fn index_row(st: &State, file: usize) -> Option<greycard_library::Entry> {
    // The window's own database, not the file: quick, as the time
    // shift's info line reads it.
    let id = st.views.index_ids.get(file).copied().flatten()?;
    st.views.index_reader.as_ref()?.by_id(id).ok().flatten()
}

/// The zones offered, after "As the camera recorded it" and "This
/// computer's": minutes east of UTC.
fn zones() -> Vec<i32> {
    geotag::zones()
}

/// The list's place for each frame's own zone, the fallback this
/// computer's.
const AS_RECORDED: i32 = 0;
/// The list's place for this computer's zone, whatever the frames say.
const THIS_COMPUTER: i32 = 1;
/// The list's place of the first fixed zone.
const FIXED_FROM: usize = 2;

/// The zones' names as the sheet's list shows them: each frame's own
/// first, then this computer's, then the fixed ones west to east.
fn zone_names() -> Vec<slint::SharedString> {
    [tr!("As the camera recorded it"), tr!("This computer's")]
        .into_iter()
        .chain(zones().into_iter().map(geotag::zone_name))
        .map(Into::into)
        .collect()
}

/// The list's place the sheet opens on: the zone the first frame that
/// says one says, so the list names it; each frame's own where that is
/// not on the list; else, no frame saying one, this computer's. Frames
/// that say another are warned of (`zone_words`).
fn first_zone(frames: &[Chosen]) -> i32 {
    match frames.iter().find_map(|c| c.zone) {
        Some(said) => zones()
            .iter()
            .position(|&z| z == said)
            .map_or(AS_RECORDED, |i| (FIXED_FROM + i) as i32),
        None => THIS_COMPUTER,
    }
}

/// A tolerance as the sheet's list and its lines say it.
fn within_words(secs: i64) -> String {
    match secs {
        3600 => tr!("1 hour"),
        s => tr!("{n} min", n = s / 60),
    }
}

/// How far a frame was from its nearest point, in words.
fn gap_words(ms: i64) -> String {
    let secs = (ms + 500) / 1000;
    if secs < 60 {
        tr!("{n} s from a point", n = secs)
    } else {
        tr!("{n} min from a point", n = (secs + 30) / 60)
    }
}

/// This computer's zone at the wall time `local` (seconds, read as
/// though UTC), in seconds east of UTC: its summer time where the date
/// has one. A wall time a clock change skips is read at the zone just
/// before it.
fn local_offset(local: i64) -> i64 {
    use chrono::{Local, Offset, TimeZone};
    let Some(naive) = chrono::DateTime::from_timestamp(local, 0).map(|d| d.naive_utc()) else {
        return 0;
    };
    let offset = Local
        .offset_from_local_datetime(&naive)
        .earliest()
        .unwrap_or_else(|| Local.offset_from_utc_datetime(&naive));
    i64::from(offset.fix().local_minus_utc())
}

/// A frame's capture time from its camera's, `camera` (the index's
/// form), with file `file`'s shift on it: as `geotag::utc_of` takes it,
/// and as its line says it.
fn taken_of(st: &State, file: usize, camera: Option<&str>) -> (Option<i64>, String) {
    let shift = st.sidecars.get(file).map_or(0, |s| s.meta.time_shift);
    let taken = camera
        .and_then(greycard_core::exif::seconds_of)
        .map(|s| s.saturating_add(shift));
    let time = camera
        .and_then(|c| crate::panel::time_shift::moved_time(c, shift))
        .unwrap_or_default();
    (taken, time)
}

/// The frame menu's item: the sheet over the selection, its sidecars
/// read first so a frame standing in from its row says its own
/// position. It opens on what the window knows; the files it lacks
/// (each frame's XMP, and the head of one the index has no row for)
/// are read off the window's thread, which on a share takes a while,
/// and nothing is planned until they land ([`landed`]).
pub(crate) fn ask(state: &Rc<Shared>, app: &App) {
    let (generation, unread) = {
        let mut st = state.borrow_mut();
        let Some(unread) = open(&mut st, app) else {
            return;
        };
        (st.sheets.position.geotag_asks, unread)
    };
    read_frames(state, app, generation, unread);
}

/// [`ask`]'s sheet put up over what the window knows of the selection,
/// and the files it has yet to read; none when there is no frame to
/// geotag.
fn open(st: &mut State, app: &App) -> Option<Vec<Unread>> {
    let asked_cells = chosen_frames(st);
    let cells = crate::rows::writable_frames(st, app, &asked_cells);
    let files = st.files_of(&cells);
    if files.is_empty() {
        return None;
    }
    let mut unread = Vec::new();
    let mut frames: Vec<Chosen> = Vec::new();
    for f in files {
        let Some(key) = st.file_cell(f).and_then(|c| st.key_of(c)) else {
            continue;
        };
        let path = st.files[f].clone();
        let offline = st.views.library.offline.iter().any(|r| path.starts_with(r));
        let row = index_row(st, f);
        let camera = crate::panel::time_shift::camera_time_known(st, f);
        let (taken, time) = taken_of(st, f, camera.as_deref());
        let chosen = Chosen {
            key,
            name: file_name(&path),
            taken,
            time,
            zone: row.as_ref().and_then(|e| e.exif.zone),
            had: shown(st, f, Look::Kept),
        };
        let xmp = !offline && !crate::panel::position::beside_kept(st, &path);
        let head = !offline && row.is_none();
        if xmp || head {
            unread.push(Unread {
                frame: frames.len(),
                file: f,
                path,
                xmp,
                head,
            });
        }
        frames.push(chosen);
    }
    app.set_geotag_title(
        match frames.len() {
            1 => tr!("Geotag {} from GPX", frames[0].name),
            n => tr!("Geotag {n} frame from GPX" | "Geotag {n} frames from GPX" % n),
        }
        .into(),
    );
    app.set_geotag_track(String::new().into());
    app.set_geotag_zones(ModelRc::new(VecModel::from(zone_names())));
    app.set_geotag_zone_index(first_zone(&frames));
    app.set_geotag_correction(crate::panel::time_shift::field(0).into());
    let withins: Vec<slint::SharedString> =
        WITHINS.iter().map(|&s| within_words(s).into()).collect();
    app.set_geotag_withins(ModelRc::new(VecModel::from(withins)));
    app.set_geotag_within_index(WITHINS.iter().position(|&s| s == WITHIN).unwrap_or(0) as i32);
    app.set_geotag_replace(false);
    let names: Vec<slint::SharedString> = frames.iter().map(|c| c.name.clone().into()).collect();
    app.set_geotag_clock_frames(ModelRc::new(VecModel::from(names)));
    app.set_geotag_clock_index(0);
    app.set_geotag_clock_time(String::new().into());
    app.set_geotag_clock_said(String::new().into());
    app.set_geotag_picked(-1);
    view_anew(app);
    st.sheets.position.geotag_asks += 1;
    st.sheets.position.geotag = Some(Asked {
        generation: st.sheets.position.geotag_asks,
        reading: !unread.is_empty(),
        ..Asked::new(frames, None)
    });
    show(st, app);
    app.set_geotag_open(true);
    Some(unread)
}

/// The files `unread` read on a thread of their own, and landed on the
/// sheet of ask `generation` when they are.
#[cfg(not(test))]
fn read_frames(state: &Rc<Shared>, app: &App, generation: u64, unread: Vec<Unread>) {
    if unread.is_empty() {
        return;
    }
    let app_weak = app.as_weak();
    let spawned = std::thread::Builder::new()
        .name("greycard geotag reads".into())
        .spawn(move || {
            let read: Vec<Read> = unread.into_iter().map(Unread::read).collect();
            let _ = slint::invoke_from_event_loop(move || {
                let (Some(app), Some(state)) =
                    (app_weak.upgrade(), STATE.with(|s| s.borrow().clone()))
                else {
                    return;
                };
                landed(&mut state.borrow_mut(), &app, generation, read);
            });
        });
    // With no thread to read on, the sheet plans on what it has.
    if let Err(e) = spawned {
        tracing::warn!("geotag reads: {e}");
        landed(&mut state.borrow_mut(), app, generation, Vec::new());
    }
}

/// A test reads them where it stands, and lands them at once.
#[cfg(test)]
fn read_frames(state: &Rc<Shared>, app: &App, generation: u64, unread: Vec<Unread>) {
    let read = unread.into_iter().map(Unread::read).collect();
    landed(&mut state.borrow_mut(), app, generation, read);
}

/// The frames' files read for ask `generation`, landed: another tool's
/// position kept for the window as a read of its own keeps it, a camera
/// time kept for the time shift's info line, and each frame's line and
/// the plan made again. A sheet asked for again since, or closed, lets
/// them go, and so does a frame whose file has moved in the list.
fn landed(st: &mut State, app: &App, generation: u64, read: Vec<Read>) {
    if st
        .sheets
        .position
        .geotag
        .as_ref()
        .is_none_or(|a| a.generation != generation)
    {
        return;
    }
    for r in read {
        if st.files.get(r.file) != Some(&r.path) {
            continue;
        }
        if let Some(gps) = r.gps {
            crate::panel::position::keep_beside(st, r.path.clone(), gps);
        }
        let had = shown(st, r.file, Look::Kept);
        let camera = match &r.head {
            Some((Some(taken), _)) => {
                crate::panel::time_shift::seed(st, r.file, taken.clone());
                Some(taken.clone())
            }
            _ => crate::panel::time_shift::camera_time_kept(st, r.file),
        };
        let (taken, time) = taken_of(st, r.file, camera.as_deref());
        let Some(chosen) = st
            .sheets
            .position
            .geotag
            .as_mut()
            .and_then(|a| a.frames.get_mut(r.frame))
        else {
            continue;
        };
        chosen.had = had;
        chosen.taken = taken;
        chosen.time = time;
        if let Some((_, zone)) = r.head {
            chosen.zone = zone;
        }
    }
    if let Some(asked) = st.sheets.position.geotag.as_mut() {
        asked.reading = false;
    }
    show(st, app);
}

/// The tolerance the sheet's list is on, in seconds.
fn within_of(app: &App) -> i64 {
    usize::try_from(app.get_geotag_within_index())
        .ok()
        .and_then(|i| WITHINS.get(i).copied())
        .unwrap_or(WITHIN)
}

/// The zone the sheet's list is on: whether each frame's own is taken,
/// and the fallback, None for this computer's, else seconds east of
/// UTC.
fn zone_of(app: &App) -> (Zone, Option<i64>) {
    match app.get_geotag_zone_index() {
        AS_RECORDED => (Zone::Camera, None),
        THIS_COMPUTER => (Zone::Chosen, None),
        i => (
            Zone::Chosen,
            usize::try_from(i)
                .ok()
                .and_then(|i| zones().get(i.checked_sub(FIXED_FROM)?).copied())
                .map(|m| i64::from(m) * 60),
        ),
    }
}

/// What the zones of the frames say beside the zone chosen: under the
/// cameras' own, how many say none and are read at this computer's;
/// under one chosen, which zones the cameras said where they said more
/// than one, and how many say another than the one chosen, and which
/// most say. Empty when there is nothing to say.
fn zone_words(
    frames: &[Frame],
    zone: Zone,
    correction: i64,
    fallback: impl Fn(i64) -> i64,
) -> String {
    match zone {
        Zone::Camera => {
            let silent = frames
                .iter()
                .filter(|f| f.taken.is_some() && f.zone.is_none())
                .count();
            if silent == 0 {
                String::new()
            } else {
                tr!("{n} frame says no zone and is read at this computer's."
                    | "{n} frames say no zone and are read at this computer's." % silent)
            }
        }
        Zone::Chosen => {
            let said = geotag::zones_said(frames);
            let mixed = (said.len() > 1).then(|| {
                tr!(
                    "The frames' cameras said more than one zone: {zones}. The sheet opens on the first; \"As the camera recorded it\" reads each frame in its own.",
                    zones = said
                        .iter()
                        .map(|&z| geotag::zone_name(z))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            });
            let against = geotag::disagreeing(frames, correction, fallback).map(|(n, said)| {
                tr!(
                    "{n} frame says its camera's clock was at {zone}, not the zone chosen."
                        | "{n} frames say their camera's clock was at {zone}, not the zone chosen."
                            % n,
                    zone = geotag::zone_name(said)
                )
            });
            mixed
                .into_iter()
                .chain(against)
                .collect::<Vec<_>>()
                .join("\n")
        }
    }
}

/// The sheet's words, its lines, and its button, from its fields.
pub(crate) fn show(st: &mut State, app: &App) {
    let Some(asked) = st.sheets.position.geotag.as_mut() else {
        return;
    };
    let follow = on_frames(app);
    let within = within_of(app);
    let correction = crate::panel::time_shift::parse_delta(&app.get_geotag_correction());
    let refusal = match (&asked.track, correction) {
        (None, _) => tr!("Choose a GPX track to match the frames to."),
        (_, None) => tr!("Type the difference as +1:00:00 or -0:05:00, or as 1h, 5m, -30s"),
        _ => String::new(),
    };
    let frames: Vec<Frame> = asked
        .frames
        .iter()
        .map(|c| Frame {
            taken: c.taken,
            zone: c.zone,
            has_position: c.had.is_some(),
        })
        .collect();
    let (zone, fixed) = zone_of(app);
    let fallback = |local| fixed.unwrap_or_else(|| local_offset(local));
    let warning = correction
        .map(|correction| zone_words(&frames, zone, correction, fallback))
        .unwrap_or_default();
    let zone_of_frame = |f: &Frame, local| geotag::zone_at(zone, f, local, fallback);
    // Nothing is planned on frames whose files are still being read.
    asked.plan = match (&asked.track, correction) {
        (Some(track), Some(correction)) if !asked.reading => {
            let settings = Settings {
                correction,
                within,
                replace: app.get_geotag_replace(),
            };
            let mut plan = geotag::plan(&frames, track, zone_of_frame, &settings);
            geotag::leave_out(&mut plan, asked.left_out.iter().copied());
            plan
        }
        _ => Vec::new(),
    };
    asked.moments = match correction {
        Some(correction) if !asked.plan.is_empty() => {
            geotag::moments(&frames, correction, zone_of_frame)
        }
        _ => vec![None; frames.len()],
    };
    show_track(asked, app, within, follow);
    let tally = Tally::of(&asked.plan);
    let summary = if asked.plan.is_empty() {
        String::new()
    } else {
        let matched = tr!(
            "{n} of {m} frames match. {k} are outside the track and stay as they are.",
            n = tally.matched,
            m = tally.frames,
            k = tally.outside
        );
        let already = match (tally.already, app.get_geotag_replace()) {
            (0, _) => matched,
            (n, false) => tr!(
                "{matched}\n{n} of the matches already have a position and keep it.",
                matched = matched,
                n = n
            ),
            (n, true) => tr!(
                "{matched}\n{n} of the matches already have a position, which will be replaced.",
                matched = matched,
                n = n
            ),
        };
        let left = match tally.left_out {
            0 => already,
            n => format!(
                "{already}\n{}",
                tr!("{n} match left out by hand stays as it is."
                    | "{n} matches left out by hand stay as they are." % n)
            ),
        };
        // Over every frame, past the lines shown.
        let far = asked
            .frames
            .iter()
            .zip(&asked.plan)
            .filter(|&(c, o)| moves_far(c.had, Some(o)))
            .count();
        match far {
            0 => left,
            n => format!(
                "{left}\n{}",
                tr!(
                    "{n} replaced position moves more than {d}; its line is marked !"
                        | "{n} replaced positions move more than {d}; their lines are marked !" % n,
                    d = distance_words(FAR)
                )
            ),
        }
    };
    let rows: Vec<GeotagRow> = asked
        .frames
        .iter()
        .enumerate()
        .take(ROWS_SHOWN)
        .map(|(i, c)| GeotagRow {
            name: c.name.clone().into(),
            time: time_words(&c.time, c.zone).into(),
            off: matches!(asked.plan.get(i), Some(Outcome::Outside | Outcome::Untimed)),
            will: matches!(asked.plan.get(i), Some(Outcome::Placed { .. })),
            left: matches!(asked.plan.get(i), Some(Outcome::LeftOut(_))),
            far: moves_far(c.had, asked.plan.get(i)),
            said: match (asked.plan.get(i), moved_by(c.had, asked.plan.get(i))) {
                (None, _) => String::new(),
                (
                    Some(Outcome::Placed {
                        found,
                        replacing: false,
                    }),
                    _,
                ) => gap_words(found.gap),
                (
                    Some(Outcome::Placed {
                        found,
                        replacing: true,
                    }),
                    Some(m),
                ) => tr!(
                    "{gap}; moves its position {d}",
                    gap = gap_words(found.gap),
                    d = distance_words(m)
                ),
                (
                    Some(Outcome::Placed {
                        found,
                        replacing: true,
                    }),
                    None,
                ) => tr!("{gap}; replaces its position", gap = gap_words(found.gap)),
                (Some(Outcome::Kept(_)), Some(m)) => {
                    tr!("has a position {d} from the track's", d = distance_words(m))
                }
                (Some(Outcome::Kept(_)), None) => tr!("has a position"),
                (Some(Outcome::LeftOut(_)), _) => tr!("left out; click to put back"),
                (Some(Outcome::Outside), _) => {
                    tr!("no point within {t}", t = within_words(within))
                }
                (Some(Outcome::Untimed), _) => tr!("no capture time"),
            }
            .into(),
        })
        .collect();
    app.set_geotag_refusal(refusal.into());
    app.set_geotag_summary(summary.into());
    app.set_geotag_warning(warning.into());
    app.set_geotag_rows(ModelRc::new(VecModel::from(rows)));
    app.set_geotag_count(tally.placed as i32);
    app.set_geotag_ready(tally.placed > 0);
}

/// The track as the sheet shows it under the plan, over the axis's
/// span of time (`geotag::axis_span`): the time axis across it, the bar
/// under the axis that picks the part of it drawn, and the part drawn
/// with the frames found in it, its times said while it is less than
/// the whole span. The part the frames found take is kept for the
/// button under the bar, and with `follow` the part drawn becomes it,
/// or the whole with none found. Without a plan the axis has the track
/// and no ticks.
fn show_track(asked: &Asked, app: &App, within: i64, follow: bool) {
    let track = asked.track.as_ref();
    let within = within.saturating_mul(1000);
    let span = track.and_then(|t| geotag::axis_span(t, &asked.moments));
    let framed = track.zip(span).and_then(|(t, span)| {
        frames_part(
            span,
            geotag::framed(t, &asked.moments, &asked.plan, within)?,
        )
    });
    let (from, to) = framed.unwrap_or((0.0, 1.0));
    app.set_geotag_framed(framed.is_some());
    app.set_geotag_frames_from(from);
    app.set_geotag_frames_to(to);
    if follow {
        app.set_geotag_view_from(from);
        app.set_geotag_view_to(to);
    }
    let axis = track
        .zip(span)
        .map(|(t, span)| geotag::axis(t, &asked.moments, &asked.plan, span));
    show_axis(app, axis.as_ref());
    let (start, end) = (app.get_geotag_view_from(), app.get_geotag_view_to());
    let seen = span.map(|s| geotag::part(s, start, end));
    let part = track.zip(seen).map(|(t, (from, to))| t.between(from, to));
    let found = |i: usize| {
        let (Some((from, to)), Some(Some(at))) = (seen, asked.moments.get(i)) else {
            return false;
        };
        (from.saturating_sub(within)..=to.saturating_add(within)).contains(at)
    };
    show_drawing(app, part.as_ref(), &asked.plan, found);
    app.set_geotag_drawn(track.is_some());
    let zoomed = !near((start, end), (0.0, 1.0));
    let words = seen.filter(|_| zoomed).map(geotag::span_words);
    app.set_geotag_view_words(words.unwrap_or_default().into());
}

/// The part of the axis `span` that `framed`, the frames found's span
/// (`geotag::framed`), takes, as shares of it, at least [`LEAST`] wide
/// about its middle; none where that is the whole, so there is nothing
/// to zoom to.
fn frames_part(span: (i64, i64), framed: (i64, i64)) -> Option<(f32, f32)> {
    let (a, b) = geotag::shares(span, framed);
    let width = (b - a).max(LEAST);
    let start = ((a + b - width) / 2.0).clamp(0.0, 1.0 - width);
    let part = (start, start + width);
    (!near(part, (0.0, 1.0))).then_some(part)
}

/// Whether two parts of the axis are one, give or take what steps of
/// the bar leave in floats.
fn near((a, b): (f32, f32), (c, d): (f32, f32)) -> bool {
    (a - c).abs() < 1e-4 && (b - d).abs() < 1e-4
}

/// Whether the part drawn is the one the frames found take, or the
/// whole with none found: a view the hand has not moved from, which
/// follows the frames as the fields move them.
fn on_frames(app: &App) -> bool {
    near(
        (app.get_geotag_view_from(), app.get_geotag_view_to()),
        (app.get_geotag_frames_from(), app.get_geotag_frames_to()),
    )
}

/// The drawing's controls as for a new track: the whole span, no
/// frames' part yet, so the next [`show`] takes the frames' part it
/// finds.
fn view_anew(app: &App) {
    app.set_geotag_view_from(0.0);
    app.set_geotag_view_to(1.0);
    app.set_geotag_framed(false);
    app.set_geotag_frames_from(0.0);
    app.set_geotag_frames_to(1.0);
}

/// The drawing's controls moved: the track drawn again, the plan as
/// it was.
pub(crate) fn viewed(st: &State, app: &App) {
    if let Some(asked) = st.sheets.position.geotag.as_ref() {
        show_track(asked, app, within_of(app), false);
    }
}

/// Where on the time axis, as a share of it, the place `(x, y)` of the
/// drawing is: the time of the point of the part drawn nearest it, so
/// the wheel over the drawing zooms about what it points at; -1 with
/// no point drawn.
pub(crate) fn share_at(st: &State, app: &App, x: f32, y: f32) -> f32 {
    let Some(asked) = st.sheets.position.geotag.as_ref() else {
        return -1.0;
    };
    let Some(track) = asked.track.as_ref() else {
        return -1.0;
    };
    let Some(span) = geotag::axis_span(track, &asked.moments) else {
        return -1.0;
    };
    let (from, to) = geotag::part(span, app.get_geotag_view_from(), app.get_geotag_view_to());
    let at = (f64::from(x), f64::from(y));
    geotag::drawing::nearest(
        &track.between(from, to),
        at,
        DRAWING.0,
        DRAWING.1,
        DRAWING_PAD,
    )
    .map_or(-1.0, |t| geotag::shares(span, (t, t)).0)
}

/// The sheet's time axis, or none: its bars, its ticks, and the times
/// in UTC at its ends.
fn show_axis(app: &App, axis: Option<&geotag::Axis>) {
    let bars: Vec<GeotagBar> = axis
        .map(|a| {
            a.segments
                .iter()
                .map(|&(from, to)| GeotagBar { from, to })
                .collect()
        })
        .unwrap_or_default();
    let ticks: Vec<GeotagTick> = axis
        .map(|a| {
            a.ticks
                .iter()
                .map(|t| GeotagTick {
                    at: t.at,
                    mark: mark_of(t.mark),
                    row: t.frame as i32,
                })
                .collect()
        })
        .unwrap_or_default();
    app.set_geotag_bars(ModelRc::new(VecModel::from(bars)));
    app.set_geotag_ticks(ModelRc::new(VecModel::from(ticks)));
    let end = |ms: Option<i64>| ms.map(axis_end_words).unwrap_or_default();
    app.set_geotag_axis_from(end(axis.map(|a| a.from)).into());
    app.set_geotag_axis_to(end(axis.map(|a| a.to)).into());
}

/// The track drawn on the sheet, each frame a geotag finds on it that
/// `shown` keeps marked by its line, one that stays as it is (keeping
/// its position, or left out) apart; nothing without a track, or a part
/// of one with no points.
fn show_drawing(app: &App, track: Option<&Track>, plan: &[Outcome], shown: impl Fn(usize) -> bool) {
    let found: Vec<(usize, Position, bool)> = plan
        .iter()
        .enumerate()
        .take(ROWS_SHOWN)
        .filter(|&(i, _)| shown(i))
        .filter_map(|(i, o)| match o {
            Outcome::Placed { found, .. } => Some((i, found.position, false)),
            Outcome::Kept(found) | Outcome::LeftOut(found) => Some((i, found.position, true)),
            Outcome::Outside | Outcome::Untimed => None,
        })
        .collect();
    let places: Vec<Position> = found.iter().map(|f| f.1).collect();
    let drawn =
        track.and_then(|t| geotag::drawing::drawing(t, &places, DRAWING.0, DRAWING.1, DRAWING_PAD));
    let (path, marks) = match drawn {
        Some(d) => (
            d.path,
            d.marks
                .into_iter()
                .zip(&found)
                .map(|((x, y), &(row, _, kept))| GeotagMark {
                    x,
                    y,
                    row: row as i32,
                    kept,
                })
                .collect(),
        ),
        None => (String::new(), Vec::new()),
    };
    app.set_geotag_path(path.into());
    app.set_geotag_marks(ModelRc::new(VecModel::from(marks)));
}

/// A tick's mark as the sheet's `GeotagTick` takes it: a frame left out
/// is drawn as one keeping its position, since both stay as they are.
fn mark_of(mark: geotag::Mark) -> i32 {
    match mark {
        geotag::Mark::Placed => 0,
        geotag::Mark::Kept | geotag::Mark::LeftOut => 1,
        geotag::Mark::Outside => 2,
        geotag::Mark::Beyond => 3,
    }
}

/// An end of the time axis in words: its time of day in UTC, to the
/// minute; the day is on the track line.
fn axis_end_words(ms: i64) -> String {
    let t = geotag::utc_words(ms);
    match t.get(11..16) {
        Some(hm) => format!("{hm} UTC"),
        None => t,
    }
}

/// Set, beside the clock photo: the clock correction that takes the
/// frame chosen to the time its clock shows, put in the correction's
/// field and the preview made again; or why not, under the row. The
/// clock is read in the zone the sheet falls back on (the one chosen,
/// or this computer's under "As the camera recorded it"), and the
/// frame in the zone the sheet reads it in, its camera's own there:
/// the gap between the two is the zones', not the clock's.
pub(crate) fn clock_set(st: &mut State, app: &App) {
    let Some(asked) = st.sheets.position.geotag.as_ref() else {
        return;
    };
    let Some(frame) = usize::try_from(app.get_geotag_clock_index())
        .ok()
        .and_then(|i| asked.frames.get(i))
    else {
        return;
    };
    let shown = app.get_geotag_clock_time();
    let said = match frame.taken {
        None => tr!(
            "{name} has no capture time to set the clock by",
            name = frame.name.clone()
        ),
        Some(taken) => {
            let (zone, fixed) = zone_of(app);
            let fallback = |local| fixed.unwrap_or_else(|| local_offset(local));
            let seen = Frame {
                taken: Some(taken),
                zone: frame.zone,
                has_position: false,
            };
            let ahead = geotag::zone_at(zone, &seen, taken, fallback) - fallback(taken);
            clock_words(app, taken, &shown, ahead)
        }
    };
    app.set_geotag_clock_said(said.into());
    show(st, app);
}

/// What Set says of the clock's time `shown` against a frame taken at
/// `taken`, its camera's zone `ahead` seconds east of the clock's,
/// putting the correction in its field when it reads.
fn clock_words(app: &App, taken: i64, shown: &str, ahead: i64) -> String {
    match geotag::correction_from_clock(taken, shown, ahead) {
        None => tr!("Type the time the clock shows, as 14:05:20"),
        Some(c) => {
            let field = crate::panel::time_shift::field(c);
            app.set_geotag_correction(field.clone().into());
            tr!("Clock correction set to {field}", field = field)
        }
    }
}

/// Choose files...: the GPX files picked read on a thread of their own,
/// whichever thread the chooser answers on (the window's, on some
/// platforms), and taken into the sheet.
pub(crate) fn choose(st: &State, app: &App) {
    let start = st
        .sheets
        .position
        .geotag
        .as_ref()
        .and_then(|a| a.frames.first())
        .and_then(|c| c.key.path.parent().map(PathBuf::from))
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from("/")));
    let app_weak = app.as_weak();
    chooser::choose_open_many(
        tr!("Choose GPX tracks"),
        start,
        (
            // The file chooser's filter name for GPX files
            tr!("GPX tracks"),
            vec!["*.gpx".into(), "*.GPX".into()],
        ),
        move |chosen| {
            let spawned = std::thread::Builder::new()
                .name("greycard gpx read".into())
                .spawn(move || {
                    let read = chosen.map(|paths| {
                        paths
                            .into_iter()
                            .map(|p| {
                                let track = Track::read_file(&p);
                                (p, track)
                            })
                            .collect::<Vec<_>>()
                    });
                    let _ = slint::invoke_from_event_loop(move || {
                        let Some(app) = app_weak.upgrade() else {
                            return;
                        };
                        let Some(state) = STATE.with(|s| s.borrow().clone()) else {
                            return;
                        };
                        took(&mut state.borrow_mut(), &app, read);
                    });
                });
            if let Err(e) = spawned {
                tracing::warn!("gpx read: {e}");
            }
        },
    );
}

/// The tracks read for the sheet: joined in place of any before, and
/// the line under Choose files... saying what was read, over what span
/// of time in UTC, and what would not. A cancel keeps what was there.
fn took(
    st: &mut State,
    app: &App,
    read: anyhow::Result<Vec<(PathBuf, Result<Track, gpx::Error>)>>,
) {
    let Some(asked) = st.sheets.position.geotag.as_mut() else {
        return;
    };
    let read = match read {
        Ok(read) if read.is_empty() => return,
        Ok(read) => read,
        Err(e) => {
            tracing::warn!("file chooser: {e:#}");
            app.set_geotag_track(chooser::chooser_failed(&e).into());
            return;
        }
    };
    let mut names = Vec::new();
    let mut failed = Vec::new();
    let mut tracks = Vec::new();
    for (path, track) in read {
        let name = file_name(&path);
        match track {
            Ok(track) => {
                names.push(name);
                tracks.push(track);
            }
            // Why goes to the log: the parser's words, or the system's,
            // are no sentence of the window's.
            Err(e) => {
                tracing::warn!("{}: {e}", path.display());
                failed.push(tr!("{name} would not read", name = name));
            }
        }
    }
    let track = (!tracks.is_empty()).then(|| Track::joined(tracks));
    let mut words = match &track {
        Some(t) => tr!(
            "{names}, {n} point, {span}" | "{names}, {n} points, {span}" % t.points(),
            names = names.join(", "),
            span = t.span().map(geotag::span_words).unwrap_or_default()
        ),
        None => String::new(),
    };
    if !failed.is_empty() {
        if !words.is_empty() {
            words.push_str("; ");
        }
        words.push_str(&failed.join("; "));
    }
    if track.is_some() {
        asked.track = track;
        view_anew(app);
    }
    app.set_geotag_track(words.into());
    show(st, app);
}

/// The sheet answered: Geotag (`yes`) places every frame the plan
/// places, as one step, and closes it; Cancel closes it. A Geotag with
/// nothing to place keeps it up.
pub(crate) fn answered(state: &Rc<Shared>, app: &App, worker: &Rc<Worker>, yes: bool) {
    let (placed, already): (Vec<(Key, Position)>, Already) = {
        let mut st = state.borrow_mut();
        if yes {
            show(&mut st, app);
            if !app.get_geotag_ready() {
                return;
            }
        }
        let Some(asked) = st.sheets.position.geotag.take() else {
            app.set_geotag_open(false);
            return;
        };
        if !yes {
            app.set_geotag_open(false);
            return;
        }
        let already = Already::of(&asked.plan);
        let placed = asked
            .frames
            .into_iter()
            .zip(asked.plan)
            .filter_map(|(c, o)| match o {
                Outcome::Placed { found, .. } => Some((c.key, found.position)),
                _ => None,
            })
            .collect();
        (placed, already)
    };
    app.set_geotag_open(false);
    if placed.is_empty() {
        return;
    }
    let (keys, positions): (Vec<Key>, Vec<Position>) = placed.into_iter().unzip();
    crate::rows::request(
        state,
        app,
        worker,
        keys,
        crate::rows::Scope::File,
        crate::rows::Request::Position,
        Box::new(move |state, app, _, at| {
            let changes: Vec<(usize, Change)> = at
                .into_iter()
                .zip(positions)
                .filter_map(|(c, p)| Some((c?, Change::Position(Some(p)))))
                .collect();
            let n = changes.len();
            let next = {
                let mut st = state.borrow_mut();
                crate::panel::browser::set_meta_each(&mut st, app, &changes)
            };
            if let Some(row) = next {
                app.invoke_select(row as i32);
            }
            app.set_status(geotagged_words(n, already).into());
        }),
    );
}

/// Of the frames a geotag found on the track that had a position
/// already, how many took the track's and how many kept their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Already {
    replaced: usize,
    kept: usize,
}

impl Already {
    fn of(plan: &[Outcome]) -> Already {
        plan.iter().fold(Already::default(), |mut a, o| {
            match o {
                Outcome::Placed {
                    replacing: true, ..
                } => a.replaced += 1,
                Outcome::Kept(_) => a.kept += 1,
                _ => {}
            }
            a
        })
    }
}

/// What the status line says once a geotag has placed `n` frames: the
/// count, and what became of the positions the frames had, so a run
/// that kept or replaced some says so after the sheet has gone.
fn geotagged_words(n: usize, already: Already) -> String {
    let mut words = vec![tr!("Geotagged {n} frame" | "Geotagged {n} frames" % n)];
    if already.replaced > 0 {
        let r = already.replaced;
        words.push(tr!(
            "Replaced the position on {n} frame" | "Replaced the position on {n} frames" % r
        ));
    }
    if already.kept > 0 {
        let k = already.kept;
        words.push(tr!("Kept the image's position on {n} frame"
            | "Kept the image's position on {n} frames" % k));
    }
    words.join(". ")
}

/// A click on frame `row`'s line: a frame the geotag would place is
/// left out, and one left out put back; any other line, which the
/// geotag leaves as it is anyway, does nothing.
pub(crate) fn row_clicked(st: &mut State, app: &App, row: usize) {
    let Some(asked) = st.sheets.position.geotag.as_mut() else {
        return;
    };
    match asked.plan.get(row) {
        Some(Outcome::Placed { .. }) => {
            asked.left_out.insert(row);
        }
        Some(Outcome::LeftOut(_)) => {
            asked.left_out.remove(&row);
        }
        _ => return,
    }
    show(st, app);
}

pub(crate) fn install(app: &App, state: &Rc<Shared>, worker: &Rc<Worker>) {
    {
        let (state, app_weak) = (state.clone(), app.as_weak());
        app.on_geotag_row_clicked(move |row| {
            if let (Some(app), Ok(row)) = (app_weak.upgrade(), usize::try_from(row)) {
                row_clicked(&mut state.borrow_mut(), &app, row);
            }
        });
    }
    {
        let (state, app_weak) = (state.clone(), app.as_weak());
        app.on_geotag_asked(move || {
            if let Some(app) = app_weak.upgrade() {
                ask(&state, &app);
            }
        });
    }
    {
        let (state, app_weak) = (state.clone(), app.as_weak());
        app.on_geotag_choose(move || {
            if let Some(app) = app_weak.upgrade() {
                choose(&state.borrow(), &app);
            }
        });
    }
    {
        let (state, app_weak) = (state.clone(), app.as_weak());
        app.on_geotag_edited(move || {
            if let Some(app) = app_weak.upgrade() {
                show(&mut state.borrow_mut(), &app);
            }
        });
    }
    {
        let (state, app_weak) = (state.clone(), app.as_weak());
        app.on_geotag_viewed(move || {
            if let Some(app) = app_weak.upgrade() {
                viewed(&state.borrow(), &app);
            }
        });
    }
    {
        let (state, app_weak) = (state.clone(), app.as_weak());
        app.on_geotag_share_at(move |x, y| {
            app_weak
                .upgrade()
                .map_or(-1.0, |app| share_at(&state.borrow(), &app, x, y))
        });
    }
    {
        let (state, app_weak) = (state.clone(), app.as_weak());
        app.on_geotag_clock_set(move || {
            if let Some(app) = app_weak.upgrade() {
                clock_set(&mut state.borrow_mut(), &app);
            }
        });
    }
    {
        let (state, worker, app_weak) = (state.clone(), worker.clone(), app.as_weak());
        app.on_geotag_answered(move |yes| {
            if let Some(app) = app_weak.upgrade() {
                answered(&state, &app, &worker, yes);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel::cull::enter_cull;
    use crate::testing::{click, folder, press, state_for, window};
    use greycard_edit_io::gpx::Point;
    use slint::Model;

    /// A track through a day at 10:00 UTC, a point a minute for an hour,
    /// east along the equator a thousandth of a degree a minute.
    fn walk() -> Track {
        let ten = greycard_core::exif::seconds_of("2026-11-21 10:00:00").unwrap();
        Track::new([(0..=60)
            .map(|m| Point {
                at: (ten + m * 60) * 1000,
                position: Position::new(0.0, f64::from(m as i32) / 1000.0, None).unwrap(),
            })
            .collect::<Vec<_>>()])
    }

    /// The list's place of the fixed zone `minutes` east of UTC.
    fn fixed(minutes: i32) -> i32 {
        (FIXED_FROM + zones().iter().position(|&z| z == minutes).unwrap()) as i32
    }

    /// A frame at `time` with no zone; one that `has_position` has the
    /// walk's start, the equator at the meridian.
    fn chosen(name: &str, time: Option<&str>, has_position: bool) -> Chosen {
        Chosen {
            key: Key::file(name),
            name: name.into(),
            taken: time.and_then(greycard_core::exif::seconds_of),
            time: time.unwrap_or_default().into(),
            zone: None,
            had: has_position.then(|| Position::new(0.0, 0.0, None).unwrap()),
        }
    }

    /// The sheet's preview over a track: the counts, each frame's line,
    /// and the button, as the zone, the correction, the tolerance and
    /// Replace move; a correction that does not read, and no track,
    /// leave it off.
    #[test]
    fn the_preview_counts_and_lines_follow_the_fields() {
        let app = window(1);
        let (state, _worker) = state_for(&app, folder(1));
        app.set_geotag_zones(ModelRc::new(VecModel::from(zone_names())));
        app.set_geotag_withins(ModelRc::new(VecModel::from(
            WITHINS
                .iter()
                .map(|&s| within_words(s).into())
                .collect::<Vec<slint::SharedString>>(),
        )));
        let utc_plus_1 = fixed(60);
        app.set_geotag_zone_index(utc_plus_1);
        app.set_geotag_within_index(WITHINS.iter().position(|&s| s == WITHIN).unwrap() as i32);
        app.set_geotag_correction("+0:00:00".into());
        app.set_geotag_replace(false);
        state.borrow_mut().sheets.position.geotag = Some(Asked::new(
            vec![
                chosen("a.tif", Some("2026-11-21 11:30:00"), false),
                chosen("b.tif", Some("2026-11-21 11:10:20"), true),
                chosen("c.tif", Some("2026-11-21 13:00:00"), false),
                chosen("d.tif", None, false),
            ],
            None,
        ));
        show(&mut state.borrow_mut(), &app);
        assert!(!app.get_geotag_ready());
        assert!(app.get_geotag_refusal().contains("GPX track"));

        state
            .borrow_mut()
            .sheets
            .position
            .geotag
            .as_mut()
            .unwrap()
            .track = Some(walk());
        show(&mut state.borrow_mut(), &app);
        assert_eq!(
            app.get_geotag_summary(),
            "2 of 4 frames match. 2 are outside the track and stay as they are.\n\
             1 of the matches already have a position and keep it."
        );
        let said: Vec<String> = (0..4)
            .map(|i| app.get_geotag_rows().row_data(i).unwrap().said.to_string())
            .collect();
        assert_eq!(
            said,
            [
                "0 s from a point",
                // Its own at the meridian, the track's 10:10:20 a
                // hundredth of a degree east of it.
                "has a position 1.1 km from the track's",
                "no point within 5 min",
                "no capture time"
            ]
        );
        assert_eq!(app.get_geotag_count(), 1);
        assert!(app.get_geotag_ready());
        // The lines of frames left as they are stand out.
        let off: Vec<bool> = (0..4)
            .map(|i| app.get_geotag_rows().row_data(i).unwrap().off)
            .collect();
        assert_eq!(off, [false, false, true, true]);
        // The axis: the walk's one segment, and a tick for each timed
        // frame, marked placed, kept and off the track.
        assert_eq!(app.get_geotag_bars().row_count(), 1);
        let marks: Vec<i32> = (0..app.get_geotag_ticks().row_count())
            .map(|i| app.get_geotag_ticks().row_data(i).unwrap().mark)
            .collect();
        assert_eq!(marks, [0, 1, 2]);
        assert!(app.get_geotag_axis_from().ends_with(" UTC"));
        // The drawing: the walk's line, and a mark for each frame found
        // on it by its line, the one keeping its position apart.
        assert!(app.get_geotag_path().starts_with("M "));
        let marks: Vec<(i32, bool)> = (0..app.get_geotag_marks().row_count())
            .map(|i| {
                let m = app.get_geotag_marks().row_data(i).unwrap();
                (m.row, m.kept)
            })
            .collect();
        assert_eq!(marks, [(0, false), (1, true)]);

        // Replace: the frame with a position takes the track's.
        app.set_geotag_replace(true);
        show(&mut state.borrow_mut(), &app);
        assert_eq!(app.get_geotag_count(), 2);
        assert!(app.get_geotag_summary().contains("will be replaced"));
        // Further than 50 m: its line says how far and is marked, and
        // the summary counts it. Its 10:10:20 lies between the points at
        // 10:10 and 10:11, 20 s from the nearer.
        let b = app.get_geotag_rows().row_data(1).unwrap();
        assert_eq!(
            b.said.as_str(),
            "20 s from a point; moves its position 1.1 km"
        );
        assert!(b.far);
        assert!(
            app.get_geotag_summary()
                .contains("1 replaced position moves more than 50 m"),
            "{}",
            app.get_geotag_summary()
        );
        // Left out, it moves nothing, and nothing is marked.
        app.invoke_geotag_row_clicked(1);
        assert!(!app.get_geotag_rows().row_data(1).unwrap().far);
        assert!(!app.get_geotag_summary().contains("more than"));
        app.invoke_geotag_row_clicked(1);
        // A clock two hours fast, corrected, brings c on.
        app.set_geotag_correction("-2:00:00".into());
        show(&mut state.borrow_mut(), &app);
        let c = app.get_geotag_rows().row_data(2).unwrap().said.to_string();
        assert_eq!(c, "0 s from a point");
        // A correction that does not read leaves Geotag off, and the
        // axis the track's with no frames on it.
        app.set_geotag_correction("soon".into());
        show(&mut state.borrow_mut(), &app);
        assert!(!app.get_geotag_ready());
        assert_eq!(app.get_geotag_bars().row_count(), 1);
        assert_eq!(app.get_geotag_ticks().row_count(), 0);
        assert_eq!(app.get_geotag_marks().row_count(), 0);
        assert!(app.get_geotag_refusal().contains("+1:00:00"));
    }

    /// Geotag places the frames the plan places, as one step culling's
    /// undo takes back whole; Cancel places nothing.
    #[test]
    fn geotag_places_the_frames_in_one_step_and_undo_takes_it_back() {
        let app = window(3);
        let (state, _worker) = state_for(&app, folder(3));
        app.invoke_select(0);
        state.borrow_mut().views.picked = vec![0, 1, 2];
        enter_cull(&mut state.borrow_mut(), &app, 0);
        app.invoke_geotag_asked();
        assert!(app.get_geotag_open());
        // No camera times under these: stand some in, and the track.
        {
            let mut st = state.borrow_mut();
            let asked = st.sheets.position.geotag.as_mut().unwrap();
            asked.frames[0].taken = greycard_core::exif::seconds_of("2026-11-21 10:05:00");
            asked.frames[1].taken = greycard_core::exif::seconds_of("2026-11-21 10:30:30");
            asked.track = Some(walk());
        }
        app.set_geotag_zone_index(fixed(0));
        app.invoke_geotag_edited();
        assert_eq!(app.get_geotag_count(), 2);
        // Cancel: nothing.
        app.invoke_geotag_answered(false);
        assert!(!app.get_geotag_open());
        let positions = |st: &State| -> Vec<Option<Position>> {
            st.sidecars
                .iter()
                .map(|s| s.meta.position.and_then(greycard_edit::meta::Place::at))
                .collect()
        };
        assert_eq!(positions(&state.borrow()), [None, None, None]);

        app.invoke_geotag_asked();
        {
            let mut st = state.borrow_mut();
            let asked = st.sheets.position.geotag.as_mut().unwrap();
            asked.frames[0].taken = greycard_core::exif::seconds_of("2026-11-21 10:05:00");
            asked.frames[1].taken = greycard_core::exif::seconds_of("2026-11-21 10:30:30");
            asked.track = Some(walk());
        }
        app.set_geotag_zone_index(fixed(0));
        app.invoke_geotag_edited();
        app.invoke_geotag_answered(true);
        assert!(!app.get_geotag_open());
        let placed = positions(&state.borrow());
        assert_eq!(placed[0], Position::new(0.0, 0.005, None));
        assert_eq!(placed[1], Position::new(0.0, 0.0305, None));
        assert_eq!(placed[2], None, "no capture time");
        assert_eq!(app.get_status().as_str(), "Geotagged 2 frames");
        app.invoke_undo();
        assert_eq!(positions(&state.borrow()), [None, None, None]);
    }

    /// The sheet opens on what the window knows, and each frame's XMP
    /// and head are read off the window's thread: until they land
    /// nothing is planned, a read for a sheet asked for again since is
    /// let go, and once landed another tool's position in the XMP is the
    /// frame's, kept for the window.
    #[test]
    fn the_frames_files_are_read_off_the_window_and_landed() {
        let dir =
            std::env::temp_dir().join(format!("greycard-geotag-reads-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let raw = dir.join("IMG_0001.CR3");
        std::fs::write(&raw, b"raw").unwrap();
        std::fs::write(
            greycard_edit_io::xmp::short_path(&raw),
            r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:exif="http://ns.adobe.com/exif/1.0/" exif:GPSLatitude="50,49.776720N" exif:GPSLongitude="0,51.426240W"/></rdf:RDF></x:xmpmeta>"#,
        )
        .unwrap();
        let app = window(1);
        let (state, _worker) = state_for(&app, vec![raw.clone()]);
        app.invoke_select(0);
        app.set_geotag_zones(ModelRc::new(VecModel::from(zone_names())));
        app.set_geotag_within_index(WITHINS.iter().position(|&s| s == WITHIN).unwrap() as i32);
        let unread = open(&mut state.borrow_mut(), &app).expect("a frame to geotag");
        assert_eq!(unread.len(), 1);
        assert!(unread[0].xmp && unread[0].head, "no row, nothing kept");
        let generation = state.borrow().sheets.position.geotag_asks;
        {
            let mut st = state.borrow_mut();
            let asked = st.sheets.position.geotag.as_mut().unwrap();
            assert!(asked.reading);
            assert_eq!(asked.frames[0].had, None, "nothing read yet");
            asked.frames[0].taken = greycard_core::exif::seconds_of("2026-11-21 10:05:00");
            asked.track = Some(walk());
        }
        app.set_geotag_zone_index(fixed(0));
        app.set_geotag_correction("+0:00:00".into());
        show(&mut state.borrow_mut(), &app);
        assert!(!app.get_geotag_ready(), "nothing planned while reading");
        assert_eq!(app.get_geotag_summary(), "");

        let read: Vec<Read> = unread.into_iter().map(Unread::read).collect();
        landed(&mut state.borrow_mut(), &app, generation - 1, Vec::new());
        assert!(
            state
                .borrow()
                .sheets
                .position
                .geotag
                .as_ref()
                .unwrap()
                .reading,
            "an older ask's read is let go"
        );
        landed(&mut state.borrow_mut(), &app, generation, read);
        let here = Position::new(50.829612, -0.857104, None);
        {
            let st = state.borrow();
            let asked = st.sheets.position.geotag.as_ref().unwrap();
            assert!(!asked.reading);
            assert_eq!(asked.frames[0].had, here, "the XMP's position");
            assert!(crate::panel::position::beside_kept(&st, &raw), "kept");
        }
        // The frame has no camera time to land: stand one in again.
        state
            .borrow_mut()
            .sheets
            .position
            .geotag
            .as_mut()
            .unwrap()
            .frames[0]
            .taken = greycard_core::exif::seconds_of("2026-11-21 10:05:00");
        show(&mut state.borrow_mut(), &app);
        assert!(
            app.get_geotag_summary().contains("already have a position"),
            "{}",
            app.get_geotag_summary()
        );
        drop(state);
        crate::testing::remove_dir_retry(&dir);
    }

    /// The track line says each file read, the points, and the span in
    /// UTC, so a camera's times can be laid against it by eye.
    #[test]
    fn the_track_line_says_its_span_in_utc() {
        let app = window(1);
        let (state, _worker) = state_for(&app, folder(1));
        state.borrow_mut().sheets.position.geotag = Some(Asked::new(
            vec![chosen("a.tif", Some("2026-11-21 11:30:00"), false)],
            None,
        ));
        took(
            &mut state.borrow_mut(),
            &app,
            Ok(vec![(PathBuf::from("/walks/walk.gpx"), Ok(walk()))]),
        );
        assert_eq!(
            app.get_geotag_track(),
            "walk.gpx, 61 points, 2026-11-21 10:00:00\u{2013}11:00:00 UTC"
        );
    }

    /// A file that would not read is named on the track line, and why
    /// goes to the log alone.
    #[test]
    fn a_track_that_would_not_read_is_named_and_why_is_logged() {
        let app = window(1);
        let (state, _worker) = state_for(&app, folder(1));
        state.borrow_mut().sheets.position.geotag = Some(Asked::new(
            vec![chosen("a.tif", Some("2026-11-21 11:30:00"), false)],
            None,
        ));
        took(
            &mut state.borrow_mut(),
            &app,
            Ok(vec![
                (PathBuf::from("/walks/walk.gpx"), Ok(walk())),
                (PathBuf::from("/walks/bad.gpx"), Err(gpx::Error::NoPoints)),
            ]),
        );
        assert_eq!(
            app.get_geotag_track(),
            "walk.gpx, 61 points, 2026-11-21 10:00:00\u{2013}11:00:00 UTC; bad.gpx would not read"
        );
    }

    /// A frame whose camera said its zone is read in it under "As the
    /// camera recorded it", where the sheet opens when any frame says
    /// one; a zone chosen that the frames disagree with is warned of,
    /// and frames that say none are counted under the cameras' own.
    #[test]
    fn the_cameras_own_zone_matches_and_a_zone_against_it_is_warned_of() {
        let app = window(1);
        let (state, _worker) = state_for(&app, folder(1));
        app.set_geotag_zones(ModelRc::new(VecModel::from(zone_names())));
        app.set_geotag_withins(ModelRc::new(VecModel::from(
            WITHINS
                .iter()
                .map(|&s| within_words(s).into())
                .collect::<Vec<slint::SharedString>>(),
        )));
        app.set_geotag_within_index(WITHINS.iter().position(|&s| s == WITHIN).unwrap() as i32);
        app.set_geotag_correction("+0:00:00".into());
        // On summer time in November: 11:30 at +01:00 is 10:30 UTC, on
        // the walk; read at UTC it is past the walk's end.
        let summer = Chosen {
            zone: Some(60),
            ..chosen("a.tif", Some("2026-11-21 11:30:00"), false)
        };
        let silent = chosen("b.tif", Some("2026-11-21 10:30:00"), false);
        assert_eq!(first_zone(std::slice::from_ref(&summer)), fixed(60));
        assert_eq!(first_zone(std::slice::from_ref(&silent)), THIS_COMPUTER);
        state.borrow_mut().sheets.position.geotag = Some(Asked::new(vec![summer], Some(walk())));
        app.set_geotag_zone_index(AS_RECORDED);
        show(&mut state.borrow_mut(), &app);
        assert_eq!(app.get_geotag_count(), 1);
        assert_eq!(app.get_geotag_warning(), "");
        app.set_geotag_zone_index(fixed(0));
        show(&mut state.borrow_mut(), &app);
        assert_eq!(app.get_geotag_count(), 0);
        assert_eq!(
            app.get_geotag_warning(),
            "1 frame says its camera's clock was at UTC+01:00, not the zone chosen."
        );
        // A frame that says no zone is counted under the cameras' own.
        state
            .borrow_mut()
            .sheets
            .position
            .geotag
            .as_mut()
            .unwrap()
            .frames
            .push(silent);
        app.set_geotag_zone_index(AS_RECORDED);
        show(&mut state.borrow_mut(), &app);
        assert_eq!(
            app.get_geotag_warning(),
            "1 frame says no zone and is read at this computer's."
        );
    }

    /// The sheet opens on the zone the first frame's camera said, named
    /// in the list; where the cameras said more than one it says which,
    /// and how many frames the zone chosen reads against their own.
    #[test]
    fn the_sheet_opens_on_the_first_camera_zone_and_warns_of_others() {
        let app = window(1);
        let (state, _worker) = state_for(&app, folder(1));
        app.set_geotag_zones(ModelRc::new(VecModel::from(zone_names())));
        app.set_geotag_within_index(WITHINS.iter().position(|&s| s == WITHIN).unwrap() as i32);
        app.set_geotag_correction("+0:00:00".into());
        let said = |name: &str, zone| Chosen {
            zone,
            ..chosen(name, Some("2026-11-21 11:30:00"), false)
        };
        let frames = vec![
            said("a.tif", None),
            said("b.tif", Some(60)),
            said("c.tif", Some(120)),
        ];
        assert_eq!(first_zone(&frames), fixed(60));
        // A zone the list does not offer: each frame's own.
        assert_eq!(first_zone(&[said("d.tif", Some(17))]), AS_RECORDED);
        state.borrow_mut().sheets.position.geotag = Some(Asked::new(frames, Some(walk())));
        app.set_geotag_zone_index(fixed(60));
        show(&mut state.borrow_mut(), &app);
        assert_eq!(
            app.get_geotag_warning(),
            "The frames' cameras said more than one zone: UTC+01:00, UTC+02:00. The sheet \
             opens on the first; \"As the camera recorded it\" reads each frame in its own.\n\
             1 frame says its camera's clock was at UTC+02:00, not the zone chosen."
        );
        // Each frame in its own: only the one that says none is told of.
        app.set_geotag_zone_index(AS_RECORDED);
        show(&mut state.borrow_mut(), &app);
        assert_eq!(
            app.get_geotag_warning(),
            "1 frame says no zone and is read at this computer's."
        );
    }

    /// The axis spans the track and the frames, and the drawing opens on
    /// the part of it the frames found on the track take. The button
    /// under the bar shows the whole, and from anything wider than the
    /// frames' part zooms back to it; a part narrower draws only its
    /// frames and says its times. Each tick names its frame's line, for
    /// the pointer over the line.
    #[test]
    fn the_drawing_opens_on_the_frames_and_a_button_shows_the_whole() {
        let app = window(1);
        let (state, _worker) = state_for(&app, folder(1));
        app.set_geotag_zones(ModelRc::new(VecModel::from(zone_names())));
        app.set_geotag_zone_index(fixed(0));
        app.set_geotag_within_index(WITHINS.iter().position(|&s| s == WITHIN).unwrap() as i32);
        app.set_geotag_correction("+0:00:00".into());
        view_anew(&app);
        state.borrow_mut().sheets.position.geotag = Some(Asked::new(
            vec![
                chosen("a.tif", Some("2026-11-21 10:20:00"), false),
                chosen("b.tif", Some("2026-11-21 10:30:00"), false),
            ],
            Some(walk()),
        ));
        app.set_geotag_open(true);
        show(&mut state.borrow_mut(), &app);
        let rows = |app: &App| -> Vec<i32> {
            (0..app.get_geotag_marks().row_count())
                .map(|i| app.get_geotag_marks().row_data(i).unwrap().row)
                .collect()
        };
        let view = |app: &App| (app.get_geotag_view_from(), app.get_geotag_view_to());
        assert!(app.get_geotag_drawn());
        // The walk's hour, and three minutes (a twentieth) each side.
        assert_eq!(app.get_geotag_axis_from(), "09:57 UTC");
        assert_eq!(app.get_geotag_axis_to(), "11:03 UTC");
        // Drawn: the frames' ten minutes and the tolerance's five each
        // side, 18 to 38 of the axis's 66.
        let frames = (18.0 / 66.0, 38.0 / 66.0);
        assert!(near(view(&app), frames), "{:?}", view(&app));
        assert!(app.get_geotag_framed());
        assert!(!app.get_geotag_view_words().is_empty(), "zoomed");
        assert_eq!(rows(&app), [0, 1]);
        let ticks: Vec<i32> = (0..app.get_geotag_ticks().row_count())
            .map(|i| app.get_geotag_ticks().row_data(i).unwrap().row)
            .collect();
        assert_eq!(ticks, [0, 1]);
        // How far apart the two frames' dots are drawn: the walk is a
        // straight line, so any part of it fits the box as the same
        // line, and the narrowing shows in the dots alone.
        let apart = |app: &App| {
            let m = app.get_geotag_marks();
            (m.row_data(1).unwrap().x - m.row_data(0).unwrap().x).abs()
        };
        let framed = apart(&app);

        // Show the whole track: a third of the walk was drawn across
        // the box, so the dots come three times closer.
        assert_eq!(zoom_words(&app), "Show the whole track");
        zoom_button(&app).invoke_accessible_default_action();
        assert!(near(view(&app), (0.0, 1.0)), "{:?}", view(&app));
        assert_eq!(app.get_geotag_view_words(), "", "the whole");
        assert_eq!(rows(&app), [0, 1]);
        assert!(framed > 2.5 * apart(&app), "{framed} {}", apart(&app));
        // Wider than the frames' part, a step out of it or the whole:
        // the button zooms back to it.
        assert_eq!(zoom_words(&app), "Zoom to the frames");
        zoom_button(&app).invoke_accessible_default_action();
        assert!(near(view(&app), frames), "{:?}", view(&app));
        app.set_geotag_view_from(frames.0 - 0.05);
        assert_eq!(zoom_words(&app), "Zoom to the frames");

        // Narrower, 10:28 to 10:35: b alone, a further than the
        // tolerance off; the button shows the whole.
        app.set_geotag_view_from(31.0 / 66.0);
        app.set_geotag_view_to(frames.1);
        viewed(&state.borrow(), &app);
        assert!(app.get_geotag_view_words().ends_with("10:35:00 UTC"));
        assert_eq!(rows(&app), [1]);
        assert_eq!(zoom_words(&app), "Show the whole track");
        // Moved by hand, the part drawn stays as a field moves the
        // frames.
        app.set_geotag_within_index(WITHINS.iter().position(|&s| s == 60).unwrap() as i32);
        show(&mut state.borrow_mut(), &app);
        assert!(
            near(view(&app), (31.0 / 66.0, frames.1)),
            "{:?}",
            view(&app)
        );
    }

    /// With no frame found on the track the drawing opens on the whole,
    /// and the button has no frames to zoom to; once a field finds some,
    /// the drawing takes their part.
    #[test]
    fn with_no_frame_on_the_track_the_drawing_opens_on_the_whole() {
        let app = window(1);
        let (state, _worker) = state_for(&app, folder(1));
        app.set_geotag_zones(ModelRc::new(VecModel::from(zone_names())));
        app.set_geotag_zone_index(fixed(0));
        app.set_geotag_within_index(WITHINS.iter().position(|&s| s == WITHIN).unwrap() as i32);
        // Five hours out: every frame past the track's end.
        app.set_geotag_correction("+5:00:00".into());
        view_anew(&app);
        state.borrow_mut().sheets.position.geotag = Some(Asked::new(
            vec![
                chosen("a.tif", Some("2026-11-21 10:20:00"), false),
                chosen("b.tif", Some("2026-11-21 10:30:00"), false),
            ],
            Some(walk()),
        ));
        app.set_geotag_open(true);
        show(&mut state.borrow_mut(), &app);
        let view = |app: &App| (app.get_geotag_view_from(), app.get_geotag_view_to());
        assert!(near(view(&app), (0.0, 1.0)), "{:?}", view(&app));
        assert!(!app.get_geotag_framed());
        assert!(app.get_geotag_path().starts_with("M "), "the track drawn");
        assert_eq!(app.get_geotag_marks().row_count(), 0);
        assert_eq!(zoom_words(&app), "Zoom to the frames");
        // Off: a press does nothing.
        zoom_button(&app).invoke_accessible_default_action();
        assert!(near(view(&app), (0.0, 1.0)), "{:?}", view(&app));
        // Zoomed by hand, the button shows the whole again.
        app.set_geotag_view_from(0.5);
        assert_eq!(zoom_words(&app), "Show the whole track");
        zoom_button(&app).invoke_accessible_default_action();
        assert!(near(view(&app), (0.0, 1.0)), "{:?}", view(&app));

        // The clock corrected: the frames are found, and the drawing,
        // left on the whole, takes their part.
        app.set_geotag_correction("+0:00:00".into());
        show(&mut state.borrow_mut(), &app);
        assert!(app.get_geotag_framed());
        assert!(
            near(view(&app), (18.0 / 66.0, 38.0 / 66.0)),
            "{:?}",
            view(&app)
        );
        assert_eq!(app.get_geotag_marks().row_count(), 2);
    }

    /// The button under the bar, and the words it says.
    fn zoom_button(app: &App) -> i_slint_backend_testing::ElementHandle {
        let found: Vec<_> =
            i_slint_backend_testing::ElementHandle::find_by_element_id(app, "GeotagSheet::zoom")
                .collect();
        assert_eq!(found.len(), 1, "one zoom button on the sheet");
        found.into_iter().next().unwrap()
    }

    fn zoom_words(app: &App) -> String {
        crate::testing::words_of(&zoom_button(app))
    }

    /// The narrowest part the bar zooms to is the frames' part at its
    /// narrowest, widened about its middle, and a part that is the
    /// whole is no part.
    #[test]
    fn the_frames_part_is_held_to_the_bars_least_and_short_of_the_whole() {
        let span = (0, 100_000);
        let (a, b) = frames_part(span, (49_950, 50_050)).unwrap();
        assert!(near((a, b), (0.495, 0.505)), "{a} {b}");
        let (a, b) = frames_part(span, (99_900, 100_000)).unwrap();
        assert!(near((a, b), (0.99, 1.0)), "{a} {b}");
        assert_eq!(frames_part(span, (0, 100_000)), None);
        assert_eq!(frames_part(span, (-10, 100_010)), None);
    }

    /// The bar under the axis takes the keys from a press on it: plus
    /// zooms about the part's middle, the arrows pan a tenth of the part,
    /// Home goes to the start, minus zooms back out, and each move draws
    /// the track again. Escape is still the sheet's.
    #[test]
    fn the_pan_bar_takes_the_keys_once_pressed() {
        use i_slint_backend_testing::ElementHandle;
        use slint::platform::Key;
        let app = window(1);
        let (state, _worker) = state_for(&app, folder(1));
        app.set_geotag_zones(ModelRc::new(VecModel::from(zone_names())));
        app.set_geotag_zone_index(fixed(0));
        app.set_geotag_within_index(WITHINS.iter().position(|&s| s == WITHIN).unwrap() as i32);
        app.set_geotag_correction("+0:00:00".into());
        view_anew(&app);
        state.borrow_mut().sheets.position.geotag = Some(Asked::new(
            vec![
                chosen("a.tif", Some("2026-11-21 10:20:00"), false),
                chosen("b.tif", Some("2026-11-21 10:30:00"), false),
            ],
            Some(walk()),
        ));
        app.set_geotag_open(true);
        show(&mut state.borrow_mut(), &app);
        // From the whole, not the frames' part it opens on.
        app.set_geotag_view_from(0.0);
        app.set_geotag_view_to(1.0);
        viewed(&state.borrow(), &app);
        let bar: Vec<_> =
            ElementHandle::find_by_element_id(&app, "GeotagSheet::track-window").collect();
        assert_eq!(bar.len(), 1, "one bar on the sheet");
        let (at, size) = (bar[0].absolute_position(), bar[0].size());
        click(&app, at.x + size.width / 2.0, at.y + size.height / 2.0);
        let view = |app: &App| (app.get_geotag_view_from(), app.get_geotag_view_to());
        assert!(
            near(view(&app), (0.0, 1.0)),
            "a press on the whole thumb moves nothing"
        );

        press(&app, "+");
        assert!(near(view(&app), (0.1, 0.9)), "{:?}", view(&app));
        assert!(
            !app.get_geotag_view_words().is_empty(),
            "drawn again, its times said"
        );
        press(&app, Key::RightArrow);
        assert!(near(view(&app), (0.18, 0.98)), "{:?}", view(&app));
        press(&app, Key::Home);
        assert!(near(view(&app), (0.0, 0.8)), "{:?}", view(&app));
        press(&app, "-");
        assert!(near(view(&app), (0.0, 1.0)), "{:?}", view(&app));
        assert_eq!(app.get_geotag_view_words(), "", "the whole again");

        press(&app, Key::Escape);
        assert!(!app.get_geotag_open(), "Escape closes the sheet");
    }

    /// The wheel over the drawing zooms as over the bar, about the time
    /// of the place pointed at: the walk's start at its west end, its
    /// end at its east end, and the whole again on the way out.
    #[test]
    fn the_wheel_over_the_drawing_zooms_about_the_place_pointed_at() {
        use i_slint_backend_testing::ElementHandle;
        use slint::platform::WindowEvent;
        let app = window(1);
        let (state, _worker) = state_for(&app, folder(1));
        app.set_geotag_zones(ModelRc::new(VecModel::from(zone_names())));
        app.set_geotag_zone_index(fixed(0));
        app.set_geotag_within_index(WITHINS.iter().position(|&s| s == WITHIN).unwrap() as i32);
        app.set_geotag_correction("+0:00:00".into());
        view_anew(&app);
        state.borrow_mut().sheets.position.geotag = Some(Asked::new(
            vec![chosen("a.tif", Some("2026-11-21 10:20:00"), false)],
            Some(walk()),
        ));
        app.set_geotag_open(true);
        show(&mut state.borrow_mut(), &app);
        let view = |app: &App| (app.get_geotag_view_from(), app.get_geotag_view_to());
        let drawing: Vec<_> =
            ElementHandle::find_by_element_id(&app, "GeotagSheet::drawing").collect();
        assert_eq!(drawing.len(), 1, "one drawing on the sheet");
        let (at, size) = (drawing[0].absolute_position(), drawing[0].size());
        let wheel = |x: f32, delta_y: f32| {
            app.window().dispatch_event(WindowEvent::PointerScrolled {
                position: slint::LogicalPosition::new(at.x + x, at.y + size.height / 2.0),
                delta_x: 0.0,
                delta_y,
            });
        };
        // The walk, 10:00 to 11:00 on an axis 09:57 to 11:03, drawn
        // west to east across the box.
        let (start, end) = (3.0 / 66.0, 63.0 / 66.0);
        for (x, pivot) in [(2.0, start), (size.width - 2.0, end)] {
            app.set_geotag_view_from(0.0);
            app.set_geotag_view_to(1.0);
            viewed(&state.borrow(), &app);
            wheel(x, 60.0);
            let want = (pivot * 0.2, pivot * 0.2 + 0.8);
            assert!(near(view(&app), want), "{:?} {want:?}", view(&app));
            assert!(
                !app.get_geotag_view_words().is_empty(),
                "drawn again, its times said"
            );
            wheel(x, -60.0);
            assert!(near(view(&app), (0.0, 1.0)), "{:?}", view(&app));
        }
    }

    /// A click on a line Geotag writes leaves its frame out, and a click
    /// on it again puts it back; a line it leaves as it is anyway takes
    /// no click. A frame left out stays out as the fields change, Replace
    /// turned on included, and the count and the summary follow.
    #[test]
    fn a_click_on_a_line_leaves_its_frame_out_and_again_puts_it_back() {
        let app = window(1);
        let (state, _worker) = state_for(&app, folder(1));
        app.set_geotag_zones(ModelRc::new(VecModel::from(zone_names())));
        app.set_geotag_zone_index(fixed(0));
        app.set_geotag_within_index(WITHINS.iter().position(|&s| s == WITHIN).unwrap() as i32);
        app.set_geotag_correction("+0:00:00".into());
        app.set_geotag_replace(false);
        state.borrow_mut().sheets.position.geotag = Some(Asked::new(
            vec![
                chosen("a.tif", Some("2026-11-21 10:05:00"), false),
                chosen("b.tif", Some("2026-11-21 10:30:00"), true),
                chosen("c.tif", Some("2026-11-21 13:00:00"), false),
            ],
            Some(walk()),
        ));
        show(&mut state.borrow_mut(), &app);
        let lines = |app: &App| -> Vec<(bool, bool)> {
            (0..3)
                .map(|i| {
                    let r = app.get_geotag_rows().row_data(i).unwrap();
                    (r.will, r.left)
                })
                .collect()
        };
        assert_eq!(lines(&app), [(true, false), (false, false), (false, false)]);
        assert_eq!(app.get_geotag_count(), 1);

        app.invoke_geotag_row_clicked(0);
        assert_eq!(lines(&app)[0], (false, true));
        assert_eq!(app.get_geotag_count(), 0);
        assert!(!app.get_geotag_ready());
        assert!(app.get_geotag_summary().contains("left out by hand"));
        // A line kept, or off the track, takes no click.
        app.invoke_geotag_row_clicked(1);
        app.invoke_geotag_row_clicked(2);
        assert_eq!(lines(&app), [(false, true), (false, false), (false, false)]);

        // Replace on: b is written, a stays out until clicked back.
        app.set_geotag_replace(true);
        show(&mut state.borrow_mut(), &app);
        assert_eq!(lines(&app), [(false, true), (true, false), (false, false)]);
        app.invoke_geotag_row_clicked(0);
        assert_eq!(lines(&app), [(true, false), (true, false), (false, false)]);
        assert_eq!(app.get_geotag_count(), 2);
        assert!(!app.get_geotag_summary().contains("left out"));
    }

    /// A click on a frame's dot picks its line, and a second click lets
    /// it go; a click on another dot picks that one instead.
    #[test]
    fn a_click_on_a_dot_picks_its_line() {
        use i_slint_backend_testing::ElementHandle;
        let app = window(1);
        let (state, _worker) = state_for(&app, folder(1));
        app.set_geotag_zones(ModelRc::new(VecModel::from(zone_names())));
        app.set_geotag_zone_index(fixed(0));
        app.set_geotag_within_index(WITHINS.iter().position(|&s| s == WITHIN).unwrap() as i32);
        app.set_geotag_correction("+0:00:00".into());
        app.set_geotag_picked(-1);
        view_anew(&app);
        state.borrow_mut().sheets.position.geotag = Some(Asked::new(
            vec![
                chosen("a.tif", Some("2026-11-21 10:20:00"), false),
                chosen("b.tif", Some("2026-11-21 10:30:00"), false),
            ],
            Some(walk()),
        ));
        app.set_geotag_open(true);
        show(&mut state.borrow_mut(), &app);
        let click_dot = |i: usize| {
            let dots: Vec<_> =
                ElementHandle::find_by_element_id(&app, "GeotagSheet::dot").collect();
            assert_eq!(dots.len(), 2, "a dot for each frame on the track");
            let (at, size) = (dots[i].absolute_position(), dots[i].size());
            click(&app, at.x + size.width / 2.0, at.y + size.height / 2.0);
        };
        click_dot(1);
        assert_eq!(app.get_geotag_picked(), 1);
        click_dot(0);
        assert_eq!(app.get_geotag_picked(), 0, "another dot picks its own line");
        click_dot(0);
        assert_eq!(app.get_geotag_picked(), -1, "a second click lets it go");
    }

    /// A frame's line says the zone its camera's clock was in, where the
    /// camera said one.
    #[test]
    fn a_frame_s_time_says_its_camera_s_zone() {
        assert_eq!(
            time_words("2026-11-21 13:45:46", Some(60)),
            "2026-11-21 13:45:46 +01:00"
        );
        assert_eq!(
            time_words("2026-11-21 13:45:46", Some(-210)),
            "2026-11-21 13:45:46 -03:30"
        );
        assert_eq!(
            time_words("2026-11-21 13:45:46", None),
            "2026-11-21 13:45:46"
        );
        assert_eq!(time_words("", Some(60)), "");
    }

    /// Set, beside a frame of a clock and the time it shows, puts the
    /// correction between them in its field; nonsense, or a frame with
    /// no time, says why and leaves the field.
    #[test]
    fn a_clock_photo_sets_the_correction() {
        let app = window(1);
        let (state, _worker) = state_for(&app, folder(1));
        app.set_geotag_correction("+0:00:00".into());
        state.borrow_mut().sheets.position.geotag = Some(Asked::new(
            vec![
                chosen("clock.tif", Some("2026-11-21 14:03:10"), false),
                chosen("dark.tif", None, false),
            ],
            None,
        ));
        app.set_geotag_clock_index(0);
        app.set_geotag_clock_time("14:05:20".into());
        clock_set(&mut state.borrow_mut(), &app);
        let set = crate::panel::time_shift::parse_delta(&app.get_geotag_correction());
        assert_eq!(set, Some(130));
        assert!(
            app.get_geotag_clock_said()
                .starts_with("Clock correction set to ")
        );
        app.set_geotag_clock_time("soon".into());
        clock_set(&mut state.borrow_mut(), &app);
        assert!(app.get_geotag_clock_said().contains("14:05:20"));
        app.set_geotag_clock_index(1);
        app.set_geotag_clock_time("14:05:20".into());
        clock_set(&mut state.borrow_mut(), &app);
        assert!(app.get_geotag_clock_said().contains("no capture time"));
        assert_eq!(
            crate::panel::time_shift::parse_delta(&app.get_geotag_correction()),
            Some(130),
            "the field as it was"
        );
    }

    /// Under "As the camera recorded it" the clock is read in this
    /// computer's zone and the frame in its camera's: a camera on
    /// +01:00 reading 14:00 beside a clock that shows the same moment
    /// on this computer's time was right, and Set says so
    /// (jessolmstead/greycard#619).
    #[test]
    fn a_clock_photo_counts_the_camera_s_zone_once() {
        let app = window(1);
        let (state, _worker) = state_for(&app, folder(1));
        app.set_geotag_zones(ModelRc::new(VecModel::from(zone_names())));
        app.set_geotag_zone_index(AS_RECORDED);
        app.set_geotag_correction("+0:00:00".into());
        let taken = greycard_core::exif::seconds_of("2026-11-21 14:00:00").unwrap();
        state.borrow_mut().sheets.position.geotag = Some(Asked::new(
            vec![Chosen {
                zone: Some(60),
                ..chosen("clock.tif", Some("2026-11-21 14:00:00"), false)
            }],
            None,
        ));
        // 13:00 UTC, on this computer's clock.
        let moment = taken - 3600;
        let shown = geotag::utc_words((moment + local_offset(taken)) * 1000);
        app.set_geotag_clock_index(0);
        app.set_geotag_clock_time(shown.into());
        clock_set(&mut state.borrow_mut(), &app);
        assert_eq!(app.get_geotag_correction(), "+0:00:00");
    }

    #[test]
    fn an_end_of_the_axis_is_its_time_of_day_in_utc() {
        let ms = greycard_core::exif::seconds_of("2026-11-21 09:05:07").unwrap() * 1000;
        assert_eq!(axis_end_words(ms), "09:05 UTC");
        assert_eq!(mark_of(geotag::Mark::Beyond), 3);
    }

    /// After a geotag the status line says how many frames were placed,
    /// and of those found that had a position, how many took the
    /// track's and how many kept their own.
    #[test]
    fn a_geotag_says_what_became_of_the_positions_there_were() {
        let found = geotag::Match {
            position: Position::new(0.0, 0.0, None).unwrap(),
            gap: 0,
        };
        let plan = [
            Outcome::Placed {
                found,
                replacing: false,
            },
            Outcome::Placed {
                found,
                replacing: true,
            },
            Outcome::Kept(found),
            Outcome::Kept(found),
            Outcome::Outside,
            Outcome::Untimed,
        ];
        let already = Already::of(&plan);
        assert_eq!(
            already,
            Already {
                replaced: 1,
                kept: 2
            }
        );
        assert_eq!(
            geotagged_words(2, already),
            "Geotagged 2 frames. Replaced the position on 1 frame. \
             Kept the image's position on 2 frames"
        );
        assert_eq!(geotagged_words(1, Already::default()), "Geotagged 1 frame");
    }

    /// A distance reads in metres under a kilometre and in kilometres to
    /// a tenth past it; a replaced position is marked only past 50 m,
    /// and a frame keeping its own, or placed where it had none, never.
    #[test]
    fn a_move_is_said_in_metres_and_marked_past_fifty() {
        assert_eq!(distance_words(3.4), "3 m");
        assert_eq!(distance_words(999.4), "999 m");
        assert_eq!(distance_words(999.6), "1.0 km");
        assert_eq!(distance_words(12_345.0), "12.3 km");
        let found = |lon| geotag::Match {
            position: Position::new(0.0, lon, None).unwrap(),
            gap: 0,
        };
        let had = Position::new(0.0, 0.0, None);
        let replaces = |lon| Outcome::Placed {
            found: found(lon),
            replacing: true,
        };
        // A ten-thousandth of a degree is 11 m; a thousandth, 111 m.
        assert!(!moves_far(had, Some(&replaces(0.0001))));
        assert!(moves_far(had, Some(&replaces(0.001))));
        assert!(!moves_far(had, Some(&Outcome::Kept(found(0.001)))));
        let fresh = Outcome::Placed {
            found: found(0.001),
            replacing: false,
        };
        assert!(!moves_far(None, Some(&fresh)));
        assert_eq!(moved_by(None, Some(&fresh)), None);
        let m = moved_by(had, Some(&Outcome::Kept(found(0.001)))).unwrap();
        assert!((m - 111.2).abs() < 0.1, "{m}");
    }

    #[test]
    fn a_gap_and_a_tolerance_read_as_they_are_said() {
        assert_eq!(gap_words(0), "0 s from a point");
        assert_eq!(gap_words(2_400), "2 s from a point");
        assert_eq!(gap_words(59_400), "59 s from a point");
        assert_eq!(gap_words(150_000), "3 min from a point");
        assert_eq!(within_words(300), "5 min");
        assert_eq!(within_words(3600), "1 hour");
        assert_eq!(zone_names()[0], "As the camera recorded it");
        assert_eq!(zone_names()[1], "This computer's");
        assert_eq!(zone_names()[fixed(0) as usize], "UTC");
        assert_eq!(zone_names().len(), zones().len() + FIXED_FROM);
    }
}
