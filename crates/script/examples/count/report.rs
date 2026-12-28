//! The report. Everything it writes is a number or a word from this file or from our parser.

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};

use redthread_core::{ElementKind, GroupLoad, Loops, Setting};
use redthread_ingest::jmx::{self, Element, Jmx};
use redthread_ingest::jtl::{self, Column, RowKind, Settings, Summary};
use redthread_ingest::{Error, Limits};
use redthread_script::{Labels, Match, Matcher, Reason, Script, UnmatchedLabel};

/// Types that are JMeter's own or a well-known plugin's. Others can carry a client's name.
const KNOWN: [&str; 81] = [
    "Arguments",
    "AuthManager",
    "BackendListener",
    "BeanShellAssertion",
    "BeanShellListener",
    "BeanShellPostProcessor",
    "BeanShellPreProcessor",
    "BeanShellSampler",
    "BeanShellTimer",
    "BoundaryExtractor",
    "CSVDataSet",
    "CacheManager",
    "ConcurrencyThreadGroup",
    "ConfigTestElement",
    "ConstantThroughputTimer",
    "ConstantTimer",
    "CookieManager",
    "CounterConfig",
    "CriticalSectionController",
    "DNSCacheManager",
    "DebugPostProcessor",
    "DebugSampler",
    "DurationAssertion",
    "ForeachController",
    "GaussianRandomTimer",
    "GenericController",
    "HTTPSamplerProxy",
    "HeaderManager",
    "HtmlExtractor",
    "IfController",
    "IncludeController",
    "InterleaveControl",
    "JDBCDataSource",
    "JDBCSampler",
    "JMESPathAssertion",
    "JMESPathExtractor",
    "JSONPathAssertion",
    "JSONPostProcessor",
    "JSR223Assertion",
    "JSR223Listener",
    "JSR223PostProcessor",
    "JSR223PreProcessor",
    "JSR223Sampler",
    "JSR223Timer",
    "KeystoreConfig",
    "LoopController",
    "ModuleController",
    "OnceOnlyController",
    "ParallelSampler",
    "PoissonRandomTimer",
    "PostThreadGroup",
    "PreciseThroughputTimer",
    "RandomController",
    "RandomOrderController",
    "RandomVariableConfig",
    "RecordingController",
    "RegExUserParameters",
    "RegexExtractor",
    "ResponseAssertion",
    "ResultAction",
    "ResultCollector",
    "RunTime",
    "SetupThreadGroup",
    "SizeAssertion",
    "Summariser",
    "SwitchController",
    "SyncTimer",
    "TestAction",
    "TestFragmentController",
    "TestPlan",
    "ThreadGroup",
    "ThroughputController",
    "TransactionController",
    "UltimateThreadGroup",
    "UniformRandomTimer",
    "UserParameters",
    "VariableThroughputTimer",
    "WhileController",
    "XPath2Extractor",
    "XPathAssertion",
    "XPathExtractor",
];

const MOST_NAMES: usize = 1_000_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Jtl,
    Jmx,
}

struct Source {
    path: PathBuf,
    kind: Kind,
}

/// What the folder holds. The files are numbered in the order of their paths.
#[derive(Default)]
struct Found {
    sources: Vec<Source>,
    zips: u64,
    zips_skipped: u64,
    others: u64,
}

pub fn write(folder: &Path, out: &mut impl Write) -> io::Result<()> {
    let mut found = Found::default();
    collect(folder, &mut found)?;
    let of = |kind| {
        found
            .sources
            .iter()
            .filter(move |source| source.kind == kind)
    };
    writeln!(
        out,
        "{} JTL and {} JMX, some of them in ZIP files: {} ZIP read, {} skipped. {} other files not opened.",
        of(Kind::Jtl).count(),
        of(Kind::Jmx).count(),
        found.zips - found.zips_skipped,
        found.zips_skipped,
        found.others,
    )?;

    let mut plans: Vec<(String, Jmx)> = Vec::new();
    let mut numbers = Vec::new();
    for (number, source) in of(Kind::Jmx).enumerate() {
        let number = number + 1;
        match File::open(&source.path)
            .map_err(Error::from)
            .and_then(|file| jmx::read(file, &Limits::JMX))
        {
            Ok(plan) => {
                let name = source.path.file_name().unwrap_or_default();
                plans.push((name.to_string_lossy().into_owned(), plan));
                numbers.push(number);
            }
            Err(error) => writeln!(out, "\nJMX {number}: refused, {error}")?,
        }
    }
    let mut scripts = Vec::new();
    for ((_, plan), number) in plans.iter().zip(numbers) {
        // An Include Controller can name any of the others.
        match Script::new(plan, &plans) {
            Ok(script) => {
                describe(number, plan, &script, out)?;
                scripts.push((number, script));
            }
            Err(error) => writeln!(out, "\nJMX {number}: refused, {error}")?,
        }
    }
    for (number, source) in of(Kind::Jtl).enumerate() {
        results(number + 1, &source.path, &scripts, out)?;
    }
    Ok(())
}

