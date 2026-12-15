//! A GPX track, as a geotag reads one from a file anyone may have made:
//! read without a panic, and a track read holds points, every segment
//! of it sorted by time and none empty; joined with itself, it is
//! twice the points over the same span. Drawn as the sheet draws it,
//! its path and marks are numbers inside the box.
#![no_main]

use greycard_edit_io::geotag::drawing::drawing;
use greycard_edit_io::gpx::Track;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let Ok(track) = Track::read(text) else {
        return;
    };
    assert!(track.points() > 0, "a track read with no points");
    for segment in track.segments() {
        assert!(!segment.is_empty(), "an empty segment");
        assert!(
            segment.windows(2).all(|w| w[0].at <= w[1].at),
            "a segment out of time order"
        );
    }
    let (first, last) = track.span().expect("a track with points has a span");
    assert!(first <= last);
    let twice = Track::joined([track.clone(), track.clone()]);
    assert_eq!(twice.points(), 2 * track.points());
    assert_eq!(twice.span(), Some((first, last)));
    let place = track.segments()[0][0].position;
    let d = drawing(&track, &[place], 580.0, 160.0, 6.0).expect("a track with points draws");
    for word in d.path.split_whitespace().filter(|w| *w != "M" && *w != "L") {
        let v: f64 = word.parse().expect("a number in the path");
        assert!((-0.1..=580.1).contains(&v), "{v} outside the box");
    }
    for (x, y) in d.marks {
        assert!(x.is_finite() && y.is_finite());
    }
});
