//! Runs the script thread by thread and records what JMeter would have written.

use std::collections::BTreeMap;

use jiff::{SignedDuration, Timestamp};

use crate::random::Random;
use crate::script::{
    AUTHORIZATION, HOST, Http, Kind, NOT_FOUND, PRODUCTS, Sampler, Step, THINK_BASE, THINK_RANGE,
    TOKEN, ThreadGroup, USERS, WAREHOUSES,
};

/// Median of a request refused for lack of a token.
const REFUSED_MEDIAN: SignedDuration = SignedDuration::from_millis(15);
const SCRIPT_MEDIAN: SignedDuration = SignedDuration::from_millis(2);
const ERROR_BYTES: u32 = 214;

/// Login fails for the first `threads` threads of the first thread group, for requests that
/// start in `[from, until)`.
pub(crate) struct LoginFault {
    pub threads: u32,
    pub from: Timestamp,
    pub until: Timestamp,
}

#[derive(Clone, Copy)]
pub(crate) enum Status {
    Ok,
    ServerError,
    Unauthorized,
}

impl Status {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Ok => "200",
            Self::ServerError => "500",
            Self::Unauthorized => "401",
        }
    }

    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::ServerError => "Internal Server Error",
            Self::Unauthorized => "Unauthorized",
        }
    }
}

/// One JTL line, still without the active thread counts.
pub(crate) struct Row {
    pub start: Timestamp,
    pub elapsed: SignedDuration,
    pub idle: SignedDuration,
    /// When JMeter would write the line.
    pub finish: Timestamp,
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
}

pub(crate) struct Thread {
    pub group: usize,
    pub start: Timestamp,
    /// The thread group's end, or later when its last sample was still running then.
    pub stop: Timestamp,
}

pub(crate) struct Run {
    /// In the order the samples finish.
    pub rows: Vec<Row>,
    pub threads: Vec<Thread>,
}

pub(crate) fn run(
    groups: &[ThreadGroup],
    begin: Timestamp,
    seed: u64,
    fault: Option<&LoginFault>,
) -> Result<Run, jiff::Error> {
    let mut run = Run {
        rows: Vec::new(),
        threads: Vec::new(),
    };
    for (group_index, group) in groups.iter().enumerate() {
        let end = begin.checked_add(group.duration)?;
        for number in 1..=group.threads {
            let start =
                begin.checked_add(group.ramp_up * (number as i32 - 1) / group.threads as i32)?;
            let stream = (group_index as u64) << 32 | u64::from(number);
            let mut worker = Worker {
                group: group_index,
                number,
                now: start,
                end,
                random: Random::new(seed, stream),
                variables: BTreeMap::from([("host", HOST.to_owned())]),
                fault: fault.filter(|fault| group_index == 0 && number <= fault.threads),
                connected: false,
                rows: Vec::new(),
            };
            worker.run(group)?;
            let last = worker.rows.last().map_or(end, |row| row.finish);
            run.threads.push(Thread {
                group: group_index,
                start,
                stop: end.max(last),
            });
            run.rows.append(&mut worker.rows);
        }
    }
    // Stable, so a controller stays behind its last child.
    run.rows.sort_by_key(|row| row.finish);
    Ok(run)
}

struct Worker<'a> {
    group: usize,
    number: u32,
    now: Timestamp,
    end: Timestamp,
    random: Random,
    variables: BTreeMap<&'static str, String>,
    fault: Option<&'a LoginFault>,
    connected: bool,
    rows: Vec<Row>,
}

impl Worker<'_> {
    fn run(&mut self, group: &ThreadGroup) -> Result<(), jiff::Error> {
        for iteration in 1_u64.. {
            self.read_data_sets(group, iteration);
            for step in &group.steps {
                let running = match step {
                    Step::Sampler(one) => match self.sample(one, iteration)? {
                        Some(row) => {
                            self.rows.extend(row);
                            true
                        }
                        None => false,
                    },
                    Step::Transaction {
                        name,
                        parent_sample,
                        samplers,
                    } => self.transaction(name, *parent_sample, samplers, iteration)?,
                };
                if !running {
                    return Ok(());
                }
            }
        }
        Ok(())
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
        let start = self.now.checked_add(think)?;
        if start >= self.end {
            return Ok(None);
        }
        let label = self.substitute(one.name);
        let mut row = Row {
            start,
            elapsed: SignedDuration::ZERO,
            idle: SignedDuration::ZERO,
            finish: start,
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
        Ok(Some(Some(row)))
    }

    fn request(&mut self, http: &Http, row: &mut Row, iteration: u64) {
        let status = self.status(http, row.start);
        let median = match status {
            Status::Unauthorized => REFUSED_MEDIAN,
            Status::Ok | Status::ServerError => http.median,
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

    fn status(&self, http: &Http, start: Timestamp) -> Status {
        let logs_in = http
            .extract
            .as_ref()
            .is_some_and(|extract| extract.variable() == TOKEN);
        let failing = self
            .fault
            .is_some_and(|fault| fault.from <= start && start < fault.until);
        if logs_in && failing {
            Status::ServerError
        } else if http.auth && self.variables.get(TOKEN).is_none_or(|t| t == NOT_FOUND) {
            Status::Unauthorized
        } else {
            Status::Ok
        }
    }

    /// Returns whether the thread goes on.
    fn transaction(
        &mut self,
        name: &str,
        parent_sample: bool,
        samplers: &[Sampler],
        iteration: u64,
    ) -> Result<bool, jiff::Error> {
        let mut children = Vec::new();
        let mut running = true;
        for one in samplers {
            match self.sample(one, iteration)? {
                Some(row) => children.extend(row),
                None => {
                    running = false;
                    break;
                }
            }
        }
        let Some(summary) = self.summary(name, parent_sample, &children)? else {
            return Ok(running);
        };
        if !parent_sample {
            self.rows.append(&mut children);
        }
        self.rows.push(summary);
        Ok(running)
    }

    /// The controller's own row, or none when no child ran.
    fn summary(
        &self,
        name: &str,
        parent_sample: bool,
        children: &[Row],
    ) -> Result<Option<Row>, jiff::Error> {
        let (Some(first), Some(last)) = (children.first(), children.last()) else {
            return Ok(None);
        };
        let total = |of: fn(&Row) -> SignedDuration| {
            children
                .iter()
                .map(of)
                .fold(SignedDuration::ZERO, |sum, one| sum + one)
        };
        let elapsed = total(|row| row.elapsed);
        let failing = children.iter().filter(|row| !row.success).count();
        let code = match children.iter().find(|row| !row.success) {
            None => Status::Ok.code(),
            Some(child) if parent_sample => child.code,
            Some(_) => "",
        };
        Ok(Some(Row {
            start: first.start,
            elapsed,
            // Pauses between children are left out of `elapsed` and reported here.
            idle: last.finish.duration_since(first.start) - elapsed,
            finish: last.finish,
            label: self.substitute(name),
            code,
            message: format!(
                "Number of samples in transaction : {}, number of failing samples : {failing}",
                children.len()
            ),
            success: failing == 0,
            data_type: "",
            bytes: children.iter().map(|row| row.bytes).sum(),
            sent_bytes: children.iter().map(|row| row.sent_bytes).sum(),
            url: None,
            latency: total(|row| row.latency),
            connect: total(|row| row.connect),
            group: self.group,
            thread: self.number,
        }))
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