fn collect(folder: &Path, found: &mut Found) -> io::Result<()> {
    let mut entries = std::fs::read_dir(folder)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(std::fs::DirEntry::path);
    for entry in entries {
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_dir() {
            collect(&path, found)?;
        } else if !kind.is_file() {
            // A link can lead out of the folder.
            found.others += 1;
        } else if is(&path, "zip") {
            found.zips += 1;
            match in_zip(&path) {
                Some(kind) => found.sources.push(Source { path, kind }),
                None => found.zips_skipped += 1,
            }
        } else if let Some(kind) = kind_of(&path) {
            found.sources.push(Source { path, kind });
        } else {
            found.others += 1;
        }
    }
    Ok(())
}

fn is(path: &Path, extension: &str) -> bool {
    path.extension()
        .is_some_and(|own| own.eq_ignore_ascii_case(extension))
}

fn kind_of(path: &Path) -> Option<Kind> {
    // `results.jtl.gz` as well.
    let path = if is(path, "gz") {
        Path::new(path.file_stem().unwrap_or(OsStr::new("")))
    } else {
        path
    };
    if is(path, "jtl") {
        Some(Kind::Jtl)
    } else {
        is(path, "jmx").then_some(Kind::Jmx)
    }
}

/// `None` unless it holds one file only, a JTL or a JMX.
fn in_zip(path: &Path) -> Option<Kind> {
    let archive = zip::ZipArchive::new(BufReader::new(File::open(path).ok()?)).ok()?;
    let mut files = archive
        .file_names()
        .filter_map(Result::ok)
        .filter(|name| !name.ends_with('/') && !name.starts_with("__MACOSX/"));
    let only = files.next()?;
    let single = files.next().is_none();
    // Compressed twice isn't read.
    let only = Path::new(only.as_ref());
    kind_of(only).filter(|_| single && !is(only, "gz"))
}

fn describe(number: usize, plan: &Jmx, script: &Script, out: &mut impl Write) -> io::Result<()> {
    writeln!(out, "\nJMX {number}")?;
    let mut types = BTreeMap::new();
    count_types(&plan.elements, &mut types);
    let other = types.remove("other").unwrap_or_default();
    let types: Vec<String> = types
        .iter()
        .map(|(name, count)| format!("{name} {count}"))
        .collect();
    writeln!(out, "  Types: {}, other {other}", types.join(", "))?;

    let count = |wanted: fn(&ElementKind) -> bool| {
        let of_kind = script.elements.iter().filter(|one| wanted(&one.kind));
        let (on, off): (Vec<_>, Vec<_>) = of_kind.partition(|one| one.enabled);
        format!("{} (+{} off)", on.len(), off.len())
    };
    writeln!(
        out,
        "  Structure: thread groups {}, user actions {}, controllers {}, requests {}",
        count(|kind| *kind == ElementKind::ThreadGroup),
        count(|kind| matches!(kind, ElementKind::Transaction { .. })),
        count(|kind| *kind == ElementKind::Controller),
        count(|kind| *kind == ElementKind::Sampler),
    )?;
    let parents = script.elements.iter().filter(|one| {
        one.enabled
            && matches!(
                one.kind,
                ElementKind::Transaction {
                    parent_sample: true
                }
            )
    });
    let variable = (script.elements.iter()).filter(|one| one.enabled && one.name.contains("${"));
    writeln!(
        out,
        "  User actions with a parent sample: {}. Names with variables: {}. Checks: {}",
        parents.count(),
        variable.count(),
        script.assertions.len(),
    )?;
    load(&script.load, out)?;
    let mut problems = BTreeMap::new();
    for problem in &script.problems {
        *problems
            .entry(format!("{:?}", problem.kind))
            .or_insert(0_u64) += 1;
    }
    writeln!(out, "  Problems: {problems:?}")
}

fn count_types(elements: &[Element], types: &mut BTreeMap<&'static str, u64>) {
    for element in elements {
        let known = KNOWN.iter().find(|name| **name == element.short_class());
        *types.entry(known.copied().unwrap_or("other")).or_default() += 1;
        count_types(&element.children, types);
    }
}

