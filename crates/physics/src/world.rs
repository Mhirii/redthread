//! All that moves on the board, with one clock and one rule for sleeping.

use std::time::Duration;

use crate::rope::{POINTS, Point, Rope};

/// Always the same, so that a slow screen gives the same movement as a fast one.
const STEP: Duration = Duration::from_micros(8_333);
/// After a longer pause it goes on from where it was, and doesn't catch up.
const LONGEST: Duration = Duration::from_millis(50);

struct Held {
    rope: Rope,
    /// Nobody sees the others, so they wait.
    seen: bool,
}

#[derive(Default)]
pub struct World {
    ropes: Vec<Option<Held>>,
    /// Of every rope, one after the other: x and y of each point.
    positions: Vec<f32>,
    waiting: Duration,
}

impl World {
    /// Gives the rope's number, which says where its positions start. Numbers are used again.
    pub fn add(&mut self, start: Point, end: Point, length: f32) -> usize {
        let held = Held {
            rope: Rope::new(start, end, length),
            seen: true,
        };
        let number = self.ropes.iter().position(Option::is_none);
        let number = number.unwrap_or_else(|| {
            self.ropes.push(None);
            self.positions.resize(self.ropes.len() * POINTS * 2, 0.0);
            self.ropes.len() - 1
        });
        self.ropes[number] = Some(held);
        self.write(number);
        number
    }

    pub fn remove(&mut self, number: usize) {
        if let Some(held) = self.ropes.get_mut(number) {
            *held = None;
        }
    }

    pub fn hang(&mut self, number: usize, start: Point, end: Point, length: f32) {
        if let Some(held) = self.held(number) {
            held.rope.hang(start, end, length);
            self.write(number);
        }
    }

    pub fn settle(&mut self, number: usize) {
        if let Some(held) = self.held(number) {
            held.rope.settle();
            self.write(number);
        }
    }

    pub fn see(&mut self, number: usize, seen: bool) {
        if let Some(held) = self.held(number) {
            held.seen = seen;
        }
    }

    pub fn moves(&self, number: usize) -> bool {
        matches!(self.ropes.get(number), Some(Some(held)) if held.seen && !held.rope.rests())
    }

    /// Lets time pass. False once everything rests, and then nobody has to ask again.
    pub fn pass(&mut self, time: Duration) -> bool {
        self.waiting += time.min(LONGEST);
        while self.waiting >= STEP {
            self.waiting -= STEP;
            for held in self.ropes.iter_mut().flatten() {
                if held.seen && !held.rope.rests() {
                    held.rope.step();
                }
            }
        }
        let mut any = false;
        for number in 0..self.ropes.len() {
            self.write(number);
            any |= self.moves(number);
        }
        if !any {
            self.waiting = Duration::ZERO;
        }
        any
    }

    pub fn positions(&self) -> &[f32] {
        &self.positions
    }

    fn held(&mut self, number: usize) -> Option<&mut Held> {
        self.ropes.get_mut(number)?.as_mut()
    }

    fn write(&mut self, number: usize) {
        let Some(Some(held)) = self.ropes.get(number) else {
            return;
        };
        let from = number * POINTS * 2;
        let place = &mut self.positions[from..from + POINTS * 2];
        place.copy_from_slice(held.rope.points().as_flattened());
    }
}
