//! Where a frame was, from when it was taken and a track
//! (jessolmstead/greycard#318): what the Geotag from GPX sheet
//! previews and then writes.
//!
//! A camera's clock keeps no zone, so a frame's capture time is a wall
//! clock: greycard reads it as seconds as though it were UTC
//! (`greycard_core::exif::seconds_of`), the frame's shift already on
//! it. A geotag adds the sheet's clock correction, then takes off the
//! camera's zone at that wall time (the caller's to say, since "this
//! computer's" zone depends on the date), and looks the moment up on
//! the track, whose times are UTC.
//!
//! The rule, within one segment of the track and never across a break
//! in it: points either side within the tolerance are interpolated;
//! otherwise the nearest within it is taken; otherwise the frame is
//! not on the track. Over several segments an interpolated place wins
//! over a nearest one, and then the smaller gap.

use greycard_edit::meta::Position;

use crate::gpx::{Point, Track};

pub mod drawing;

/// The tolerance a geotag starts at, in seconds: five minutes.
pub const WITHIN: i64 = 5 * 60;

/// The tolerances offered, in seconds, [`WITHIN`] among them.
pub const WITHINS: [i64; 7] = [60, 120, WITHIN, 600, 900, 1800, 3600];

/// The zones a camera's clock is set to, in minutes east of UTC, west
/// first: every half hour from -12:00 to +14:00, and the four on a
/// quarter hour (Nepal's +05:45, Eucla's +08:45, and the Chatham
/// Islands' +12:45 and +13:45).
pub fn zones() -> Vec<i32> {
    let mut zones: Vec<i32> = (-24..=28).map(|half| half * 30).collect();
    zones.extend([5 * 60 + 45, 8 * 60 + 45, 12 * 60 + 45, 13 * 60 + 45]);
    zones.sort_unstable();
    zones
}

/// A zone by name: `UTC`, and `UTC+05:45` or `UTC-03:30` either side.
pub fn zone_name(minutes: i32) -> String {
    if minutes == 0 {
        return "UTC".into();
    }
    let sign = if minutes < 0 { '-' } else { '+' };
    let m = minutes.unsigned_abs();
    format!("UTC{sign}{:02}:{:02}", m / 60, m % 60)
}

/// A moment, in milliseconds since the epoch in UTC, as the sheet says
/// it: `YYYY-MM-DD HH:MM:SS`, the fraction of a second left off.
pub fn utc_words(ms: i64) -> String {
    let t = greycard_core::exif::date_time_at(ms.div_euclid(1000));
    match (t.get(..4), t.get(5..7), t.get(8..)) {
        (Some(y), Some(m), Some(rest)) if t.len() == 19 => format!("{y}-{m}-{rest}"),
        _ => t,
    }
}

/// A track's span ([`Track::span`]) in UTC: its first and last points'
/// times, the day said once when both fall on it.
pub fn span_words((first, last): (i64, i64)) -> String {
    let (a, b) = (utc_words(first), utc_words(last));
    match (a.get(..10), b.get(..10), b.get(11..)) {
        (Some(day), Some(other), Some(time)) if day == other => format!("{a}\u{2013}{time} UTC"),
        _ => format!("{a} \u{2013} {b} UTC"),
    }
}

/// The Earth's mean radius, in metres (IUGG's).
const EARTH_RADIUS: f64 = 6_371_008.8;

/// How far apart `a` and `b` are along the ground, in metres: the great
/// circle on a sphere of the Earth's mean radius (haversine), the
/// altitudes left out. Off from the ellipsoid by under half a percent,
/// which is centimetres at the distances a position replaced moves.
pub fn distance(a: Position, b: Position) -> f64 {
    let (la, lb) = (a.lat().to_radians(), b.lat().to_radians());
    let dlat = lb - la;
    let dlon = (b.lon() - a.lon()).to_radians();
    let h = (dlat / 2.0).sin().powi(2) + la.cos() * lb.cos() * (dlon / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS * h.sqrt().min(1.0).asin()
}

/// A frame's place on a track, and how far in time it was taken from
/// the nearest point, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    pub position: Position,
    pub gap: i64,
}

/// Where on `track` the moment `at` (milliseconds since the epoch, in
/// UTC) was, looking no further than `within` milliseconds either side;
/// none when no point is that near.
pub fn locate(track: &Track, at: i64, within: i64) -> Option<Match> {
    track
        .segments()
        .iter()
        .filter_map(|s| in_segment(s, at, within))
        .min_by_key(|&(between, m)| (!between, m.gap))
        .map(|(_, m)| m)
}

/// [`locate`] within one segment, sorted by time; with whether the
/// place lies between two points.
fn in_segment(points: &[Point], at: i64, within: i64) -> Option<(bool, Match)> {
    let next = points.partition_point(|p| p.at <= at);
    let before = next
        .checked_sub(1)
        .map(|i| &points[i])
        .filter(|p| at - p.at <= within);
    let after = points.get(next).filter(|p| p.at - at <= within);
    let found = |p: &Point, gap| Match {
        position: p.position,
        gap,
    };
    match (before, after) {
        (Some(b), _) if b.at == at => Some((true, found(b, 0))),
        (Some(b), Some(a)) => {
            let t = (at - b.at) as f64 / (a.at - b.at) as f64;
            Some((
                true,
                Match {
                    position: between(b.position, a.position, t),
                    gap: (at - b.at).min(a.at - at),
                },
            ))
        }
        (Some(b), None) => Some((false, found(b, at - b.at))),
        (None, Some(a)) => Some((false, found(a, a.at - at))),
        (None, None) => None,
    }
}