fn load(groups: &[GroupLoad], out: &mut impl Write) -> io::Result<()> {
    fn known<T>(setting: &Setting<T>) -> bool {
        setting.value.is_some() || setting.written.is_empty()
    }
    let shapes: Vec<_> = groups
        .iter()
        .filter_map(|group| group.shape.as_ref())
        .collect();
    let unknown = |all: usize| shapes.len() - all;
    writeln!(
        out,
        "  Load: {} groups with a shape of their own, {} with threads and loops. Not known before the test: threads {}, ramp-up {}, loops {}, duration {}. Endless loops: {}",
        groups.len() - shapes.len(),
        shapes.len(),
        unknown(shapes.iter().filter(|one| known(&one.threads)).count()),
        unknown(shapes.iter().filter(|one| known(&one.ramp_up)).count()),
        unknown(shapes.iter().filter(|one| known(&one.loops)).count()),
        unknown(
            shapes
                .iter()
                .filter(|one| one.duration.as_ref().is_none_or(known))
                .count()
        ),
        shapes
            .iter()
            .filter(|one| one.loops.value == Some(Loops::Forever))
            .count(),
    )
}

/// How the rows of one file match one script.
struct Attempt<'a> {
    number: usize,
    matcher: Matcher,
    script: &'a Script,
    reasons: BTreeMap<Reason, u64>,
    /// Unmatched rows that are transactions.
    transactions: u64,
}

fn results(
    number: usize,
    path: &Path,
    scripts: &[(usize, Script)],
    out: &mut impl Write,
) -> io::Result<()> {
    let megabytes = std::fs::metadata(path)?.len() / 1_000_000;
    writeln!(out, "\nJTL {number}, {megabytes} MB")?;
    let (summary, rows, attempts) = match read(path, scripts, false) {
        Err(error @ Error::TooManyBroken { .. }) => {
            writeln!(out, "  Refused: {error}. Read without them:")?;
            match read(path, scripts, true) {
                Ok(done) => done,
                Err(error) => return writeln!(out, "  Refused: {error}"),
            }
        }
        Err(error) => return writeln!(out, "  Refused: {error}"),
        Ok(done) => done,
    };
    let missing: Vec<&str> = summary
        .missing
        .iter()
        .map(|column| Column::name(*column))
        .collect();
    writeln!(
        out,
        "  {} rows: {} requests, {} transactions, {} that don't say. Nested {}. Broken {}, cut off: {}.",
        summary.rows,
        rows.requests,
        rows.transactions,
        rows.unknown,
        summary.nested,
        summary.broken,
        summary.cut_off,
    )?;
    writeln!(
        out,
        "  {:?}, {:?}, {:?}, {:?}. Timezone guessed: {}. Missing columns: {missing:?}",
        summary.layout, summary.encoding, summary.compression, summary.time, summary.zone_guessed,
    )?;
    writeln!(
        out,
        "  Different labels: {}, threads: {}. Counting stops at {MOST_NAMES}.",
        rows.labels.len(),
        rows.threads.len()
    )?;

    let mut best: Option<(u64, u64, usize)> = None;
    for attempt in attempts {
        let Attempt {
            number,
            matcher,
            script,
            mut reasons,
            transactions,
        } = attempt;
        // Rows held until now have an element, so no reason is added here.
        let labels = matcher.finish(&mut |_, answer| count_reason(answer, &mut reasons));
        let score = (labels.unmatched, labels.guessed, number);
        if best.is_none_or(|best| score < best) {
            best = Some(score);
        }
        matched(number, script, &labels, &reasons, out)?;
        if labels.unmatched > 0 {
            writeln!(out, "    Unmatched transactions: {transactions}")?;
        }
    }
    match best {
        _ if summary.rows == 0 => Ok(()),
        Some((unmatched, _, _)) if unmatched == summary.rows => {
            writeln!(out, "  Fits none of the JMX files.")
        }
        Some((_, _, number)) => writeln!(out, "  Fits JMX {number} best."),
        None => Ok(()),
    }
}

fn matched(
    number: usize,
    script: &Script,
    labels: &Labels,
    reasons: &BTreeMap<Reason, u64>,
    out: &mut impl Write,
) -> io::Result<()> {
    let mut different: BTreeMap<Reason, u64> = BTreeMap::new();
    for one in &labels.unmatched_labels {
        *different.entry(one.reason).or_default() += 1;
    }
    writeln!(
        out,
        "  With JMX {number}: matched {}, guessed {}, unmatched {}. Hidden elements: {} of {}",
        labels.matched,
        labels.guessed,
        labels.unmatched,
        labels.hidden.len(),
        script.elements.len(),
    )?;
    if labels.unmatched > 0 {
        writeln!(
            out,
            "    Unmatched rows: {reasons:?}. Different labels: {different:?}, and {} rows whose label isn't listed",
            labels.unlisted
        )?;
        let mut looks: BTreeMap<Look, (u64, u64)> = BTreeMap::new();
        let names = Names::of(script);
        let unknown = |one: &&UnmatchedLabel| one.reason == Reason::UnknownName;
        for one in labels.unmatched_labels.iter().filter(unknown) {
            let (different, rows) = looks.entry(names.look(&one.label)).or_default();
            *different += 1;
            *rows += one.rows;
        }
        let looks: Vec<String> = looks
            .iter()
            .map(|(look, (different, rows))| format!("{look:?} {different} in {rows} rows"))
            .collect();
        writeln!(
            out,
            "    What unknown names look like: {}",
            looks.join(", ")
        )?;
    }
    Ok(())
}

