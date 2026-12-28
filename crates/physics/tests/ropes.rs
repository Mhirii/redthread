use std::time::Duration;

use redthread_physics::rope::{POINTS, Point, Rope};
use redthread_physics::world::World;

const FRAME: Duration = Duration::from_millis(16);

fn length(points: &[Point]) -> f32 {
    points
        .windows(2)
        .map(|pair| (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]))
        .sum()
}

fn lowest(points: &[Point]) -> f32 {
    points.iter().map(|point| point[1]).fold(f32::MIN, f32::max)
}

/// Frames until nothing moves.
fn frames(world: &mut World) -> usize {
    (1..2_000)
        .find(|_| !world.pass(FRAME))
        .expect("it comes to rest")
}

fn points(world: &World, rope: usize) -> Vec<f32> {
    world.positions()[rope * POINTS * 2..][..POINTS * 2].to_vec()
}

#[test]
fn a_rope_hangs_below_both_pins_and_keeps_its_length() {
    for (end, long) in [
        ([90.0, 0.0], 130.0),
        ([90.0, 400.0], 440.0),
        ([90.0, -1_500.0], 1_560.0),
        ([0.0, 300.0], 330.0),
        ([2_000.0, 40.0], 2_020.0),
    ] {
        let mut rope = Rope::new([0.0, 0.0], end, long);
        rope.settle();
        let points = rope.points();
        assert_eq!((points[0], points[POINTS - 1]), ([0.0, 0.0], end));
        // A steep one only bends.
        let dips = if end[1].abs() > 100.0 { 0.0 } else { 5.0 };
        assert!(lowest(points) >= end[1].max(0.0) + dips, "{end:?}");
        assert!((length(points) / long - 1.0).abs() < 0.03, "{end:?}");
    }
}

#[test]
fn a_level_rope_hangs_the_same_on_both_sides() {
    let mut rope = Rope::new([0.0, 0.0], [100.0, 0.0], 140.0);
    rope.settle();
    let points = rope.points();
    for (left, right) in points.iter().zip(points.iter().rev()) {
        assert!((left[1] - right[1]).abs() < 1.5);
        assert!((left[0] + right[0] - 100.0).abs() < 1.5);
    }
}

#[test]
fn it_sways_and_then_sleeps() {
    let mut world = World::default();
    let rope = world.add([0.0, 0.0], [100.0, 0.0], 140.0);
    world.settle(rope);
    assert!(!world.pass(FRAME), "a settled rope has nothing to do");

    world.hang(rope, [0.0, 0.0], [160.0, 60.0], 210.0);
    let took = frames(&mut world);
    assert!((30..400).contains(&took), "{took} frames");

    // The same place as without the way there.
    let mut still = World::default();
    let other = still.add([0.0, 0.0], [160.0, 60.0], 210.0);
    still.settle(other);
    for (one, two) in points(&world, rope).iter().zip(points(&still, other)) {
        assert!((one - two).abs() < 2.0, "{one} and {two}");
    }
}

#[test]
fn the_same_pins_wake_nothing() {
    let mut world = World::default();
    let rope = world.add([0.0, 0.0], [100.0, 0.0], 140.0);
    world.settle(rope);
    world.hang(rope, [0.0, 0.0], [100.0, 0.0], 140.0);
    assert!(!world.moves(rope));
}

#[test]
fn a_rope_nobody_sees_waits() {
    let mut world = World::default();
    let rope = world.add([0.0, 0.0], [100.0, 0.0], 140.0);
    world.see(rope, false);
    let before = points(&world, rope);
    assert!(!world.pass(FRAME));
    assert_eq!(points(&world, rope), before);
    world.see(rope, true);
    assert!(world.pass(FRAME));
    assert_ne!(points(&world, rope), before);
}

#[test]
fn a_slow_screen_shows_the_same_movement() {
    let run = |frame: u64, frames: usize| {
        let mut world = World::default();
        let rope = world.add([0.0, 0.0], [100.0, 0.0], 140.0);
        for _ in 0..frames {
            world.pass(Duration::from_millis(frame));
        }
        points(&world, rope)
    };
    assert_eq!(run(10, 40), run(40, 10));
}

#[test]
fn a_long_pause_is_not_caught_up() {
    let mut world = World::default();
    let rope = world.add([0.0, 0.0], [100.0, 0.0], 140.0);
    assert!(world.pass(Duration::from_secs(3_600)));
    assert!(world.moves(rope));
}

#[test]
fn a_removed_rope_leaves_its_place_to_the_next() {
    let mut world = World::default();
    let first = world.add([0.0, 0.0], [100.0, 0.0], 140.0);
    let second = world.add([0.0, 0.0], [200.0, 0.0], 240.0);
    let kept = points(&world, second);
    world.remove(first);
    world.settle(first);
    let third = world.add([5.0, 5.0], [100.0, 0.0], 140.0);
    assert_eq!(third, first);
    assert_eq!(points(&world, third)[..2], [5.0, 5.0]);
    assert_eq!(points(&world, second), kept);
}