/// The place `t` of the way from `a` to `b`, along a straight line in
/// degrees, the short way across the date line. The altitude is
/// interpolated when both have one, else the nearer's.
fn between(a: Position, b: Position, t: f64) -> Position {
    let lerp = |x: f64, y: f64| x + (y - x) * t;
    let mut to = b.lon();
    if to - a.lon() > 180.0 {
        to -= 360.0;
    } else if a.lon() - to > 180.0 {
        to += 360.0;
    }
    let mut lon = lerp(a.lon(), to);
    if lon > 180.0 {
        lon -= 360.0;
    } else if lon < -180.0 {
        lon += 360.0;
    }
    let alt = match (a.alt(), b.alt()) {
        (Some(x), Some(y)) => Some(lerp(x, y)),
        _ if t < 0.5 => a.alt(),
        _ => b.alt(),
    };
    Position::new(lerp(a.lat(), b.lat()), lon, alt).unwrap_or(a)
}

/// The moment a frame was taken, in milliseconds since the epoch in
/// UTC: `taken` (its camera's wall clock as seconds, its shift on it)
/// moved by `correction` seconds, less the camera's zone at that wall
/// time, `zone` giving seconds east of UTC.
pub fn utc_of(taken: i64, correction: i64, zone: impl Fn(i64) -> i64) -> i64 {
    let local = taken.saturating_add(correction);
    local.saturating_sub(zone(local)).saturating_mul(1000)
}

/// The clock correction from a frame of a clock: the seconds that, with
/// the camera's zone taken off by [`utc_of`], take the frame's capture
/// time `taken` (its camera's wall clock) to the moment the clock in it
/// shows. The clock's time is a wall clock `ahead` seconds behind the
/// camera's zone: nought where the two are one zone, and the camera's
/// own zone less the sheet's where the camera recorded another, so the
/// gap between the zones is not counted as the clock being off. A
/// camera on +01:00 reading 14:00 beside a phone on UTC reading 13:00
/// is a clock that was right. `shown` is a time of day (`14:05`,
/// `14:05:20`), taken on whichever of the frame's day, the day before
/// or the day after puts it nearest, so a clock photographed either
/// side of midnight reads right; or a whole date and time, as the
/// index writes one. None for text that is neither.
pub fn correction_from_clock(taken: i64, shown: &str, ahead: i64) -> Option<i64> {
    wall_gap(taken, shown).map(|gap| gap.saturating_add(ahead))
}

/// The seconds from the wall clock `taken` to the one `shown` says, as
/// [`correction_from_clock`] reads it.
fn wall_gap(taken: i64, shown: &str) -> Option<i64> {
    let shown = shown.trim();
    if let Some(at) = greycard_core::exif::seconds_of(shown).filter(|_| shown.len() >= 16) {
        return Some(at - taken);
    }
    let parts: Vec<&str> = shown.split(':').collect();
    let number = |s: &str, most: i64| {
        (!s.is_empty() && s.len() <= 2 && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<i64>().ok())
            .flatten()
            .filter(|&n| n <= most)
    };
    let (h, m, s) = match parts.as_slice() {
        [h, m] => (number(h, 23)?, number(m, 59)?, 0),
        [h, m, s] => (number(h, 23)?, number(m, 59)?, number(s, 59)?),
        _ => return None,
    };
    let of_day = h * 3600 + m * 60 + s;
    let day = taken.div_euclid(86_400) * 86_400;
    (-1..=1)
        .map(|k| day + k * 86_400 + of_day - taken)
        .min_by_key(|c| c.abs())
}

/// A frame as a geotag sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    /// Its capture time as [`utc_of`] takes it; none when the frame
    /// has none.
    pub taken: Option<i64>,
    /// The zone its camera's clock said it was in, in minutes east of
    /// UTC (`OffsetTimeOriginal`); none when the file says none.
    pub zone: Option<i32>,
    /// Whether it has a position already: one set here, its XMP's,
    /// or its camera's.
    pub has_position: bool,
}

/// The zone a geotag reads the frames' clocks in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    /// Each frame's own ([`Frame::zone`]), and the fallback's for a
    /// frame that says none.
    Camera,
    /// The fallback's for every frame, whatever it says.
    Chosen,
}

/// The zone, in seconds east of UTC, frame `frame`'s clock is read in
/// at the wall time `local`: its own under [`Zone::Camera`] when it
/// says one, else `fallback`'s at that wall time.
pub fn zone_at(zone: Zone, frame: &Frame, local: i64, fallback: impl Fn(i64) -> i64) -> i64 {
    match (zone, frame.zone) {
        (Zone::Camera, Some(minutes)) => i64::from(minutes) * 60,
        _ => fallback(local),
    }
}

/// Where the zone chosen and the frames' own disagree: how many timed
/// frames say another zone than `fallback` gives at their wall time,
/// and the zone most of those say (the earliest-listed on a tie).
/// None when every frame that says a zone agrees.
pub fn disagreeing(
    frames: &[Frame],
    correction: i64,
    fallback: impl Fn(i64) -> i64,
) -> Option<(usize, i32)> {
    let mut said: Vec<(i32, usize)> = Vec::new();
    for f in frames {
        let (Some(taken), Some(own)) = (f.taken, f.zone) else {
            continue;
        };
        if fallback(taken.saturating_add(correction)) == i64::from(own) * 60 {
            continue;
        }
        match said.iter_mut().find(|(z, _)| *z == own) {
            Some((_, n)) => *n += 1,
            None => said.push((own, 1)),
        }
    }
    let total = said.iter().map(|(_, n)| n).sum();
    let most = said.iter().rev().max_by_key(|(_, n)| *n).map(|(z, _)| *z)?;
    Some((total, most))
}

