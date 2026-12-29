//! Runs the script thread by thread and records what JMeter would have written.

use std::collections::BTreeMap;

use jiff::{SignedDuration, Timestamp};

use crate::random::Random;
use crate::script::{
    AUTHORIZATION, Extract, HOST, Http, Kind, NOT_FOUND, PRODUCTS, Sampler, Step, THINK_BASE,
    THINK_RANGE, TOKEN, ThreadGroup, USERS, WAREHOUSES,
};

/// Median of a request refused for lack of a token.
const REFUSED_MEDIAN: SignedDuration = SignedDuration::from_millis(15);
const SCRIPT_MEDIAN: SignedDuration = SignedDuration::from_millis(2);
/// What answers the requests in turn. The second one can be slow.
pub(crate) const PODS: [&str; 3] = ["app-5c", "app-7f", "app-9b"];
const SLOW_POD: usize = 1;
const ERROR_BYTES: u32 = 214;

/// Something wrong with the server, for requests that start in `[from, until)`.
pub(crate) struct Fault {
    /// Names from the thread group down. Covers this request, or every one inside.
    pub on: String,
    /// Only the first ones of the thread group.
    pub threads: Option<u32>,
    pub from: Timestamp,
    pub until: Timestamp,
    pub effect: Effect,
}

#[derive(Clone, Copy)]
pub(crate) enum Effect {
    /// So many of a hundred requests fail.
    Fails { status: Status, percent: u64 },
    /// Response times in percent of the usual ones.
    Takes { percent: i32 },
    /// Response times climb evenly for `during`, and stay at `percent` of the usual ones.
    Climbs {
        percent: i32,
        during: SignedDuration,
    },
    /// Response times are the usual ones with up to `usual` users. Each time as many come on top,
    /// they take 25% more.
    FollowsUsers { usual: i32 },
    /// Something is full from `users` on. Each time as many come on top, every request waits
    /// `wait` longer.
    Full { users: i32, wait: SignedDuration },
    /// The pauses between requests get as much longer as there are more users than `users`.
    Paces { users: i32 },
    /// No pauses at all.
    NoPauses,
    /// The same as `Takes`, but only from one of the pods.
    SlowPod { percent: i32 },
    /// So much more time after the first byte.
    Lingers { extra: SignedDuration },
}

impl Fault {
    fn covers(&self, element: &str, thread: u32, start: Timestamp) -> bool {
        self.threads.is_none_or(|threads| thread <= threads)
            && self.from <= start
            && start < self.until
            && element
                .strip_prefix(self.on.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(" > "))
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Status {
    Ok,
    ServerError,
    Unavailable,
    Unauthorized,
}

impl Status {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Ok => "200",
            Self::ServerError => "500",
            Self::Unavailable => "503",
            Self::Unauthorized => "401",
        }
    }

    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::ServerError => "Internal Server Error",
            Self::Unavailable => "Service Unavailable",
            Self::Unauthorized => "Unauthorized",
        }
    }
}

/// One JTL line, still without the active thread counts.
pub(crate) struct Row {
    pub start: Timestamp,
    pub elapsed: SignedDuration,
    pub idle: SignedDuration,
    pub finish: Timestamp,
    /// When JMeter writes the line. Requests under a parent sample are written with it.
    pub written: Timestamp,
    /// Names from the thread group down, joined by ` > `.
    pub element: String,
    /// Runs under a controller with "Generate parent sample".
    pub under_parent: bool,
    pub label: String,
    pub code: &'static str,
    pub message: String,
    pub success: bool,
    pub data_type: &'static str,
    pub bytes: u32,
    pub sent_bytes: u32,
    pub url: Option<String>,
    pub latency: SignedDuration,
    pub connect: SignedDuration,
    pub group: usize,
    pub thread: u32,
    pub iteration: u64,
    /// Its place in [`PODS`].
    pub pod: usize,
}

pub(crate) struct Thread {
    pub group: usize,
    pub number: u32,
    pub start: Timestamp,
    /// The thread group's end, or later when its last sample was still running then.
    pub stop: Timestamp,
}

