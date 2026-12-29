//! Every number of the detector. They were tried on simulated runs, and real ones are wider.

/// Times are in buckets of 10 s.
pub(crate) const WINDOW: usize = 3;
/// The first of these in which a request has enough samples, or for errors enough failures.
pub(crate) const WIDTHS: [usize; 3] = [WINDOW, 2 * WINDOW, 4 * WINDOW];
/// The best part of a phase says what is normal: 5 minutes, or half of a shorter phase.
pub(crate) const BEST: usize = 30;
/// Fewer windows say too little about what is normal.
pub(crate) const BEST_WINDOWS: usize = 5;
/// So many windows beyond a limit begin a stretch, and so many normal ones end it.
pub(crate) const IN_A_ROW: usize = 2;
/// The scaled median distance from the median is as wide as a standard deviation.
pub(crate) const MAD_SCALE: f64 = 1.4826;
/// What is beyond a limit is at least so many of them away.
pub(crate) const FAR: f64 = 5.0;
/// A stretch goes back to the first window that is so far off, and by such a share.
pub(crate) const OFF: f64 = 3.0;
pub(crate) const OFF_SHARE: f64 = 0.2;

pub(crate) const MEDIAN: u8 = 50;
pub(crate) const MEDIAN_SAMPLES: u64 = 10;
pub(crate) const MEDIAN_TIMES: f64 = 1.5;
pub(crate) const HIGH: u8 = 90;
pub(crate) const HIGH_SAMPLES: u64 = 20;
pub(crate) const HIGH_TIMES: f64 = 2.0;
/// Slower by less than this doesn't matter. In milliseconds.
pub(crate) const SLOWER: f64 = 50.0;

pub(crate) const FAILURES: u64 = 3;
pub(crate) const ERRORS: f64 = 0.01;
pub(crate) const ERROR_TIMES: f64 = 3.0;
pub(crate) const ERROR_POINTS: f64 = 0.2;
/// What fails so often at its best never worked, so none of it is normal.
pub(crate) const FAILING: f64 = 0.5;

/// Failures that took as long as each other look like a timeout: so many of them, one in so many of
/// all failures, and none longer than this percentage of the shortest.
pub(crate) const TIMEOUT_FAILURES: u64 = 20;
pub(crate) const TIMEOUT_SHARE: u64 = 2;
pub(crate) const TIMEOUT_SPREAD: u64 = 101;
/// In milliseconds. What fails sooner was refused.
pub(crate) const TIMEOUT: u64 = 1_000;

/// Of the normal requests per active thread.
pub(crate) const THROUGHPUT: f64 = 0.7;

pub(crate) const SLA_WINDOW: usize = 6;
pub(crate) const SLA_SAMPLES: u64 = 30;
/// A limit is broken during the whole test when it is in so many percent of the windows with enough
/// samples. These are the shortest windows, in buckets, of which at least half have enough.
pub(crate) const TEST_OVER: usize = 90;
pub(crate) const TEST_LEAST: usize = 3;
/// The first one with enough is in the first of so many parts of the test, or right after.
pub(crate) const TEST_START: usize = 10;
pub(crate) const TEST_WINDOWS: [usize; 4] = [SLA_WINDOW, 12, 30, 60];

/// What is inside a user action explains a limit that it breaks for a whole level, when it is behind
/// one in so many of its failures, or of the time over the limit.
pub(crate) const EXPLAINED: u64 = 2;

pub(crate) const SPIKE: usize = 12;
/// What lasts for a whole level can begin so much later and end so much earlier.
pub(crate) const EDGE: usize = SLA_WINDOW;
/// In percent. With so many more users, slower is no surprise.
pub(crate) const MORE_USERS: u64 = 110;

/// Against the baseline.
pub(crate) const WORSE_TIMES: f64 = 1.2;
/// In milliseconds.
pub(crate) const WORSE: f64 = 20.0;
pub(crate) const MORE_ERRORS: f64 = 0.01;
pub(crate) const COMPARED_SAMPLES: u64 = 200;
/// What a request does on its own: the medians of so many equal parts of the longest level, which
/// has at least so many buckets.
pub(crate) const NOISE_PARTS: usize = 5;
pub(crate) const NOISE_LEVEL: usize = 30;
pub(crate) const NOISE_SAMPLES: u64 = 30;

/// Two runs differ as a whole when a typical request moved by more than this share, or when so many
/// percent moved in the same direction, each by more than a little. It takes so many requests, and
/// a request that moved by less than [`WORSE`] didn't.
pub(crate) const WHOLE_MOVED: f64 = 0.2;
pub(crate) const WHOLE_SAME: usize = 90;
pub(crate) const WHOLE_REQUESTS: usize = 3;
pub(crate) const WHOLE_LITTLE: f64 = 0.05;

