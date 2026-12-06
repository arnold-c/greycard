//! The track as the Geotag from GPX sheet draws it, with no map under
//! it (jessolmstead/greycard#318): its shape, and where each frame a
//! geotag places falls on it.
//!
//! The places are projected flat about the track's middle latitude
//! (longitude times its cosine, so the shape is not stretched east and
//! west away from the equator), north up, and fitted into the box the
//! sheet gives, the same scale both ways, centred. A segment is a
//! path of its own, so a break in the track is a break in the line. The
//! longitudes run on from the point before across the date line, so a
//! track over it is drawn as walked and not round the world.
//!
//! A day's track at a point a second is tens of thousands of points,
//! more than a path on screen needs: each segment is thinned
//! (Ramer–Douglas–Peucker) to the points that move the line by more
//! than [`TOLERANCE`] of a pixel.

use greycard_edit::meta::Position;

use crate::gpx::Track;

/// How far, in pixels of the box, the thinned line may stray from the
/// track: under one, so the eye sees no difference.
pub const TOLERANCE: f64 = 0.5;

/// The track drawn in a box: its line as SVG path commands in the box's
/// pixels (Slint's `Path` with its view box the box), and each place
/// asked for in the same pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    pub path: String,
    pub marks: Vec<(f32, f32)>,
}

/// The flat projection fitted to a box.
struct Fit {
    cos: f64,
    /// The projected bounds' west and north edges.
    west: f64,
    north: f64,
    scale: f64,
    /// Where the bounds' west and north edges fall in the box.
    left: f64,
    top: f64,
}

impl Fit {
    /// The projection that fits `segments` (as [`unwrapped`] gives them)
    /// into a box `width` by `height` pixels, `pad` kept clear at each
    /// edge; none with no points or no room.
    fn of(segments: &[Vec<(f64, f64)>], width: f64, height: f64, pad: f64) -> Option<Fit> {
        let first = segments.iter().flatten().next().copied()?;
        let (room_w, room_h) = (width - 2.0 * pad, height - 2.0 * pad);
        if !(room_w > 0.0 && room_h > 0.0) {
            return None;
        }
        let lats = segments.iter().flatten().map(|p| p.0);
        let (south, north) = lats.fold((first.0, first.0), |(s, n), lat| (s.min(lat), n.max(lat)));
        let cos = ((south + north) / 2.0).to_radians().cos().max(0.01);
        let xs = segments.iter().flatten().map(|p| p.1 * cos);
        let (west, east) = xs.fold((f64::MAX, f64::MIN), |(w, e), x| (w.min(x), e.max(x)));
        let (span_x, span_y) = (east - west, north - south);
        // A track of one place is a dot in the middle at any scale.
        let scale = match (span_x > 0.0, span_y > 0.0) {
            (false, false) => 1.0,
            _ => {
                (room_w / span_x.max(f64::MIN_POSITIVE)).min(room_h / span_y.max(f64::MIN_POSITIVE))
            }
        };
        Some(Fit {
            cos,
            west,
            north,
            scale,
            left: pad + (room_w - span_x * scale) / 2.0,
            top: pad + (room_h - span_y * scale) / 2.0,
        })
    }

    fn project(&self, lat: f64, lon: f64) -> (f64, f64) {
        (
            self.left + (lon * self.cos - self.west) * self.scale,
            self.top + (self.north - lat) * self.scale,
        )
    }
}

/// Each segment's places, the longitudes run on across the date line
/// from the point before, the last segment's last point before a
/// segment's first.
fn unwrapped(track: &Track) -> Vec<Vec<(f64, f64)>> {
    let mut before: Option<f64> = None;
    track
        .segments()
        .iter()
        .map(|s| {
            s.iter()
                .map(|p| {
                    let lon = match before {
                        Some(b) => near_to(p.position.lon(), b),
                        None => p.position.lon(),
                    };
                    before = Some(lon);
                    (p.position.lat(), lon)
                })
                .collect()
        })
        .collect()
}

/// A longitude moved by whole turns to within half a turn of `near`.
fn near_to(lon: f64, near: f64) -> f64 {
    lon - ((lon - near) / 360.0).round() * 360.0
}

