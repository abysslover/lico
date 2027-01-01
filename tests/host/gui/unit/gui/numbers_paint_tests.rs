use super::*;
use super::super::super::super::controls::Controls;
use super::super::super::super::numbers_view::{Column, View};

#[test]
fn the_top_of_the_picture_is_a_round_number_that_holds_every_column() {
    assert_eq!([0, 10, 11, 21, 4_900_000, 5_000_001].map(top_of), [10, 10, 20, 50, 5_000_000, 10_000_000]);
    assert!(top_of(u64::MAX - 1) >= 10_000_000_000_000_000_000, "the largest number ends too");
}

#[test]
fn the_columns_stay_in_their_places_and_are_never_wider_than_a_column_may_be() {
    for (count, s) in [(1, 1.0), (7, 1.0), (31, 1.0), (31, 2.0), (190, 1.0)] {
        let (place, thick) = places(50.0, 850.0, count, s);
        assert!(place * count as f32 <= 800.5 && thick <= WIDEST * s && thick >= 1.0 && thick <= place, "{count} at {s}: {place} {thick}");
    }
}

fn sample_view(mode: usize, show_cached: bool) -> View {
    let mut used: Used = [[0; 4]; 4];
    // Claude: fresh = 500k (200k uncached + 300k cache_write), cached_read = 1.5M, out = 250k
    used[0] = [500_000, 1_500_000, 250_000, 300_000];
    // Codex: fresh = 200k, cached_read = 400k, out = 100k
    used[1] = [200_000, 400_000, 100_000, 0];
    View {
        sessions: Some([3, 1, 12, 2]),
        index: Some((false, 10, 12)),
        counting: None,
        span: 0,
        mode,
        show_cached,
        program: None,
        columns: Some(vec![Column { name: "12-27".into(), used }]),
        sums: [used, used, used],
        lines: 20,
        focused: false,
    }
}

fn render_and_count(view: &View, target: u32) -> (usize, Vec<(&'static str, usize, [f32; 4])>) {
    let (w, h) = (960usize, 560usize);
    let mut buf = vec![0u32; w * h];
    let mut fs = FontSystem::new();
    let mut swash = SwashCache::new();
    let mut controls = Controls::default();
    controls.begin(1.0, 14.0);
    let mut geom = Vec::new();
    let mut canvas = Canvas { buf: &mut buf, size: (w, h), fs: &mut fs, swash: &mut swash, controls: &mut controls, mouse: (-1.0, -1.0), s: 1.0 };
    paint(&mut canvas, view, [16.0, 16.0, 936.0, 540.0], (22.0, 14.0), &mut geom);
    let col = geom.iter().find(|g| g.0 == "column").expect("column geometry").2;
    let mut hits = 0usize;
    for y in (col[1].max(0.0) as usize)..(col[3].min(h as f32) as usize) {
        for x in (col[0].max(0.0) as usize)..(col[2].min(w as f32) as usize) {
            if buf[y * w + x] == target {
                hits += 1;
            }
        }
    }
    (hits, geom)
}

#[test]
fn cached_read_pixels_appear_when_enabled_and_disappear_when_hidden() {
    let (on_tier, geom_tier) = render_and_count(&sample_view(0, true), tier_colour(3));
    let (off_tier, _) = render_and_count(&sample_view(0, false), tier_colour(3));
    assert!(on_tier > 0, "By tier with show_cached=true must draw Cached read pixels");
    assert_eq!(off_tier, 0, "By tier with show_cached=false must hide Cached read pixels");
    assert!(geom_tier.iter().any(|g| g.0 == "mode"), "mode buttons emitted");
    assert!(geom_tier.iter().any(|g| g.0 == "cached"), "cached toggle emitted");
    assert!(geom_tier.iter().any(|g| g.0 == "filter"), "program filter emitted in By tier");

    for tier in 0..3 {
        let (hits, _) = render_and_count(&sample_view(0, true), tier_colour(tier));
        assert!(hits > 0, "tier {tier} must be drawn in By tier mode");
    }

    let (on_prog, geom_prog) = render_and_count(&sample_view(1, true), tier_colour(3));
    let (off_prog, _) = render_and_count(&sample_view(1, false), tier_colour(3));
    assert!(on_prog > 0, "By program with show_cached=true must draw Cached read pixels on top");
    assert_eq!(off_prog, 0, "By program with show_cached=false must hide Cached read pixels");
    assert!(!geom_prog.iter().any(|g| g.0 == "filter"), "program filter hidden in By program");
}