/// Stretches that share one in so many parts of the shorter one belong together.
pub(crate) const SHARED: i64 = 2;
/// A request that has one in so many of the failures of a user action is named with it.
pub(crate) const NAMED: u64 = 5;

/// A hidden limit: so many times the users, for less than so many times the requests per second.
pub(crate) const FULL_USERS: f64 = 1.2;
pub(crate) const FULL_THROUGHPUT: f64 = 1.05;
/// So much of the longer time per user and request comes from the response time.
pub(crate) const FULL_WAITING: f64 = 0.7;
pub(crate) const FULL_ERRORS: f64 = 0.05;
/// In milliseconds.
pub(crate) const FULL_LENGTH: u64 = 60_000;
pub(crate) const FULL_SAMPLES: u64 = 200;
/// Without two levels, the ramp-up with so many of the users is compared with its end.
pub(crate) const FULL_BEFORE: (f64, f64) = (0.6, 0.8);
pub(crate) const FULL_END: f64 = 0.95;

/// Requests whose time is split, and in percent how many of the samples have to say it.
pub(crate) const SPLIT: usize = 5;
pub(crate) const SPLIT_SAMPLES: u64 = 95;

/// What the slow ones share: so many of them come from one place, so much more than its share of
/// all, and that in both halves of the time.
pub(crate) const SHARE: f64 = 0.6;
pub(crate) const SHARE_POINTS: f64 = 0.3;
pub(crate) const SHARE_SAMPLES: u64 = 50;
/// The slow ones are also slower than the rest on average, by so many times and by [`SLOWER`].
pub(crate) const SHARE_TIMES: f64 = 1.2;
pub(crate) const SHARE_INCIDENTS: usize = 10;
pub(crate) const SHARE_USERS: usize = 3;
/// With more different values than this, what the tester saved is no place such as a pod.
pub(crate) const RECORDED: usize = 50;

/// Regular spikes: a request is slow at so many times its median and so many milliseconds above it,
/// and a bucket when so many of its requests are, of at least so many.
pub(crate) const SPIKE_TIMES: f64 = 3.0;
pub(crate) const SPIKE_SLOWER: f64 = 50.0;
pub(crate) const SPIKE_SHARE: f64 = 0.2;
pub(crate) const SPIKE_SAMPLES: u64 = 10;
/// In buckets.
pub(crate) const SPIKE_LONGEST: usize = 6;
pub(crate) const SPIKE_GAP: usize = 3;
pub(crate) const SPIKES: usize = 5;
pub(crate) const SPIKES_SURE: usize = 10;
/// The gaps are as far as this from the middle one, or a bucket.
pub(crate) const SPIKE_OFF: f64 = 0.1;
/// With so many more requests in the spikes, the test makes them itself.
pub(crate) const SPIKE_WAVES: f64 = 1.2;

/// Failures that come back: so many moments of so many failures each, at most so long. In buckets,
/// with less than [`FAIL_APART`] between two failures of the same moment.
pub(crate) const FAIL_BURSTS: usize = 3;
pub(crate) const FAIL_SURE: usize = 5;
pub(crate) const FAIL_SURER: usize = 10;
pub(crate) const FAIL_LEAST: u64 = 3;
pub(crate) const FAIL_LONGEST: usize = 12;
/// A moment is at most this part of the shortest gap. Failures at random times come close together
/// too, but not so short and so far apart.
pub(crate) const FAIL_SHORT: usize = 4;
pub(crate) const FAIL_APART: usize = 3;
/// From the beginning of one to the next.
pub(crate) const FAIL_GAP: usize = 6;
/// So many of all failures of the request are in these moments.
pub(crate) const FAIL_INSIDE: f64 = 0.8;

/// Slow drift, over so many equal parts of a level.
pub(crate) const DRIFT_PARTS: usize = 6;
/// In buckets.
pub(crate) const DRIFT_LENGTH: usize = 90;
pub(crate) const DRIFT_SURE: usize = 360;
pub(crate) const DRIFT_SAMPLES: u64 = 50;
pub(crate) const DRIFT_TIMES: f64 = 1.1;
/// In milliseconds.
pub(crate) const DRIFT_SLOWER: f64 = 20.0;
/// So many steps go up, and none has more than this share of the rise.
pub(crate) const DRIFT_UP: usize = 4;
pub(crate) const DRIFT_STEP: f64 = 0.4;

/// In percent of the threads that their names show at once. A load generator that says about as many
/// counts all of them, not only its own.
pub(crate) const TOTAL_LEAST: u64 = 90;
pub(crate) const TOTAL_MOST: u64 = 110;