/// The track in a box `width` by `height` pixels, `pad` kept clear at
/// each edge, with each of `places` marked; none for a track with no
/// points or a box with no room.
pub fn drawing(
    track: &Track,
    places: &[Position],
    width: f64,
    height: f64,
    pad: f64,
) -> Option<Drawing> {
    let segments = unwrapped(track);
    let fit = Fit::of(&segments, width, height, pad)?;
    let first = segments.iter().flatten().next().copied()?;
    let mut path = String::new();
    for s in &segments {
        let projected: Vec<(f64, f64)> =
            s.iter().map(|&(lat, lon)| fit.project(lat, lon)).collect();
        for (i, (x, y)) in thinned(&projected, TOLERANCE).into_iter().enumerate() {
            if !path.is_empty() {
                path.push(' ');
            }
            path.push_str(&format!("{} {x:.1} {y:.1}", if i == 0 { 'M' } else { 'L' }));
        }
    }
    let marks = places
        .iter()
        .map(|p| {
            let (x, y) = fit.project(p.lat(), near_to(p.lon(), first.1));
            (x as f32, y as f32)
        })
        .collect();
    Some(Drawing { path, marks })
}

/// The time of the track's point drawn nearest the point `(x, y)` of
/// the box [`drawing`] draws it in, so a place pointed at on the
/// drawing can be found on the time axis; none where [`drawing`] draws
/// nothing.
pub fn nearest(
    track: &Track,
    (x, y): (f64, f64),
    width: f64,
    height: f64,
    pad: f64,
) -> Option<i64> {
    let segments = unwrapped(track);
    let fit = Fit::of(&segments, width, height, pad)?;
    let points = track.segments().iter().flatten();
    let places = segments.iter().flatten();
    points
        .zip(places)
        .map(|(p, &(lat, lon))| {
            let (px, py) = fit.project(lat, lon);
            ((px - x).powi(2) + (py - y).powi(2), p.at)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, at)| at)
}