pub(crate) struct Run {
    /// In the order JMeter writes them.
    pub rows: Vec<Row>,
    pub threads: Vec<Thread>,
    /// How often each element never ran because an error ended the iteration.
    pub skipped: BTreeMap<String, u64>,
}

/// What a thread does after a step.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    Step,
    Loop,
    Stop,
}

pub(crate) fn run(
    groups: &[ThreadGroup],
    begin: Timestamp,
    seed: u64,
    faults: &[Fault],
) -> Result<Run, jiff::Error> {
    let mut run = Run {
        rows: Vec::new(),
        threads: Vec::new(),
        skipped: BTreeMap::new(),
    };
    let starts = groups
        .iter()
        .map(|group| starts(group, begin))
        .collect::<Result<Vec<_>, _>>()?;
    let planned = starts.concat();
    for (group_index, group) in groups.iter().enumerate() {
        let end = begin.checked_add(group.delay + group.duration)?;
        for (number, &start) in (1_u32..).zip(&starts[group_index]) {
            let stream = (group_index as u64) << 32 | u64::from(number);
            let mut worker = Worker {
                group: group_index,
                path: group.name.to_owned(),
                number,
                now: start,
                end,
                random: Random::new(seed, stream),
                variables: BTreeMap::from([("host", HOST.to_owned())]),
                faults,
                planned: &planned,
                connected: false,
                rows: Vec::new(),
                next_loop: group.next_loop,
                skipped: &mut run.skipped,
            };
            worker.run(group)?;
            let last = worker.rows.iter().map(|row| row.finish).max();
            let mut rows = worker.rows;
            run.threads.push(Thread {
                group: group_index,
                number,
                start,
                stop: last.map_or(end, |last| end.max(last)),
            });
            run.rows.append(&mut rows);
        }
    }
    // Stable, so each thread's rows keep their order.
    run.rows.sort_by_key(|row| row.written);
    Ok(run)
}

/// When each thread of the group starts.
fn starts(group: &ThreadGroup, begin: Timestamp) -> Result<Vec<Timestamp>, jiff::Error> {
    let threads = group.threads as i32;
    (0..threads)
        .map(|before| begin.checked_add(group.delay + group.ramp_up * before / threads))
        .collect()
}

struct Worker<'a> {
    group: usize,
    /// Names of the elements around the current one.
    path: String,
    number: u32,
    now: Timestamp,
    end: Timestamp,
    random: Random,
    variables: BTreeMap<&'static str, String>,
    faults: &'a [Fault],
    /// The start of every thread of the test. All stop together.
    planned: &'a [Timestamp],
    connected: bool,
    rows: Vec<Row>,
    next_loop: bool,
    skipped: &'a mut BTreeMap<String, u64>,
}