/// The zones the frames' cameras said, each once, in the order the
/// frames first say them.
pub fn zones_said(frames: &[Frame]) -> Vec<i32> {
    frames
        .iter()
        .filter_map(|f| f.zone)
        .fold(Vec::new(), |mut said, z| {
            if !said.contains(&z) {
                said.push(z);
            }
            said
        })
}

/// What the sheet asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// Seconds added to the camera's clock.
    pub correction: i64,
    /// The tolerance, in seconds.
    pub within: i64,
    /// Whether a frame with a position already takes the track's.
    pub replace: bool,
}

/// What a geotag would do to a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// It takes the track's position; `replacing` one it had.
    Placed { found: Match, replacing: bool },
    /// It is on the track and keeps the position it has.
    Kept(Match),
    /// It is on the track and would take the track's position, but was
    /// left out by hand ([`leave_out`]): it stays as it is.
    LeftOut(Match),
    /// No point is near enough its time.
    Outside,
    /// It has no capture time to match by.
    Untimed,
}

/// `plan` with the frames `out` (places in it) left out: each that would
/// take the track's position is [`Outcome::LeftOut`] instead, and any
/// other is as it was, since it takes nothing to leave out.
pub fn leave_out(plan: &mut [Outcome], out: impl IntoIterator<Item = usize>) {
    for i in out {
        if let Some(o) = plan.get_mut(i)
            && let Outcome::Placed { found, .. } = *o
        {
            *o = Outcome::LeftOut(found);
        }
    }
}

/// When each of `frames` was taken, in milliseconds since the epoch in
/// UTC ([`utc_of`]), with the camera's zone said by `zone` for the frame
/// at its wall time ([`zone_at`]); none for a frame with no capture
/// time.
pub fn moments(
    frames: &[Frame],
    correction: i64,
    zone: impl Fn(&Frame, i64) -> i64,
) -> Vec<Option<i64>> {
    frames
        .iter()
        .map(|f| {
            f.taken
                .map(|taken| utc_of(taken, correction, |local| zone(f, local)))
        })
        .collect()
}

/// What a geotag would do to each of `frames`, in order, with the
/// camera's zone said by `zone` for the frame at its wall time, as
/// [`moments`] takes it.
pub fn plan(
    frames: &[Frame],
    track: &Track,
    zone: impl Fn(&Frame, i64) -> i64,
    settings: &Settings,
) -> Vec<Outcome> {
    let within = settings.within.saturating_mul(1000);
    frames
        .iter()
        .zip(moments(frames, settings.correction, zone))
        .map(|(f, at)| {
            let Some(at) = at else {
                return Outcome::Untimed;
            };
            match locate(track, at, within) {
                None => Outcome::Outside,
                Some(found) if f.has_position && !settings.replace => Outcome::Kept(found),
                Some(found) => Outcome::Placed {
                    found,
                    replacing: f.has_position,
                },
            }
        })
        .collect()
}

/// What the sheet's time axis draws: the track's segments and the
/// frames' moments laid on one line of time, each place a share of its
/// width, nought at the left.
#[derive(Debug, Clone, PartialEq)]
pub struct Axis {
    /// The moments at its ends, in milliseconds since the epoch in UTC.
    pub from: i64,
    pub to: i64,
    /// Each segment of the track, from its first point to its last: a
    /// break between two is a gap on the axis.
    pub segments: Vec<(f32, f32)>,
    /// Each timed frame, in order, and what a geotag does to it.
    pub ticks: Vec<Tick>,
}

/// A frame on the time axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tick {
    /// The frame's place among the frames asked about.
    pub frame: usize,
    /// Its share of the axis's width; a frame past an end sits there.
    pub at: f32,
    pub mark: Mark,
}

/// How a frame's tick is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// On the track, and it takes the track's position.
    Placed,
    /// On the track, and it keeps the position it has.
    Kept,
    /// On the track, and left out by hand: it stays as it is.
    LeftOut,
    /// Not on the track, within the axis.
    Outside,
    /// Not on the track, and further off than the axis reaches.
    Beyond,
}

/// The whole span of the time axis of `track` and the frames taken at
/// `moments`, in milliseconds since the epoch in UTC: the track and the
/// frames, a twentieth more each side; never further than four of the
/// track's lengths (at least an hour's) past either end, so one frame a
/// year off leaves the track something to see, and that frame sits at
/// the end as [`Mark::Beyond`]. None for a track with no points.
pub fn axis_span(track: &Track, moments: &[Option<i64>]) -> Option<(i64, i64)> {
    let (first, last) = track.span()?;
    let reach = (last - first).max(3_600_000).saturating_mul(4);
    let (lo_most, hi_most) = (first.saturating_sub(reach), last.saturating_add(reach));
    let timed = moments.iter().flatten().copied();
    let lo = timed.clone().fold(first, i64::min).max(lo_most);
    let hi = timed.fold(last, i64::max).min(hi_most);
    let pad = (hi.saturating_sub(lo) / 20).max(30_000);
    Some((lo.saturating_sub(pad), hi.saturating_add(pad)))
}

