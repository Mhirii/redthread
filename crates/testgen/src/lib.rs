//! Synthetic JMX, JTL and metrics with known faults.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use jiff::{SignedDuration, Timestamp};

mod big;
pub mod board;
pub mod expected;
pub mod hostile;
mod jmx;
pub mod messy;
mod output;
mod random;
pub mod samples;
mod script;
pub mod secrets;
mod simulate;
mod variant;

use script::{CHECKOUT, SHOPPERS, STOCK_FEED};
use simulate::{Effect, Fault, Status};

pub use big::write_big;
pub use variant::{Encoding, Layout, Packing, Time, Variant, elements, results};

/// Every run starts at this time.
const RUN_START: &str = "2026-03-03T09:00:00Z";
const RUN_LENGTH: SignedDuration = SignedDuration::from_mins(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Scenario {
    /// Nothing fails.
    CleanRun,
    /// Login fails for some threads, and the requests using its token return 401.
    LoginCascade,
    /// The login cascade, with a script that hides where the token is set.
    HiddenLogin,
    /// Half of the requests for a product fail for 3 minutes.
    ErrorBurst,
    /// Every request fails for 2 minutes.
    GeneralOutage,
    /// The clean run with a slower checkout. Compare it with the clean run of the same seed.
    Regression,
    /// Two more groups of threads start later, and response times rise with the users.
    LoadOnly,
    /// The connection pool of the database is full, and what needs it gets six times slower.
    PoolSaturation,
}

/// What the analysis should notice by itself. It has no expected file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Trouble {
    /// The steps of [`Scenario::LoadOnly`]. From 30 users on, more of them only wait longer.
    Ceiling,
    /// The same steps, but the pauses grow with the users. The server is hardly any slower.
    Paced,
    /// The list of items takes a second longer after its first byte.
    LargeAnswers,
    /// The clean run from two load generators, and what the first one sends takes three times as
    /// long.
    SlowGenerator,
    /// The clean run, with three shoppers for whom everything takes three times as long.
    SlowUsers,
    /// The clean run, five times slower for 10 s every two minutes, nine times.
    EveryTwoMinutes,
    /// The same nine times at uneven intervals.
    UnevenSpikes,
    /// Only four times, every two minutes.
    FourSpikes,
    /// The clean run, in which logins fail for 20 s every seven minutes, three times.
    RegularFailures,
    /// The clean run, in which one login of ten fails at any time.
    RandomFailures,
    /// The clean run with the pod of each request in a last column. One of three takes three times
    /// as long.
    SlowPod,
    /// Response times climb evenly to twice the usual over the whole run.
    Drift,
    /// The clean run without the pauses between the requests.
    NoPauses,
}

/// Changes to [`Scenario::LoginCascade`]. The default changes nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Twist {
    /// The shoppers start the next loop after an error.
    pub next_loop: bool,
    /// `GET /api/me` sends the token, but answers without one too.
    pub open_account: bool,
    /// The login's extractor has no default value, so a failed login leaves the old token.
    pub keeps_token: bool,
}

/// What [`twisted`] knows about its own run.
#[derive(Debug, PartialEq, Eq)]
pub struct Truth {
    /// The iteration of each row of the results, from 1 in each thread.
    pub iterations: Vec<u64>,
    /// How often each element, named from the thread group down, never ran because an error
    /// ended the iteration.
    pub skipped: BTreeMap<String, u64>,
}

