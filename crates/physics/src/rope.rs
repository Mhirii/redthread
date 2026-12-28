//! A thread that hangs between two pins.

/// One more than its pieces. The ends are the pins.
pub const POINTS: usize = 21;

pub type Point = [f32; 2];

/// How far it falls in one step, from standing still.
const FALL: f32 = 0.17;
/// How much of its movement a rope keeps from one step to the next.
const KEEPS: f32 = 0.97;
/// The same when only the place where it ends up counts.
const KEEPS_LITTLE: f32 = 0.9;
/// How often each step pulls the pieces back to their length.
const PULLS: usize = 24;
/// It rests once nothing moved further than this in one step, for this many steps.
const STILL: f32 = 0.02;
const STILL_STEPS: u32 = 24;
/// More than it needs to come to rest from anywhere.
const SETTLING_STEPS: usize = 1_500;

pub struct Rope {
    points: [Point; POINTS],
    before: [Point; POINTS],
    piece: f32,
    still: u32,
}

impl Rope {
    /// Pulled straight, and about to fall.
    pub fn new(start: Point, end: Point, length: f32) -> Self {
        let mut points = [start; POINTS];
        for (index, point) in points.iter_mut().enumerate() {
            let along = index as f32 / (POINTS - 1) as f32;
            *point = [
                start[0] + (end[0] - start[0]) * along,
                start[1] + (end[1] - start[1]) * along,
            ];
        }
        Self {
            points,
            before: points,
            piece: length / (POINTS - 1) as f32,
            still: 0,
        }
    }

    pub fn points(&self) -> &[Point; POINTS] {
        &self.points
    }

    pub fn rests(&self) -> bool {
        self.still >= STILL_STEPS
    }

    /// Moves the pins. The rest follows in the next steps.
    pub fn hang(&mut self, start: Point, end: Point, length: f32) {
        let piece = length / (POINTS - 1) as f32;
        if self.points[0] == start && self.points[POINTS - 1] == end && self.piece == piece {
            return;
        }
        self.points[0] = start;
        self.points[POINTS - 1] = end;
        self.piece = piece;
        self.still = 0;
    }

    pub fn step(&mut self) {
        self.advance(KEEPS);
    }

    /// Goes to where it ends up, without the way there.
    pub fn settle(&mut self) {
        self.sag();
        for _ in 0..SETTLING_STEPS {
            if self.rests() {
                return;
            }
            self.advance(KEEPS_LITTLE);
        }
        self.still = STILL_STEPS;
    }

    /// Bends it to about where it ends up, which leaves little to settle.
    fn sag(&mut self) {
        let [start, end] = [self.points[0], self.points[POINTS - 1]];
        let straight = (end[0] - start[0]).hypot(end[1] - start[1]);
        let spare = (self.piece * (POINTS - 1) as f32 - straight).max(0.0);
        let depth = (0.375 * straight * spare).sqrt();
        for (index, point) in self.points.iter_mut().enumerate() {
            let along = index as f32 / (POINTS - 1) as f32;
            *point = [
                start[0] + (end[0] - start[0]) * along,
                start[1] + (end[1] - start[1]) * along + 4.0 * depth * along * (1.0 - along),
            ];
        }
        self.before = self.points;
        self.still = 0;
    }

    fn advance(&mut self, keeps: f32) {
        let old = self.points;
        for index in 1..POINTS - 1 {
            let [x, y] = old[index];
            let [was_x, was_y] = self.before[index];
            self.points[index] = [x + (x - was_x) * keeps, y + (y - was_y) * keeps + FALL];
        }
        for _ in 0..PULLS {
            self.pull();
        }
        self.before = old;
        let most = old
            .iter()
            .zip(&self.points)
            .map(|(was, now)| (now[0] - was[0]).abs().max((now[1] - was[1]).abs()))
            .fold(0.0, f32::max);
        self.still = if most < STILL { self.still + 1 } else { 0 };
    }

    /// Brings each piece back to its length. The pins don't give way.
    fn pull(&mut self) {
        for index in 0..POINTS - 1 {
            let [a, b] = [self.points[index], self.points[index + 1]];
            let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
            let distance = dx.hypot(dy).max(0.001);
            let too_long = (distance - self.piece) / distance;
            let (first, last) = (index == 0, index + 2 == POINTS);
            let share = if first || last { 1.0 } else { 0.5 };
            if !first {
                self.points[index] = [a[0] + dx * too_long * share, a[1] + dy * too_long * share];
            }
            if !last {
                self.points[index + 1] =
                    [b[0] - dx * too_long * share, b[1] - dy * too_long * share];
            }
        }
    }
}