/// `points` thinned to those that move the line by more than
/// `tolerance` (Ramer–Douglas–Peucker), the ends kept; a run of one
/// point is that point. Iterative, so a long track needs no deep stack.
pub fn thinned(points: &[(f64, f64)], tolerance: f64) -> Vec<(f64, f64)> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut spans = vec![(0, points.len() - 1)];
    while let Some((a, b)) = spans.pop() {
        let (far, most) = (a + 1..b)
            .map(|i| (i, off_line(points[i], points[a], points[b])))
            .fold((a, -1.0), |best, d| if d.1 > best.1 { d } else { best });
        if most > tolerance {
            keep[far] = true;
            spans.push((a, far));
            spans.push((far, b));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter_map(|(&p, k)| k.then_some(p))
        .collect()
}

/// How far `p` is from the segment `a` to `b`.
fn off_line(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length2 = dx * dx + dy * dy;
    let t = if length2 > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ((p.0 - a.0 - t * dx).powi(2) + (p.1 - a.1 - t * dy).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpx::Point;

    fn at(t: i64, lat: f64, lon: f64) -> Point {
        Point {
            at: t * 1000,
            position: Position::new(lat, lon, None).unwrap(),
        }
    }

    /// The commands' points, segment by segment.
    fn points(path: &str) -> Vec<Vec<(f64, f64)>> {
        let mut out: Vec<Vec<(f64, f64)>> = Vec::new();
        let words: Vec<&str> = path.split_whitespace().collect();
        for w in words.chunks(3) {
            let p = (w[1].parse().unwrap(), w[2].parse().unwrap());
            match w[0] {
                "M" => out.push(vec![p]),
                "L" => out.last_mut().unwrap().push(p),
                other => panic!("{other}"),
            }
        }
        out
    }

    /// A walk east then north at the equator fits the box, north up,
    /// centred, the same scale both ways; a frame placed on it is
    /// marked where the line passes.
    #[test]
    fn a_track_fits_its_box_north_up_at_one_scale() {
        let track = Track::new([vec![at(0, 0.0, 0.0), at(1, 0.0, 2.0), at(2, 1.0, 2.0)]]);
        let d = drawing(
            &track,
            &[Position::new(0.0, 1.0, None).unwrap()],
            300.0,
            100.0,
            10.0,
        )
        .unwrap();
        // 2° by 1° in a room of 280 by 80: 80 px a degree, the width
        // 160 px centred in 280.
        assert_eq!(
            points(&d.path),
            [vec![(70.0, 90.0), (230.0, 90.0), (230.0, 10.0)]]
        );
        assert_eq!(d.marks, [(150.0, 90.0)]);
    }

    /// Away from the equator a degree of longitude is drawn shorter, by
    /// the cosine of the middle latitude.
    #[test]
    fn longitude_is_drawn_by_the_cosine_of_the_latitude() {
        let track = Track::new([vec![at(0, 60.0, 0.0), at(1, 60.0, 2.0), at(2, 61.0, 2.0)]]);
        let d = drawing(&track, &[], 1000.0, 1000.0, 0.0).unwrap();
        let p = &points(&d.path)[0];
        let wide = p[1].0 - p[0].0;
        let tall = p[1].1 - p[2].1;
        let cos = 60.5f64.to_radians().cos();
        assert!((wide / tall - 2.0 * cos).abs() < 0.01, "{wide} {tall}");
    }

    /// Each segment is a line of its own; a track over the date line is
    /// drawn as walked, a degree wide, not round the world.
    #[test]
    fn segments_are_lines_apart_and_the_date_line_is_crossed() {
        let track = Track::new([
            vec![at(0, 0.0, 179.5), at(1, 0.0, -179.5)],
            vec![at(2, 1.0, -179.5), at(3, 1.0, 179.5)],
        ]);
        let d = drawing(
            &track,
            &[Position::new(0.0, 180.0, None).unwrap()],
            200.0,
            200.0,
            0.0,
        )
        .unwrap();
        let lines = points(&d.path);
        assert_eq!(lines.len(), 2);
        // One degree by one: 200 px each.
        assert_eq!(lines[0], [(0.0, 200.0), (200.0, 200.0)]);
        assert_eq!(lines[1], [(200.0, 0.0), (0.0, 0.0)]);
        assert_eq!(d.marks, [(100.0, 200.0)]);
    }

    /// A straight run thins to its ends, a corner is kept, and the
    /// thinned line strays no further than the tolerance.
    #[test]
    fn thinning_keeps_what_moves_the_line() {
        let straight: Vec<(f64, f64)> = (0..100).map(|i| (f64::from(i), 0.0)).collect();
        assert_eq!(thinned(&straight, 0.5), [(0.0, 0.0), (99.0, 0.0)]);
        let corner = [(0.0, 0.0), (5.0, 0.2), (10.0, 0.0), (10.0, 10.0)];
        assert_eq!(
            thinned(&corner, 0.5),
            [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]
        );
        let wiggle: Vec<(f64, f64)> = (0..2000)
            .map(|i| (f64::from(i) * 0.1, (f64::from(i) * 0.05).sin() * 20.0))
            .collect();
        let thin = thinned(&wiggle, 0.5);
        assert!(thin.len() < wiggle.len() / 4, "{}", thin.len());
        for &p in &wiggle {
            let near = thin
                .windows(2)
                .map(|w| off_line(p, w[0], w[1]))
                .fold(f64::MAX, f64::min);
            assert!(near <= 0.5 + 1e-9, "{p:?} {near}");
        }
        assert_eq!(thinned(&[(1.0, 1.0)], 0.5), [(1.0, 1.0)]);
        assert!(thinned(&[], 0.5).is_empty());
    }

    /// A place pointed at on the drawing is found on the track by the
    /// time of the point drawn nearest it.
    #[test]
    fn a_place_on_the_drawing_is_the_time_of_the_point_drawn_nearest() {
        let track = Track::new([vec![at(0, 0.0, 0.0), at(1, 0.0, 2.0), at(2, 1.0, 2.0)]]);
        // As drawn in the first test: (70, 90), (230, 90), (230, 10).
        let near = |x, y| nearest(&track, (x, y), 300.0, 100.0, 10.0);
        assert_eq!(near(60.0, 95.0), Some(0));
        assert_eq!(near(200.0, 80.0), Some(1000));
        assert_eq!(near(240.0, 0.0), Some(2000));
        assert_eq!(
            nearest(&Track::default(), (0.0, 0.0), 300.0, 100.0, 10.0),
            None
        );
    }

    /// A track of one place is a dot in the middle; no track, or a box
    /// with no room, is no drawing.
    #[test]
    fn one_place_is_a_dot_in_the_middle_and_nothing_is_none() {
        let one = Track::new([vec![at(0, 51.0, -1.0)]]);
        let d = drawing(&one, &[], 100.0, 50.0, 5.0).unwrap();
        assert_eq!(points(&d.path), [vec![(50.0, 25.0)]]);
        assert_eq!(drawing(&Track::default(), &[], 100.0, 50.0, 5.0), None);
        assert_eq!(drawing(&one, &[], 10.0, 10.0, 5.0), None);
    }
}