/// What an unmatched label looks like, to tell a gap in our parser from another script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Look {
    /// A name of the script and a number, as JMeter names redirects and resources.
    NameAndNumber,
    Address,
    /// A name of the script, but for case, spaces and punctuation.
    NameWrittenOtherwise,
    /// A name of the script with something before or after it.
    NameAndMore,
    /// It only starts like a name of the script, up to its first space.
    SameFirstWord,
    NothingAlike,
}

struct Names<'a> {
    exact: HashSet<&'a str>,
    plain: HashSet<String>,
    first_words: HashSet<&'a str>,
}

impl<'a> Names<'a> {
    fn of(script: &'a Script) -> Self {
        let names = || script.elements.iter().map(|one| one.name.as_str());
        Self {
            exact: names().collect(),
            plain: names().map(plain).collect(),
            first_words: names().filter_map(first_word).collect(),
        }
    }

    fn look(&self, label: &str) -> Look {
        let number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
        let mut name = label;
        while let Some((before, after)) = name.rsplit_once('-')
            && number(after)
        {
            name = before;
            if self.exact.contains(name) {
                return Look::NameAndNumber;
            }
        }
        let plain = plain(label);
        // A very short name is in every label.
        let more = |one: &String| one.len() > 3 && plain.contains(one.as_str());
        if label.contains("://") {
            Look::Address
        } else if self.plain.contains(&plain) {
            Look::NameWrittenOtherwise
        } else if self.plain.iter().any(more) {
            Look::NameAndMore
        } else if first_word(label).is_some_and(|word| self.first_words.contains(word)) {
            Look::SameFirstWord
        } else {
            Look::NothingAlike
        }
    }
}

fn plain(name: &str) -> String {
    let letters = name.chars().filter(|one| one.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

fn first_word(name: &str) -> Option<&str> {
    name.split_whitespace().next()
}

/// What the rows of a file hold.
#[derive(Default)]
struct Rows {
    requests: u64,
    transactions: u64,
    unknown: u64,
    labels: HashSet<String>,
    threads: HashSet<String>,
}

fn read<'a>(
    path: &Path,
    scripts: &'a [(usize, Script)],
    accept_broken: bool,
) -> Result<(Summary, Rows, Vec<Attempt<'a>>), Error> {
    let settings = Settings {
        accept_broken,
        ..Settings::default()
    };
    let mut attempts: Vec<Attempt> = scripts
        .iter()
        .map(|(number, script)| Attempt {
            number: *number,
            matcher: Matcher::new(script),
            script,
            reasons: BTreeMap::new(),
            transactions: 0,
        })
        .collect();
    let mut rows = Rows::default();
    let mut number = 0;
    let summary = jtl::read(File::open(path)?, &settings, |row| {
        match row.kind {
            RowKind::Request => rows.requests += 1,
            RowKind::Transaction => rows.transactions += 1,
            RowKind::Unknown => rows.unknown += 1,
        }
        remember(&mut rows.labels, row.label);
        if let Some(thread) = row.thread {
            remember(&mut rows.threads, thread);
        }
        for Attempt {
            matcher,
            reasons,
            transactions,
            ..
        } in &mut attempts
        {
            matcher.row(number, row, &mut |_, answer| {
                // An unmatched row is never held, so this one is meant.
                if matches!(answer, Match::Unmatched(_)) && row.kind == RowKind::Transaction {
                    *transactions += 1;
                }
                count_reason(answer, reasons);
            });
        }
        number += 1;
    })?;
    Ok((summary, rows, attempts))
}

fn remember(names: &mut HashSet<String>, name: &str) {
    if names.len() < MOST_NAMES && !names.contains(name) {
        names.insert(name.to_owned());
    }
}

fn count_reason(answer: Match, reasons: &mut BTreeMap<Reason, u64>) {
    if let Match::Unmatched(reason) = answer {
        *reasons.entry(reason).or_default() += 1;
    }
}