impl Worker<'_> {
    fn run(&mut self, group: &ThreadGroup) -> Result<(), jiff::Error> {
        for iteration in 1_u64.. {
            self.read_data_sets(group, iteration);
            for (at, step) in group.steps.iter().enumerate() {
                let next = match step {
                    Step::Sampler(one) => match self.sample(one, iteration)? {
                        Some(row) => {
                            let next = self.after(row.as_ref());
                            self.rows.extend(row);
                            next
                        }
                        None => Next::Stop,
                    },
                    Step::Transaction {
                        name,
                        parent_sample,
                        samplers,
                    } => self.transaction(name, *parent_sample, samplers, iteration)?,
                };
                match next {
                    Next::Step => {}
                    Next::Loop => {
                        self.skip(&group.steps[at + 1..]);
                        break;
                    }
                    Next::Stop => return Ok(()),
                }
            }
        }
        Ok(())
    }

    fn after(&self, row: Option<&Row>) -> Next {
        if self.next_loop && row.is_some_and(|row| !row.success) {
            Next::Loop
        } else {
            Next::Step
        }
    }

    fn skip(&mut self, steps: &[Step]) {
        for step in steps {
            match step {
                Step::Sampler(one) => self.skip_samplers("", std::slice::from_ref(one)),
                Step::Transaction { name, samplers, .. } => {
                    let element = format!("{} > {name}", self.path);
                    *self.skipped.entry(element).or_default() += 1;
                    self.skip_samplers(&format!(" > {name}"), samplers);
                }
            }
        }
    }

    fn skip_samplers(&mut self, inside: &str, samplers: &[Sampler]) {
        for one in samplers.iter().filter(|one| one.enabled) {
            let element = format!("{}{inside} > {}", self.path, one.name);
            *self.skipped.entry(element).or_default() += 1;
        }
    }

    /// A simplification of the shared CSV files: rows are dealt out by thread and iteration.
    fn read_data_sets(&mut self, group: &ThreadGroup, iteration: u64) {
        let row = (iteration - 1) * u64::from(group.threads) + u64::from(self.number) - 1;
        let user = row % USERS + 1;
        let warehouse = WAREHOUSES[(row % WAREHOUSES.len() as u64) as usize];
        self.variables.extend([
            ("username", format!("shopper{user:02}")),
            ("password", format!("invented-{user:02}")),
            ("productId", (1000 + row % PRODUCTS).to_string()),
            ("warehouse", warehouse.to_owned()),
        ]);
    }

    /// `None` when the thread has to stop, `Some(None)` for a disabled sampler.
    fn sample(
        &mut self,
        one: &Sampler,
        iteration: u64,
    ) -> Result<Option<Option<Row>>, jiff::Error> {
        if !one.enabled {
            return Ok(Some(None));
        }
        let think = THINK_BASE + self.random.duration_up_to(THINK_RANGE);
        let start = self.now.checked_add(self.pause(think))?;
        if start >= self.end {
            return Ok(None);
        }
        let label = self.substitute(one.name);
        let mut row = Row {
            start,
            elapsed: SignedDuration::ZERO,
            idle: SignedDuration::ZERO,
            finish: start,
            written: start,
            element: format!("{} > {}", self.path, one.name),
            under_parent: false,
            label,
            code: Status::Ok.code(),
            message: Status::Ok.message().to_owned(),
            success: true,
            data_type: "text",
            bytes: 0,
            sent_bytes: 0,
            url: None,
            latency: SignedDuration::ZERO,
            connect: SignedDuration::ZERO,
            group: self.group,
            thread: self.number,
            iteration,
            pod: (u64::from(self.number) + iteration) as usize % PODS.len(),
        };
        match &one.kind {
            Kind::Groovy { sets, .. } => {
                row.elapsed = self.random.latency(SCRIPT_MEDIAN);
                self.variables
                    .insert(sets, format!("CART-{}-{iteration}", self.number));
            }
            Kind::Http(http) => self.request(http, &mut row, iteration),
        }
        self.now = start.checked_add(row.elapsed)?;
        row.finish = self.now;
        row.written = self.now;
        Ok(Some(Some(row)))
    }

    fn request(&mut self, http: &Http, row: &mut Row, iteration: u64) {
        let status = self.status(http, row);
        let median = match status {
            Status::Unauthorized => REFUSED_MEDIAN,
            Status::Ok | Status::ServerError | Status::Unavailable => self.median(http, row),
        };
        let path = self.substitute(http.path);
        let body = http.body.map(|body| self.substitute(body));
        let authorization = if http.auth {
            self.substitute(AUTHORIZATION).len()
        } else {
            0
        };
        row.elapsed = self.random.latency(median);
        row.latency = row.elapsed * 9 / 10;
        row.elapsed += self.after_first_byte(row);
        if !self.connected {
            row.connect = row.elapsed / 4;
            self.connected = true;
        }
        row.code = status.code();
        status.message().clone_into(&mut row.message);
        row.success = matches!(status, Status::Ok);
        row.bytes = if row.success {
            http.response_bytes
        } else {
            ERROR_BYTES
        };
        row.sent_bytes = (180 + path.len() + body.map_or(0, |body| body.len()) + authorization)
            .try_into()
            .unwrap_or(u32::MAX);
        row.url = Some(format!("https://{HOST}{path}"));
        if let Some(extract) = &http.extract {
            if !row.success
                && matches!(
                    extract,
                    Extract::Regex {
                        keeps_old: true,
                        ..
                    }
                )
            {
                return;
            }
            let value = match (row.success, extract.variable()) {
                (false, _) => NOT_FOUND.to_owned(),
                (true, TOKEN) => format!("tok-{}-{iteration}", self.number),
                (true, _) => format!(
                    "ORD-{}",
                    100_000 + u64::from(self.number) * 1000 + iteration
                ),
            };
            self.variables.insert(extract.variable(), value);
        }
    }

    fn status(&mut self, http: &Http, row: &Row) -> Status {
        for fault in self.faults {
            if let Effect::Fails { status, percent } = fault.effect
                && fault.covers(&row.element, row.thread, row.start)
                // Without a draw when all of them fail, so the other numbers stay the same.
                && (percent == 100 || self.random.up_to(99) < percent)
            {
                return status;
            }
        }
        let token = self.variables.get(TOKEN);
        if http.auth && !http.open && token.is_none_or(|token| token == NOT_FOUND) {
            Status::Unauthorized
        } else {
            Status::Ok
        }
    }

    /// How many threads have started by then.
    fn users(&self, at: Timestamp) -> i32 {
        self.planned.iter().filter(|start| **start <= at).count() as i32
    }

    fn pause(&self, think: SignedDuration) -> SignedDuration {
        let covers = |fault: &&Fault| fault.covers(&self.path, self.number, self.now);
        self.faults
            .iter()
            .filter(covers)
            .fold(think, |think, fault| match fault.effect {
                Effect::Paces { users } => think * self.users(self.now).max(users) / users,
                Effect::NoPauses => SignedDuration::ZERO,
                _ => think,
            })
    }

    fn after_first_byte(&self, row: &Row) -> SignedDuration {
        let covering = self.faults.iter();
        let covering = covering.filter(|one| one.covers(&row.element, row.thread, row.start));
        covering.fold(SignedDuration::ZERO, |sum, fault| match fault.effect {
            Effect::Lingers { extra } => sum + extra,
            _ => sum,
        })
    }

    fn median(&self, http: &Http, row: &Row) -> SignedDuration {
        self.faults
            .iter()
            .filter(|fault| fault.covers(&row.element, row.thread, row.start))
            .fold(http.median, |median, fault| match fault.effect {
                Effect::Takes { percent } => median * percent / 100,
                Effect::SlowPod { percent } if row.pod == SLOW_POD => median * percent / 100,
                Effect::Climbs { percent, during } => {
                    let since = row.start.duration_since(fault.from).min(during);
                    let share = since.as_secs_f64() / during.as_secs_f64();
                    median + (median * (percent - 100) / 100).mul_f64(share)
                }
                Effect::FollowsUsers { usual } => {
                    let more = (self.users(row.start) - usual).max(0);
                    median * (4 * usual + more) / (4 * usual)
                }
                Effect::Full { users, wait } => {
                    median + wait * (self.users(row.start) - users).max(0) / users
                }
                Effect::Fails { .. }
                | Effect::Paces { .. }
                | Effect::NoPauses
                | Effect::SlowPod { .. }
                | Effect::Lingers { .. } => median,
            })
    }

    fn transaction(
        &mut self,
        name: &str,
        parent_sample: bool,
        samplers: &[Sampler],
        iteration: u64,
    ) -> Result<Next, jiff::Error> {
        let begin = self.now;
        let outside = self.path.len();
        self.path.push_str(" > ");
        self.path.push_str(name);
        let mut children = Vec::new();
        let mut next = Next::Step;
        for (at, one) in samplers.iter().enumerate() {
            next = match self.sample(one, iteration)? {
                Some(row) => {
                    let next = self.after(row.as_ref());
                    children.extend(row);
                    next
                }
                None => Next::Stop,
            };
            if next == Next::Loop {
                self.skip_samplers("", &samplers[at + 1..]);
            }
            if next != Next::Step {
                break;
            }
        }
        // JMeter finishes the controller's row before it starts the next loop.
        let running = next != Next::Stop;
        let summary = if parent_sample {
            Some(self.parent(name, begin, running, &children, iteration)?)
        } else {
            self.total(name, begin, running, &children, iteration)?
        };
        self.path.truncate(outside);
        // A parent sample is written before the requests under it, any other total after them.
        if parent_sample {
            let written = summary.as_ref().map_or(self.now, |row| row.written);
            self.rows.extend(summary);
            self.rows.extend(children.into_iter().map(|row| Row {
                written,
                under_parent: true,
                ..row
            }));
        } else {
            self.rows.append(&mut children);
            self.rows.extend(summary);
        }
        Ok(next)
    }

    /// The row after the requests, or none when no request ran.
    fn total(
        &self,
        name: &str,
        begin: Timestamp,
        complete: bool,
        children: &[Row],
        iteration: u64,
    ) -> Result<Option<Row>, jiff::Error> {
        let Some(last) = children.last() else {
            return Ok(None);
        };
        let elapsed = sum(children, |row| row.elapsed);
        let failing = failing(children);
        // JMeter also counts the request it was about to send when the thread had to stop.
        let started = children.len() + usize::from(!complete);
        Ok(Some(Row {
            start: begin,
            elapsed,
            // Pauses between children are left out of `elapsed` and reported here.
            idle: last.finish.duration_since(begin) - elapsed,
            finish: last.finish,
            written: self.written(complete, last),
            code: if failing == 0 { Status::Ok.code() } else { "" },
            message: summary_message(started, failing),
            success: failing == 0,
            latency: sum(children, |row| row.latency),
            connect: sum(children, |row| row.connect),
            ..self.transaction_row(name, children, iteration)
        }))
    }

    /// The row that "Generate parent sample" writes before the requests, even when none ran.
    fn parent(
        &self,
        name: &str,
        begin: Timestamp,
        complete: bool,
        children: &[Row],
        iteration: u64,
    ) -> Result<Row, jiff::Error> {
        let row = self.transaction_row(name, children, iteration);
        let Some(last) = children.last() else {
            return Ok(Row {
                start: begin,
                finish: begin,
                written: self.end.max(begin),
                ..row
            });
        };
        let failing = failing(children);
        let whole = last.finish.duration_since(begin);
        // Cut short, the controller never gets to take out the pauses and write its message.
        let elapsed = if complete {
            sum(children, |row| row.elapsed)
        } else {
            whole
        };
        let first_failing = children.iter().find(|row| !row.success);
        Ok(Row {
            start: begin,
            elapsed,
            idle: whole - elapsed,
            finish: last.finish,
            written: self.written(complete, last),
            code: first_failing.map_or(Status::Ok.code(), |row| row.code),
            message: if complete {
                summary_message(children.len(), failing)
            } else {
                String::new()
            },
            success: failing == 0,
            ..row
        })
    }

    /// A thread that had to stop writes its last controller row when the test ends.
    fn written(&self, complete: bool, last: &Row) -> Timestamp {
        if complete {
            last.finish
        } else {
            self.end.max(last.finish)
        }
    }

    /// What every controller row has in common.
    fn transaction_row(&self, name: &str, children: &[Row], iteration: u64) -> Row {
        Row {
            start: self.now,
            elapsed: SignedDuration::ZERO,
            idle: SignedDuration::ZERO,
            finish: self.now,
            written: self.now,
            element: self.path.clone(),
            under_parent: false,
            label: self.substitute(name),
            code: "",
            message: String::new(),
            success: true,
            data_type: "",
            bytes: children.iter().map(|row| row.bytes).sum(),
            sent_bytes: children.iter().map(|row| row.sent_bytes).sum(),
            url: None,
            latency: SignedDuration::ZERO,
            connect: SignedDuration::ZERO,
            group: self.group,
            thread: self.number,
            iteration,
            pod: children.last().map_or(0, |row| row.pod),
        }
    }

    /// Replaces each known `${name}`.
    fn substitute(&self, text: &str) -> String {
        self.variables
            .iter()
            .fold(text.to_owned(), |text, (name, value)| {
                text.replace(&format!("${{{name}}}"), value)
            })
    }
}

fn sum(rows: &[Row], of: fn(&Row) -> SignedDuration) -> SignedDuration {
    rows.iter()
        .map(of)
        .fold(SignedDuration::ZERO, |sum, one| sum + one)
}

fn failing(rows: &[Row]) -> usize {
    rows.iter().filter(|row| !row.success).count()
}

fn summary_message(samples: usize, failing: usize) -> String {
    format!("Number of samples in transaction : {samples}, number of failing samples : {failing}")
}