/// The five files of a generated run.
#[derive(Debug, PartialEq, Eq)]
pub struct Dataset {
    pub script: Vec<u8>,
    pub results: Vec<u8>,
    pub metrics: Vec<u8>,
    pub expected: &'static str,
    /// The limits that `expected` goes by.
    pub slas: &'static str,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("can't write {path}: {source}")]
    Write { path: PathBuf, source: io::Error },
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Csv(#[from] csv::Error),
    #[error(transparent)]
    Time(#[from] jiff::Error),
    #[error(transparent)]
    Zip(#[from] zip::result::ZipError),
}

/// What happened in a run, before it is written to files.
struct Simulated {
    groups: Vec<script::ThreadGroup>,
    run: simulate::Run,
    begin: Timestamp,
    end: Timestamp,
    pool_full_from: Option<Timestamp>,
    expected: &'static str,
    /// The one it was really made with.
    seed: u64,
}

fn simulated(scenario: Scenario, seed: u64, twist: Twist) -> Result<Simulated, Error> {
    let begin: Timestamp = RUN_START.parse()?;
    let end = begin.checked_add(RUN_LENGTH)?;
    let after = |minutes| begin.checked_add(SignedDuration::from_mins(minutes));
    let fails = |on: String, threads, from, until, status, percent| {
        Ok::<_, jiff::Error>(Fault {
            on,
            threads,
            from: after(from)?,
            until: after(until)?,
            effect: Effect::Fails { status, percent },
        })
    };
    let mut groups = script::thread_groups(twist);
    let mut pool_full_from = None;
    let (faults, seed) = match scenario {
        Scenario::CleanRun => (vec![], seed),
        Scenario::LoginCascade | Scenario::HiddenLogin => {
            let login = format!("{SHOPPERS} > T01_Login > POST /api/session");
            let fault = fails(login, Some(12), 10, 13, Status::ServerError, 100)?;
            if scenario == Scenario::HiddenLogin {
                script::hide_token(&mut groups);
            }
            (vec![fault], seed)
        }
        Scenario::ErrorBurst => {
            let product = format!("{SHOPPERS} > T02_Browse catalogue > Get product ${{productId}}");
            let fault = fails(product, None, 8, 11, Status::ServerError, 50)?;
            (vec![fault], seed)
        }
        Scenario::GeneralOutage => {
            let all = |group: &str| fails(group.to_owned(), None, 12, 14, Status::Unavailable, 100);
            (vec![all(SHOPPERS)?, all(STOCK_FEED)?], seed)
        }
        Scenario::Regression => {
            let checkout = Fault {
                on: format!("{SHOPPERS} > {CHECKOUT}"),
                threads: None,
                from: begin,
                until: end,
                effect: Effect::Takes { percent: 160 },
            };
            // With the seed of its baseline, both would differ in nothing but the checkout.
            (vec![checkout], seed.wrapping_add(1))
        }
        Scenario::LoadOnly => {
            groups = script::steps();
            let usual = groups[0].threads as i32;
            let faults = groups.iter().map(|group| Fault {
                on: group.name.to_owned(),
                threads: None,
                from: begin,
                until: end,
                effect: Effect::FollowsUsers { usual },
            });
            (faults.collect(), seed)
        }
        Scenario::PoolSaturation => {
            let from = after(7)?;
            pool_full_from = Some(from.checked_sub(SignedDuration::from_secs(20))?);
            let slow = [
                "T01_Login > POST /api/session",
                "T02_Browse catalogue",
                "T03_My account",
                CHECKOUT,
            ];
            let faults = slow.map(|on| Fault {
                on: format!("{SHOPPERS} > {on}"),
                threads: None,
                from,
                until: end,
                effect: Effect::Climbs {
                    percent: 600,
                    during: SignedDuration::from_mins(5),
                },
            });
            (faults.into(), seed)
        }
    };
    let expected = match scenario {
        Scenario::CleanRun => include_str!("../expected/clean-run.json"),
        // The truth is the same. Only the script says less.
        Scenario::LoginCascade | Scenario::HiddenLogin => {
            include_str!("../expected/login-cascade.json")
        }
        Scenario::ErrorBurst => include_str!("../expected/error-burst.json"),
        Scenario::GeneralOutage => include_str!("../expected/general-outage.json"),
        Scenario::Regression => include_str!("../expected/regression.json"),
        Scenario::LoadOnly => include_str!("../expected/load-only.json"),
        Scenario::PoolSaturation => include_str!("../expected/pool-saturation.json"),
    };
    let run = simulate::run(&groups, begin, seed, &faults)?;
    Ok(Simulated {
        groups,
        run,
        begin,
        end,
        pool_full_from,
        expected,
        seed,
    })
}

/// The same scenario and seed always give the same bytes.
pub fn generate(scenario: Scenario, seed: u64) -> Result<Dataset, Error> {
    let simulated = simulated(scenario, seed, Twist::default())?;
    Ok(Dataset {
        script: jmx::write(&simulated.groups)?,
        results: variant::write(&simulated, &Variant::default())?,
        metrics: output::metrics(
            &simulated.run,
            simulated.begin,
            simulated.end,
            simulated.seed,
            simulated.pool_full_from,
        )?,
        expected: simulated.expected,
        slas: include_str!("../expected/slas.yaml"),
    })
}

/// The script and results of a scenario with `twist`, and what a correct reading of them gives.
pub fn twisted(
    scenario: Scenario,
    seed: u64,
    twist: Twist,
) -> Result<(Vec<u8>, Vec<u8>, Truth), Error> {
    let simulated = simulated(scenario, seed, twist)?;
    let truth = Truth {
        iterations: simulated.run.rows.iter().map(|row| row.iteration).collect(),
        skipped: simulated.run.skipped.clone(),
    };
    Ok((
        jmx::write(&simulated.groups)?,
        variant::write(&simulated, &Variant::default())?,
        truth,
    ))
}

/// The script and results of a run with `trouble`.
pub fn troubled(trouble: Trouble, seed: u64) -> Result<(Vec<u8>, Vec<u8>), Error> {
    let begin: Timestamp = RUN_START.parse()?;
    let end = begin.checked_add(RUN_LENGTH)?;
    let always = |on: &str, effect| Fault {
        on: on.to_owned(),
        threads: None,
        from: begin,
        until: end,
        effect,
    };
    let on_all = |groups: &[script::ThreadGroup], effect| -> Vec<Fault> {
        let groups = groups.iter();
        groups.map(|group| always(group.name, effect)).collect()
    };
    let (groups, faults) = match trouble {
        Trouble::Ceiling => {
            let groups = script::steps();
            // One of ten samplers is a script and doesn't wait, so the others do for it.
            let wait = SignedDuration::from_millis(3_450);
            let faults = on_all(&groups, Effect::Full { users: 30, wait });
            (groups, faults)
        }
        Trouble::Paced => {
            let groups = script::steps();
            let wait = SignedDuration::from_millis(20);
            let mut faults = on_all(&groups, Effect::Paces { users: 30 });
            faults.extend(on_all(&groups, Effect::Full { users: 30, wait }));
            (groups, faults)
        }
        Trouble::LargeAnswers => {
            let extra = SignedDuration::from_secs(1);
            let items = format!("{SHOPPERS} > T02_Browse catalogue > GET /api/items");
            let faults = vec![always(&items, Effect::Lingers { extra })];
            (script::thread_groups(Twist::default()), faults)
        }
        // `Fault::threads` takes the first ones.
        Trouble::SlowGenerator | Trouble::SlowUsers => {
            let threads = if trouble == Trouble::SlowUsers { 3 } else { 15 };
            let slow = Fault {
                threads: Some(threads),
                ..always(SHOPPERS, Effect::Takes { percent: 300 })
            };
            (script::thread_groups(Twist::default()), vec![slow])
        }
        Trouble::EveryTwoMinutes | Trouble::UnevenSpikes | Trouble::FourSpikes => {
            let after: &[i64] = match trouble {
                Trouble::UnevenSpikes => &[135, 190, 400, 470, 640, 700, 910, 960, 1_110],
                Trouble::FourSpikes => &[135, 255, 375, 495],
                _ => &[135, 255, 375, 495, 615, 735, 855, 975, 1_095],
            };
            let groups = script::thread_groups(Twist::default());
            let mut faults = Vec::new();
            for &after in after {
                let from = begin.checked_add(SignedDuration::from_secs(after))?;
                let until = from.checked_add(SignedDuration::from_secs(10))?;
                let slow = on_all(&groups, Effect::Takes { percent: 500 });
                faults.extend(slow.into_iter().map(|one| Fault { from, until, ..one }));
            }
            (groups, faults)
        }
        Trouble::RegularFailures | Trouble::RandomFailures => {
            let is_random = trouble == Trouble::RandomFailures;
            let fails = Effect::Fails {
                status: Status::Unavailable,
                percent: if is_random { 10 } else { 100 },
            };
            let login = || {
                always(
                    &format!("{SHOPPERS} > T01_Login > POST /api/session"),
                    fails,
                )
            };
            let faults = if is_random {
                vec![login()]
            } else {
                let mut faults = Vec::new();
                for after in [155, 575, 995] {
                    let from = begin.checked_add(SignedDuration::from_secs(after))?;
                    let until = from.checked_add(SignedDuration::from_secs(20))?;
                    faults.push(Fault {
                        from,
                        until,
                        ..login()
                    });
                }
                faults
            };
            (script::thread_groups(Twist::default()), faults)
        }
        Trouble::SlowPod => {
            let groups = script::thread_groups(Twist::default());
            let faults = on_all(&groups, Effect::SlowPod { percent: 300 });
            (groups, faults)
        }
        Trouble::NoPauses => {
            let groups = script::thread_groups(Twist::default());
            let faults = on_all(&groups, Effect::NoPauses);
            (groups, faults)
        }
        Trouble::Drift => {
            let groups = script::thread_groups(Twist::default());
            let during = RUN_LENGTH;
            let faults = on_all(
                &groups,
                Effect::Climbs {
                    percent: 200,
                    during,
                },
            );
            (groups, faults)
        }
    };
    let variant = Variant {
        pods: trouble == Trouble::SlowPod,
        second_from: (trouble == Trouble::SlowGenerator).then_some(16),
        ..Variant::default()
    };
    let simulated = Simulated {
        run: simulate::run(&groups, begin, seed, &faults)?,
        groups,
        begin,
        end,
        pool_full_from: None,
        expected: "",
        seed,
    };
    Ok((
        jmx::write(&simulated.groups)?,
        variant::write(&simulated, &variant)?,
    ))
}

impl Dataset {
    /// Writes `script.jmx`, `results.jtl`, `metrics.csv`, `expected.json` and `slas.yaml`,
    /// creating the folder if needed.
    pub fn write_to(&self, folder: &Path) -> Result<(), Error> {
        let at = |path: &Path| {
            let path = path.to_owned();
            move |source| Error::Write { path, source }
        };
        std::fs::create_dir_all(folder).map_err(at(folder))?;
        for (name, content) in [
            ("script.jmx", self.script.as_slice()),
            ("results.jtl", &self.results),
            ("metrics.csv", &self.metrics),
            ("expected.json", self.expected.as_bytes()),
            ("slas.yaml", self.slas.as_bytes()),
        ] {
            let path = folder.join(name);
            std::fs::write(&path, content).map_err(at(&path))?;
        }
        Ok(())
    }
}