/// The time axis from `from` to `to` ([`axis_span`]) of `track` and the
/// frames taken at `moments`, each with its outcome in `plan`: the
/// segments that reach into it, and every timed frame, one past an end
/// held there.
pub fn axis(
    track: &Track,
    moments: &[Option<i64>],
    plan: &[Outcome],
    (from, to): (i64, i64),
) -> Axis {
    let width = to.saturating_sub(from).max(1) as f64;
    let share = |t: i64| ((t.saturating_sub(from) as f64 / width).clamp(0.0, 1.0)) as f32;
    let segments = track
        .segments()
        .iter()
        .filter_map(|s| Some((s.first()?.at, s.last()?.at)))
        .filter(|&(a, b)| b >= from && a <= to)
        .map(|(a, b)| (share(a), share(b)))
        .collect();
    let ticks = moments
        .iter()
        .zip(plan)
        .enumerate()
        .filter_map(|(frame, (m, o))| {
            let m = (*m)?;
            let mark = match o {
                Outcome::Placed { .. } => Mark::Placed,
                Outcome::Kept(_) => Mark::Kept,
                Outcome::LeftOut(_) => Mark::LeftOut,
                Outcome::Outside if m < from || m > to => Mark::Beyond,
                Outcome::Outside => Mark::Outside,
                Outcome::Untimed => return None,
            };
            Some(Tick {
                frame,
                at: share(m),
                mark,
            })
        })
        .collect();
    Axis {
        from,
        to,
        segments,
        ticks,
    }
}

/// The span of time the frames found on `track` were taken over, in
/// milliseconds since the epoch in UTC: their moments, `within`
/// milliseconds or a twentieth more each side, and no further than the
/// track, so a long day's recording can be shown only where the frames
/// were taken. None for a track with no points, or with no frame found
/// on it.
pub fn framed(
    track: &Track,
    moments: &[Option<i64>],
    plan: &[Outcome],
    within: i64,
) -> Option<(i64, i64)> {
    let (first, last) = track.span()?;
    let found = moments
        .iter()
        .zip(plan)
        .filter(|(_, o)| {
            matches!(
                o,
                Outcome::Placed { .. } | Outcome::Kept(_) | Outcome::LeftOut(_)
            )
        })
        .filter_map(|(m, _)| *m);
    let lo = found.clone().min()?;
    let hi = found.max()?;
    let pad = within.max(hi.saturating_sub(lo) / 20);
    let (lo, hi) = (lo.saturating_sub(pad), hi.saturating_add(pad));
    let (from, to) = (lo.max(first), hi.min(last));
    Some(if from < to { (from, to) } else { (lo, hi) })
}

/// The part of the span `(from, to)` between the shares `start` and
/// `end` of it, each held to 0 to 1 and in order.
pub fn part((from, to): (i64, i64), start: f32, end: f32) -> (i64, i64) {
    let length = to.saturating_sub(from) as f64;
    let at = |s: f32| from.saturating_add((f64::from(s.clamp(0.0, 1.0)) * length).round() as i64);
    let (a, b) = (at(start), at(end));
    (a.min(b), a.max(b))
}

/// The shares of the span `(from, to)` that the part `(a, b)` of it
/// starts and ends at, each held to 0 to 1: [`part`] the other way.
pub fn shares((from, to): (i64, i64), (a, b): (i64, i64)) -> (f32, f32) {
    let length = to.saturating_sub(from).max(1) as f64;
    let share = |t: i64| (t.saturating_sub(from) as f64 / length).clamp(0.0, 1.0) as f32;
    (share(a.min(b)), share(a.max(b)))
}

/// A plan counted, for the sheet's lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tally {
    pub frames: usize,
    /// On the track, placed, kept or left out.
    pub matched: usize,
    /// Of those placed or kept, the ones with a position already.
    pub already: usize,
    /// The ones that take the track's position: the button's count.
    pub placed: usize,
    /// On the track and left out by hand.
    pub left_out: usize,
    /// Not on the track, untimed included.
    pub outside: usize,
}

