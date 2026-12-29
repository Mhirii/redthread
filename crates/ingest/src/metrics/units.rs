//! Values with their unit, as Grafana and Dynatrace write them: `12.3%`, `1.20 GiB`, `947MiB`.

const MIB: f64 = 1024.0 * 1024.0;
/// Longer ones are words and no unit.
const LONGEST: usize = 12;

/// A value, and what it was turned into. Without a unit, or with one that only counts thousands,
/// that is nothing.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Value {
    pub number: f64,
    pub unit: Option<String>,
}

pub(super) fn value(text: &str, delimiter: u8) -> Option<Value> {
    let text = text.trim();
    if let Some(number) = number(text, delimiter) {
        return Some(Value { number, unit: None });
    }
    one(text, delimiter).or_else(|| time(text, delimiter))
}

/// A time in several units: `1 min 11.1 s`.
fn time(text: &str, delimiter: u8) -> Option<Value> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut millis = 0.0;
    for pair in words.chunks(2) {
        let [number_of, unit] = pair else {
            return None;
        };
        let (factor, Some("ms")) = turned(unit) else {
            return None;
        };
        millis += number(number_of, delimiter)? * factor;
    }
    (!words.is_empty()).then(|| Value {
        number: millis,
        unit: Some("ms".to_owned()),
    })
}

/// A number with one unit.
fn one(text: &str, delimiter: u8) -> Option<Value> {
    let is_part = |character: char| matches!(character, '0'..='9' | '+' | '-' | '.' | ',');
    let end = text.find(|character| !is_part(character))?;
    let number = number(&text[..end], delimiter)?;
    // Counts have their thousands before the unit: `1.20K req/s`.
    let (thousands, unit) = match text[end..].trim_start().split_once(' ') {
        Some(("K", unit)) => (1e3, unit),
        Some(("M", unit)) => (1e6, unit),
        Some(("B", unit)) => (1e9, unit),
        Some(("T", unit)) => (1e12, unit),
        _ => (1.0, text[end..].trim_start()),
    };
    // Such as `5xx`, a class of answers.
    let is_class = unit == "xx";
    let is_odd = |character: char| character.is_whitespace() || character.is_ascii_digit();
    if is_class || unit.starts_with(':') || unit.contains(is_odd) || unit.chars().count() > LONGEST
    {
        return None;
    }
    let (factor, unit) = turned(unit);
    Some(Value {
        number: number * thousands * factor,
        unit: unit.map(str::to_owned),
    })
}

/// With a decimal comma too, where the comma doesn't separate the fields. Where it does, one in a
/// number is there for its thousands: `"1,016MiB"`.
fn number(text: &str, delimiter: u8) -> Option<f64> {
    let number: f64 = if delimiter != b',' && text.contains(',') && !text.contains('.') {
        text.replacen(',', ".", 1).parse().ok()?
    } else if text.contains(',') {
        let mut groups = text.split(',').skip(1);
        if !groups.all(|group| {
            group
                .split('.')
                .next()
                .is_some_and(|whole| whole.len() == 3)
        }) {
            return None;
        }
        text.replace(',', "").parse().ok()?
    } else {
        text.parse().ok()?
    };
    number.is_finite().then_some(number)
}

/// What a value is multiplied with, so that a whole curve has the same unit.
fn turned(unit: &str) -> (f64, Option<&str>) {
    let thousands = match unit {
        "K" | "k" => 1e3,
        "Mil" | "M" => 1e6,
        "Bil" | "G" => 1e9,
        "Tri" => 1e12,
        _ => 0.0,
    };
    if thousands > 0.0 {
        return (thousands, None);
    }
    let millis = match unit {
        "ns" => 1e-6,
        "µs" | "μs" => 1e-3,
        "ms" => 1.0,
        "s" => 1e3,
        "min" | "mins" => 60e3,
        "hour" | "hours" => 3_600e3,
        "day" | "days" => 86_400e3,
        _ => 0.0,
    };
    if millis > 0.0 {
        return (millis, Some("ms"));
    }
    match unit {
        "Cores" => return (1.0, Some(unit)),
        "mCores" => return (1e-3, Some("Cores")),
        _ => {}
    }
    let (size, turned) = match unit.strip_suffix("/s") {
        Some(size) => (size, "MiB/s"),
        None => (unit, "MiB"),
    };
    let bytes = match size {
        "B" => 1.0,
        "KiB" => 1024.0,
        "MiB" => MIB,
        "GiB" => MIB * 1024.0,
        "TiB" => MIB * MIB,
        "kB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        _ => return (1.0, Some(unit)),
    };
    (bytes / MIB, Some(turned))
}

/// The unit of one curve. The first value that has one decides.
#[derive(Default)]
pub(super) struct Unit(Option<String>);

impl Unit {
    /// Nothing when the value has another unit, or none. 0 is the same in each.
    pub(super) fn take(&mut self, value: Value) -> Option<f64> {
        if self.0.is_none() {
            self.0 = value.unit;
            return Some(value.number);
        }
        (self.0 == value.unit || value.unit.is_none() && value.number == 0.0)
            .then_some(value.number)
    }

    /// Behind the name of its curve.
    pub(super) fn name(&self, curve: String) -> String {
        match &self.0 {
            Some(unit) if !curve.ends_with(&format!("({unit})")) => format!("{curve} ({unit})"),
            _ => curve,
        }
    }
}
