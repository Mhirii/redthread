//! How much load a run showed that the application takes, in the words of its page.

use redthread_core::{Broke, Capacity, HeldLoad, HowItBroke, WhyUnknown};

use crate::facts::ReportRun;
use crate::names::Names;
use crate::numbers::{count, per_second};
use crate::words::{Words, fill};
use crate::{About, Sentence};

/// `None` for an older result.
pub(crate) fn capacity(run: &ReportRun, words: &Words) -> Option<Sentence> {
    let unknown = Capacity::Unknown {
        why: WhyUnknown::LoadGenerator,
    };
    let found = run.result.capacity.as_ref()?;
    let found = if run.load_generator_decides {
        &unknown
    } else {
        found
    };
    let writer = Writer {
        names: Names::of(&run.result),
        words,
    };
    let about = About::kind("capacity").with(run.id);
    Some(Sentence::measured(about, writer.says(found).join(" ")))
}

struct Writer<'a> {
    names: Names<'a>,
    words: &'a Words,
}

impl Writer<'_> {
    fn says(&self, capacity: &Capacity) -> Vec<String> {
        let lines = &self.words.results.capacity;
        let with_load = |line: &str, load: &HeldLoad| {
            let mut says = vec![fill(line, &[("load", &self.load(load))])];
            let missing = load.unchecked.to_string();
            if load.unchecked > 0 {
                let line = lines.unchecked.of(load.unchecked);
                says.push(fill(line, &[("count", &missing)]));
            }
            says
        };
        let broke = |line: &str, broke: &Broke| {
            let (users, what) = (self.users(broke.users), self.what(broke));
            fill(line, &[("users", &users), ("what", &what)])
        };
        let again =
            |users: &Option<u64>| users.map(|it| fill(&lines.again, &[("users", &self.users(it))]));
        match capacity {
            Capacity::UpTo {
                kept,
                broke: above,
                kept_again,
            } => {
                let mut says = with_load(&lines.up_to, kept);
                says.push(broke(&lines.broke, above));
                says.extend(again(kept_again));
                says
            }
            Capacity::AtLeast { kept, is_highest } => {
                let line = if *is_highest {
                    &lines.highest
                } else {
                    &lines.judged
                };
                with_load(line, kept)
            }
            Capacity::NotAt {
                broke: at,
                is_lowest,
                kept_again,
            } => {
                let mut says = vec![broke(&lines.not_at, at)];
                says.extend(is_lowest.then(|| lines.lowest.clone()));
                says.extend(again(kept_again));
                says
            }
            Capacity::WithoutLimits { highest } => {
                vec![fill(&lines.no_limits, &[("load", &self.load(highest))])]
            }
            Capacity::Unknown { why } => {
                let why = match why {
                    WhyUnknown::NoLevel => &lines.why.no_level,
                    WhyUnknown::NoUsers => &lines.why.no_users,
                    WhyUnknown::NoScript => &lines.why.no_script,
                    WhyUnknown::TooFewSamples => &lines.why.too_few_samples,
                    WhyUnknown::LoadGenerator => &lines.why.load_generator,
                };
                vec![fill(&lines.unknown, &[("why", why)])]
            }
        }
    }

    fn users(&self, users: u64) -> String {
        let line = &self.words.results.capacity.users;
        let line = line.of(usize::try_from(users).unwrap_or(usize::MAX));
        fill(line, &[("count", &count(users))])
    }

    fn load(&self, load: &HeldLoad) -> String {
        let users = self.users(load.users);
        let Some(throughput) = load.throughput else {
            return users;
        };
        let values = [("users", users), ("rate", per_second(throughput))];
        let values = values.each_ref().map(|(name, it)| (*name, it.as_str()));
        fill(&self.words.results.capacity.load, &values)
    }

    fn what(&self, broke: &Broke) -> String {
        let says = &self.words.results.says;
        let within = &self.words.report.written.results.within;
        let names = broke.of.iter();
        let names: Vec<String> = names
            .filter_map(|of| self.names.clear(of, within))
            .collect();
        let listed = match names.as_slice() {
            [] => String::new(),
            [one] => one.clone(),
            [first, second] => fill(&says.two, &[("first", first), ("second", second)]),
            [first, others @ ..] => {
                let others = others.len().to_string();
                fill(&says.more, &[("first", first), ("count", &others)])
            }
        };
        let what = &self.words.results.capacity.what;
        let what = match broke.how {
            HowItBroke::OverLimit => &what.over_limit,
            HowItBroke::UntilTheEnd => &what.until_the_end,
            HowItBroke::Drift => &what.drift,
        };
        fill(what.of(names.len()), &[("names", &listed)])
    }
}
