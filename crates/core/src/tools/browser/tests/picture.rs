//! Which part of a page is on a picture, and how large it is.

use serde_json::json;

use crate::tools::{browser::chrome::Part, Showing};

fn showing(width: u32, height: u32) -> Showing {
    Showing {
        width,
        height,
        dark: false,
    }
}

#[test]
fn a_large_page_is_made_smaller_and_a_small_thing_larger() {
    let scale = |width, height, largest| Part::whole(showing(width, height)).scale(largest);
    assert_eq!(scale(1_280, 800, 1.0), 1.0);
    assert_eq!(scale(4_000, 200, 1.0), 0.5);
    assert_eq!(scale(4_000, 4_000, 1.0), (1.6_f64 / 16.0).sqrt());
    assert_eq!(scale(200, 200, 2.0), 2.0);
}

#[test]
fn a_thing_is_seen_with_a_little_around_it_but_never_outside_of_the_window() {
    let window = showing(1_000, 800);
    let place = |x: i32, y: i32, width: u32, height: u32| {
        let place = json!({ "x": x, "y": y, "width": width, "height": height });
        let part = Part::around(&place, window);
        [part.left, part.top, part.width, part.height]
    };
    assert_eq!(place(500, 400, 100, 40), [434.0, 364.0, 132.0, 72.0]);
    assert_eq!(place(10, 10, 20, 20), [0.0, 0.0, 36.0, 36.0]);
    assert_eq!(place(500, 400, 3_000, 3_000), [0.0, 0.0, 1_000.0, 800.0]);
    let [_, _, width, height] = place(5_000, 5_000, 10, 10);
    assert!(width >= 1.0 && height >= 1.0);
}