impl Tally {
    pub fn of(outcomes: &[Outcome]) -> Tally {
        outcomes.iter().fold(Tally::default(), |mut t, o| {
            t.frames += 1;
            match o {
                Outcome::Placed { replacing, .. } => {
                    t.matched += 1;
                    t.placed += 1;
                    t.already += usize::from(*replacing);
                }
                Outcome::Kept(_) => {
                    t.matched += 1;
                    t.already += 1;
                }
                Outcome::LeftOut(_) => {
                    t.matched += 1;
                    t.left_out += 1;
                }
                Outcome::Outside | Outcome::Untimed => t.outside += 1,
            }
            t
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: i64 = 1000;

    fn at(t: i64, lat: f64, lon: f64, alt: Option<f64>) -> Point {
        Point {
            at: t * S,
            position: Position::new(lat, lon, alt).unwrap(),
        }
    }

    fn place(m: Option<Match>) -> Option<(f64, f64, Option<f64>, i64)> {
        m.map(|m| (m.position.lat(), m.position.lon(), m.position.alt(), m.gap))
    }

    /// One segment: (0 s, 10°N 20°E, 100 m) to (100 s, 20°N 40°E, 200 m),
    /// then (1000 s, 30°N 40°E, no altitude).
    fn walk() -> Track {
        Track::new([vec![
            at(100, 20.0, 40.0, Some(200.0)),
            at(0, 10.0, 20.0, Some(100.0)),
            at(1000, 30.0, 40.0, None),
        ]])
    }

    #[test]
    fn points_either_side_within_the_tolerance_are_interpolated() {
        let track = walk();
        assert_eq!(
            place(locate(&track, 25 * S, 300 * S)),
            Some((12.5, 25.0, Some(125.0), 25 * S))
        );
        // On a point, that point, no gap.
        assert_eq!(
            place(locate(&track, 100 * S, 300 * S)),
            Some((20.0, 40.0, Some(200.0), 0))
        );
        // Either side within it, the bound itself included.
        assert_eq!(
            place(locate(&track, 50 * S, 50 * S)),
            Some((15.0, 30.0, Some(150.0), 50 * S))
        );
        // One side without an altitude: the nearer's.
        assert_eq!(
            place(locate(&track, 400 * S, 600 * S)).unwrap().2,
            Some(200.0)
        );
        assert_eq!(place(locate(&track, 700 * S, 600 * S)).unwrap().2, None);
    }

    #[test]
    fn otherwise_the_nearest_within_it_and_otherwise_none() {
        let track = walk();
        // 300 s after a point and 600 s before the next: the first.
        assert_eq!(
            place(locate(&track, 400 * S, 300 * S)),
            Some((20.0, 40.0, Some(200.0), 300 * S))
        );
        assert_eq!(
            place(locate(&track, 750 * S, 300 * S)),
            Some((30.0, 40.0, None, 250 * S))
        );
        // Before the track and after it, within and not.
        assert_eq!(place(locate(&track, -60 * S, 300 * S)).unwrap().3, 60 * S);
        assert_eq!(place(locate(&track, 1200 * S, 300 * S)).unwrap().3, 200 * S);
        assert_eq!(locate(&track, -301 * S, 300 * S), None);
        assert_eq!(locate(&track, 550 * S, 300 * S), None);
        assert_eq!(locate(&Track::default(), 0, 300 * S), None);
    }

    #[test]
    fn a_break_between_segments_is_never_interpolated_across() {
        let track = Track::new([
            vec![at(0, 10.0, 20.0, None)],
            vec![at(100, 20.0, 40.0, None)],
        ]);
        assert_eq!(
            place(locate(&track, 40 * S, 300 * S)),
            Some((10.0, 20.0, None, 40 * S))
        );
        assert_eq!(
            place(locate(&track, 60 * S, 300 * S)),
            Some((20.0, 40.0, None, 40 * S))
        );
        // Over overlapping segments, a place between two points wins
        // over a nearer lone one.
        let both = Track::new([
            vec![at(0, 0.0, 0.0, None), at(100, 0.0, 10.0, None)],
            vec![at(45, 50.0, 50.0, None)],
        ]);
        assert_eq!(
            place(locate(&both, 50 * S, 300 * S)),
            Some((0.0, 5.0, None, 50 * S))
        );
    }

    /// A degree of latitude is about 111.2 km, a thousandth of one about
    /// 111 m; one place is no way from itself, and the date line is
    /// crossed the short way.
    #[test]
    fn a_distance_is_along_the_ground_in_metres() {
        let p = |lat, lon| Position::new(lat, lon, None).unwrap();
        assert!((distance(p(50.0, 0.0), p(51.0, 0.0)) - 111_195.0).abs() < 10.0);
        assert!((distance(p(50.0, 0.0), p(50.001, 0.0)) - 111.2).abs() < 0.1);
        // A degree of longitude by the cosine of the latitude.
        let east = distance(p(60.0, 0.0), p(60.0, 1.0));
        assert!(
            (east - 111_195.0 * 60f64.to_radians().cos()).abs() < 50.0,
            "{east}"
        );
        assert_eq!(distance(p(50.8, -0.85), p(50.8, -0.85)), 0.0);
        let over = distance(p(0.0, 179.9), p(0.0, -179.9));
        assert!((over - 22_239.0).abs() < 5.0, "{over}");
        // The altitude is left out.
        let high = Position::new(50.0, 0.0, Some(1000.0)).unwrap();
        assert_eq!(distance(p(50.0, 0.0), high), 0.0);
    }

    #[test]
    fn the_date_line_is_crossed_the_short_way() {
        let track = Track::new([vec![at(0, 0.0, 179.0, None), at(100, 0.0, -179.0, None)]]);
        let lon = |t| locate(&track, t * S, 300 * S).unwrap().position.lon();
        assert_eq!(lon(25), 179.5);
        assert_eq!(lon(75), -179.5);
        let back = Track::new([vec![at(0, 0.0, -179.0, None), at(100, 0.0, 179.0, None)]]);
        assert_eq!(
            locate(&back, 25 * S, 300 * S).unwrap().position.lon(),
            -179.5
        );
    }

    #[test]
    fn the_zones_run_west_to_east_by_name() {
        let zones = zones();
        assert_eq!(zones.first(), Some(&-720));
        assert_eq!(zones.last(), Some(&840));
        assert!(zones.windows(2).all(|w| w[0] < w[1]));
        for z in [0, 60, -210, 330, 345, 525, 765, 825] {
            assert!(zones.contains(&z), "{z}");
        }
        assert_eq!(zones.len(), 53 + 4);
        assert_eq!(zone_name(0), "UTC");
        assert_eq!(zone_name(345), "UTC+05:45");
        assert_eq!(zone_name(-210), "UTC-03:30");
        assert_eq!(zone_name(-720), "UTC-12:00");
        assert!(WITHINS.contains(&WITHIN));
        assert!(WITHINS.windows(2).all(|w| w[0] < w[1]));
    }

    /// Under the camera's zone each frame is read in what its clock
    /// said, one that says none in the fallback's; under a zone chosen
    /// every frame is read in that.
    #[test]
    fn the_camera_s_own_zone_reads_each_frame_and_the_fallback_the_rest() {
        let said = Frame {
            taken: Some(0),
            zone: Some(60),
            has_position: false,
        };
        let silent = Frame { zone: None, ..said };
        let computer = |_| -18_000;
        assert_eq!(zone_at(Zone::Camera, &said, 0, computer), 3600);
        assert_eq!(zone_at(Zone::Camera, &silent, 0, computer), -18_000);
        assert_eq!(zone_at(Zone::Chosen, &said, 0, computer), -18_000);
        // A camera on summer time in November: 13:45 at +01:00 is 12:45
        // UTC, on a track from 12:00 to 13:00 UTC, a point every five
        // minutes.
        let track = Track::new([(0..=12)
            .map(|i| at(12 * 3600 + i * 300, 51.0, i as f64 / 12.0, None))
            .collect::<Vec<_>>()]);
        let frames = [Frame {
            taken: Some(13 * 3600 + 45 * 60),
            ..said
        }];
        let settings = Settings {
            correction: 0,
            within: 600,
            replace: false,
        };
        let utc = |_| 0;
        let by_camera = plan(
            &frames,
            &track,
            |f, l| zone_at(Zone::Camera, f, l, utc),
            &settings,
        );
        assert!(matches!(by_camera[0], Outcome::Placed { .. }));
        let by_utc = plan(
            &frames,
            &track,
            |f, l| zone_at(Zone::Chosen, f, l, utc),
            &settings,
        );
        assert_eq!(by_utc[0], Outcome::Outside);
    }

    /// The frames that say another zone than the one chosen are counted,
    /// with the zone most say; none when all agree or none says one.
    #[test]
    fn the_frames_that_say_another_zone_are_counted() {
        let frame = |taken: Option<i64>, zone: Option<i32>| Frame {
            taken,
            zone,
            has_position: false,
        };
        let frames = [
            frame(Some(0), Some(60)),
            frame(Some(0), Some(60)),
            frame(Some(0), Some(0)),
            frame(Some(0), Some(-300)),
            frame(Some(0), None),
            frame(None, Some(120)),
        ];
        assert_eq!(disagreeing(&frames, 0, |_| 0), Some((3, 60)));
        assert_eq!(disagreeing(&frames, 0, |_| 3600), Some((2, 0)));
        assert_eq!(disagreeing(&frames[2..3], 0, |_| 0), None);
        assert_eq!(disagreeing(&frames[4..], 0, |_| 0), None);
        // The fallback is asked at the corrected wall time.
        let summer = |local: i64| if local >= 100 { 3600 } else { 0 };
        assert_eq!(disagreeing(&frames[..2], 100, summer), None);
        // A tie goes to the zone listed first.
        assert_eq!(
            disagreeing(
                &[frame(Some(0), Some(-300)), frame(Some(0), Some(60))],
                0,
                |_| 0
            ),
            Some((2, -300))
        );
    }

    /// The axis spans the track and the frames, a twentieth more each
    /// side; each segment is a bar, a break a gap; each timed frame a
    /// tick marked by its outcome, one far off held at the end.
    #[test]
    fn the_axis_lays_the_track_and_the_frames_on_one_line_of_time() {
        const H: i64 = 3_600_000;
        let track = Track::new([
            vec![at(0, 0.0, 0.0, None), at(3600, 0.0, 1.0, None)],
            vec![at(7200, 0.0, 2.0, None), at(10_800, 0.0, 3.0, None)],
        ]);
        let found = Match {
            position: Position::new(0.0, 0.0, None).unwrap(),
            gap: 0,
        };
        // A frame on the track, one kept, one an hour past its end, one
        // untimed.
        let moments = [Some(H / 2), Some(2 * H + H / 2), Some(4 * H), None];
        let plan = [
            Outcome::Placed {
                found,
                replacing: false,
            },
            Outcome::Kept(found),
            Outcome::Outside,
            Outcome::Untimed,
        ];
        let a = axis(
            &track,
            &moments,
            &plan,
            axis_span(&track, &moments).unwrap(),
        );
        // 0 to 4 h, and 12 min (a twentieth) more each side.
        assert_eq!((a.from, a.to), (-H / 5, 4 * H + H / 5));
        let share = |t: i64| ((t + H / 5) as f64 / (4.4 * H as f64)) as f32;
        assert_eq!(
            a.segments,
            [(share(0), share(H)), (share(2 * H), share(3 * H))]
        );
        assert_eq!(
            a.ticks,
            [
                Tick {
                    frame: 0,
                    at: share(H / 2),
                    mark: Mark::Placed
                },
                Tick {
                    frame: 1,
                    at: share(2 * H + H / 2),
                    mark: Mark::Kept
                },
                Tick {
                    frame: 2,
                    at: share(4 * H),
                    mark: Mark::Outside
                },
            ]
        );
        // A frame a year off: the axis reaches four of the track's
        // lengths (3 h) past its end, the frame at the end, beyond.
        let year = [Some(365 * 24 * H)];
        let far = axis(
            &track,
            &year,
            &[Outcome::Outside],
            axis_span(&track, &year).unwrap(),
        );
        assert_eq!(far.to - far.from, (3 * H + 12 * H) * 22 / 20);
        assert_eq!(
            far.ticks,
            [Tick {
                frame: 0,
                at: 1.0,
                mark: Mark::Beyond
            }]
        );
        // A frame within the reach is on the axis, whatever it is.
        assert_eq!(
            axis(
                &track,
                &[Some(-H)],
                &[Outcome::Outside],
                axis_span(&track, &[Some(-H)]).unwrap()
            )
            .ticks[0],
            Tick {
                frame: 0,
                at: 0.05 / 1.1,
                mark: Mark::Outside
            }
        );
        assert_eq!(axis_span(&Track::default(), &[]), None);
        // Over a part of it: the segments that reach into the part,
        // cut to it.
        let part = axis(&track, &[], &[], (2 * H + H / 2, 4 * H));
        assert_eq!(part.segments, [(0.0, 1.0 / 3.0)]);
    }

    /// The zones the cameras said, each once, first said first.
    #[test]
    fn the_zones_said_are_listed_once_in_order() {
        let frame = |zone| Frame {
            taken: Some(0),
            zone,
            has_position: false,
        };
        let frames = [
            frame(None),
            frame(Some(60)),
            frame(Some(0)),
            frame(Some(60)),
        ];
        assert_eq!(zones_said(&frames), [60, 0]);
        assert!(zones_said(&frames[..1]).is_empty());
    }

    /// The frames' span: the frames found on the track, padded and held
    /// to it; none where none is found.
    #[test]
    fn the_frames_span_is_the_frames_found_on_the_track() {
        const H: i64 = 3_600_000;
        const MIN: i64 = 60_000;
        // A day, a point an hour.
        let track = Track::new([(0..=24)
            .map(|h| at(h * 3600, 0.0, h as f64, None))
            .collect()]);
        let found = Match {
            position: Position::new(0.0, 0.0, None).unwrap(),
            gap: 0,
        };
        let placed = Outcome::Placed {
            found,
            replacing: false,
        };
        let moments = [Some(10 * H), Some(12 * H), Some(30 * H), None];
        let plan = [
            placed,
            Outcome::Kept(found),
            Outcome::Outside,
            Outcome::Untimed,
        ];
        // Two hours of frames: six minutes (a twentieth) each side,
        // more than the five of the tolerance.
        assert_eq!(
            framed(&track, &moments, &plan, 5 * MIN),
            Some((10 * H - 6 * MIN, 12 * H + 6 * MIN))
        );
        // The tolerance where it is more, held to the track's start.
        assert_eq!(
            framed(&track, &moments[..1], &plan[..1], 11 * H),
            Some((0, 21 * H))
        );
        // None found: none, whatever the frames off the track.
        let off = [Some(30 * H), Some(31 * H)];
        let outside = [Outcome::Outside, Outcome::Outside];
        assert_eq!(framed(&track, &off, &outside, 5 * MIN), None);
        assert_eq!(framed(&track, &[None], &[Outcome::Untimed], 5 * MIN), None);
        assert_eq!(framed(&Track::default(), &[], &[], 0), None);
    }

    #[test]
    fn a_part_of_a_span_is_its_shares_in_order() {
        assert_eq!(part((1000, 2000), 0.0, 1.0), (1000, 2000));
        assert_eq!(part((1000, 2000), 0.25, 0.5), (1250, 1500));
        assert_eq!(part((1000, 2000), 0.5, 0.25), (1250, 1500));
        assert_eq!(part((1000, 2000), -1.0, 2.0), (1000, 2000));
        assert_eq!(shares((1000, 2000), (1250, 1500)), (0.25, 0.5));
        assert_eq!(shares((1000, 2000), (1500, 1250)), (0.25, 0.5));
        assert_eq!(shares((1000, 2000), (0, 3000)), (0.0, 1.0));
    }

    /// The moments are the plan's: each frame's clock corrected, its
    /// zone taken off.
    #[test]
    fn the_moments_are_each_frame_s_utc() {
        let frames = [
            Frame {
                taken: Some(14 * 3600),
                zone: Some(60),
                has_position: false,
            },
            Frame {
                taken: None,
                zone: None,
                has_position: false,
            },
        ];
        assert_eq!(
            moments(&frames, 120, |f, l| zone_at(Zone::Camera, f, l, |_| 0)),
            [Some((13 * 3600 + 120) * S), None]
        );
    }

    /// A clock's time against a frame's: the seconds between, on the
    /// nearest day; a whole date taken as it is; nonsense none.
    #[test]
    fn a_clock_in_a_frame_gives_the_correction() {
        let correction_from_clock = |taken, shown| super::correction_from_clock(taken, shown, 0);
        let taken = greycard_core::exif::seconds_of("2026-11-21 14:03:10").unwrap();
        assert_eq!(correction_from_clock(taken, "14:05:20"), Some(130));
        assert_eq!(correction_from_clock(taken, " 14:05 "), Some(110));
        assert_eq!(correction_from_clock(taken, "13:03:10"), Some(-3600));
        // Either side of midnight, the nearest day.
        let late = greycard_core::exif::seconds_of("2026-11-21 23:59:00").unwrap();
        assert_eq!(correction_from_clock(late, "00:01"), Some(120));
        let early = greycard_core::exif::seconds_of("2026-11-22 00:01:00").unwrap();
        assert_eq!(correction_from_clock(early, "23:59"), Some(-120));
        // A whole date, a day off.
        assert_eq!(
            correction_from_clock(taken, "2026-11-22 14:03:10"),
            Some(86_400)
        );
        for nonsense in [
            "",
            "14",
            "24:00",
            "14:60",
            "14:05:61",
            "1:2:3:4",
            "soon",
            "2026-11-22",
        ] {
            assert_eq!(correction_from_clock(taken, nonsense), None, "{nonsense:?}");
        }
        assert_eq!(
            correction_from_clock(taken, "9:05"),
            Some(9 * 3600 + 300 - 14 * 3600 - 190)
        );
    }

    /// A camera on +01:00 reading 14:00 beside a phone on UTC reading
    /// 13:00 was right: no correction, and the frame at 13:00 UTC once
    /// its zone is taken off; the zone is not counted twice
    /// (jessolmstead/greycard#619). A clock two minutes ahead of it is
    /// two minutes, whatever the zones.
    #[test]
    fn a_clock_in_another_zone_than_the_camera_s_is_not_counted_off() {
        let taken = 14 * 3600;
        // The camera's +01:00 less the phone's UTC.
        let ahead = 3600;
        assert_eq!(correction_from_clock(taken, "13:00", ahead), Some(0));
        let c = correction_from_clock(taken, "13:00", ahead).unwrap();
        assert_eq!(utc_of(taken, c, |_| 3600), 13 * 3600 * S);
        let c = correction_from_clock(taken, "13:02", ahead).unwrap();
        assert_eq!(c, 120);
        assert_eq!(utc_of(taken, c, |_| 3600), (13 * 3600 + 120) * S);
    }

    #[test]
    fn a_track_s_span_is_said_in_utc_its_day_once_when_it_keeps_to_one() {
        let ms = |date: &str| greycard_core::exif::seconds_of(date).unwrap() * S;
        assert_eq!(utc_words(ms("2026-11-21 09:05:07")), "2026-11-21 09:05:07");
        assert_eq!(
            span_words((ms("2026-11-21 09:05:07"), ms("2026-11-21 13:20:00"))),
            "2026-11-21 09:05:07–13:20:00 UTC"
        );
        assert_eq!(
            span_words((ms("2026-11-21 23:00:00"), ms("2026-11-22 01:10:00"))),
            "2026-11-21 23:00:00 – 2026-11-22 01:10:00 UTC"
        );
        // A fraction of a second is not said.
        assert_eq!(
            utc_words(ms("2026-11-21 09:05:07") + 999),
            "2026-11-21 09:05:07"
        );
    }

    #[test]
    fn a_frame_s_moment_is_its_clock_corrected_and_its_zone_taken_off() {
        // 14:00 on a camera an hour east of UTC, two minutes slow: 13:02.
        let two_pm = 14 * 3600;
        assert_eq!(utc_of(two_pm, 120, |_| 3600), (13 * 3600 + 120) * S);
        // The zone is asked at the corrected wall time.
        let summer = |local: i64| if local >= two_pm { 3600 } else { 0 };
        assert_eq!(utc_of(two_pm - 60, 60, summer), 13 * 3600 * S);
        assert_eq!(utc_of(two_pm - 60, 0, summer), (two_pm - 60) * S);
    }

    #[test]
    fn a_plan_places_keeps_or_leaves_each_frame_and_counts_them() {
        let track = walk();
        let frame = |taken: Option<i64>, has_position| Frame {
            taken,
            zone: None,
            has_position,
        };
        // Wall clock an hour ahead of UTC.
        let zone = |_: &Frame, _| 3600;
        let frames = [
            frame(Some(3600 + 50), false),
            frame(Some(3600 + 100), true),
            frame(Some(3600 + 550), false),
            frame(None, false),
            // A clock an hour slow.
            frame(Some(50), false),
        ];
        let keep = Settings {
            correction: 0,
            within: WITHIN,
            replace: false,
        };
        let plan_kept = plan(&frames, &track, zone, &keep);
        assert!(matches!(
            plan_kept[0],
            Outcome::Placed {
                replacing: false,
                ..
            }
        ));
        assert!(matches!(plan_kept[1], Outcome::Kept(m) if m.gap == 0));
        assert_eq!(plan_kept[2], Outcome::Outside);
        assert_eq!(plan_kept[3], Outcome::Untimed);
        assert_eq!(plan_kept[4], Outcome::Outside, "an hour out");
        assert_eq!(
            Tally::of(&plan_kept),
            Tally {
                frames: 5,
                matched: 2,
                already: 1,
                placed: 1,
                left_out: 0,
                outside: 3,
            }
        );
        // Replacing, the frame with a position takes the track's.
        let replace = Settings {
            replace: true,
            ..keep
        };
        let replaced = plan(&frames, &track, zone, &replace);
        assert!(matches!(
            replaced[1],
            Outcome::Placed {
                replacing: true,
                ..
            }
        ));
        assert_eq!(Tally::of(&replaced).placed, 2);
        assert_eq!(Tally::of(&replaced).already, 1);
        // The slow clock corrected brings the last frame on.
        let corrected = Settings {
            correction: 3600,
            ..keep
        };
        let on = plan(&frames, &track, zone, &corrected);
        assert!(matches!(on[4], Outcome::Placed { .. }));

        // Left out by hand: a frame that would be placed, replacing or
        // not, stays as it is and is counted apart; one kept, outside,
        // untimed or past the end is as it was.
        let mut out = replaced.clone();
        leave_out(&mut out, [0, 1, 2, 3, 9]);
        assert!(matches!(out[0], Outcome::LeftOut(m) if m.gap == 50 * S));
        assert!(matches!(out[1], Outcome::LeftOut(_)));
        assert_eq!(&out[2..], &replaced[2..]);
        let t = Tally::of(&out);
        assert_eq!((t.placed, t.left_out, t.matched), (0, 2, 2));
        let mut kept = plan_kept.clone();
        leave_out(&mut kept, [1]);
        assert_eq!(kept, plan_kept, "a frame keeping its position");
        // On the axis, apart from both.
        let moments = moments(&frames, 0, zone);
        let a = axis(&track, &moments, &out, axis_span(&track, &moments).unwrap());
        assert_eq!(a.ticks[0].mark, Mark::LeftOut);
    }
}
