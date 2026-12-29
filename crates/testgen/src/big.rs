//! A JTL of any size, for timing the parser and watching its memory.

use std::io::{BufWriter, Write};

use jiff::SignedDuration;

use crate::output::{self, JTL_HEADER};
use crate::{Error, RUN_LENGTH, Scenario, Twist, simulated};

/// Writes the login cascade's rows over and over, each repeat one run later than the one
/// before, until the first whole line at or past `bytes`. Memory doesn't grow with `bytes`.
pub fn write_big(seed: u64, bytes: u64, out: &mut impl Write) -> Result<(), Error> {
    let simulated = simulated(Scenario::LoginCascade, seed, Twist::default())?;
    // Only the time differs between repeats, so the rest of each line is built once.
    let mut lines = Vec::with_capacity(simulated.run.rows.len());
    for row in &simulated.run.rows {
        let values = output::values(&simulated.groups, &simulated.run, simulated.end, row, None);
        let mut writer = csv::Writer::from_writer(Vec::new());
        writer.write_record(&values[1..])?;
        lines.push((row.start, output::bytes(writer)?));
    }

    let mut out = BufWriter::new(out);
    let header = format!("{}\n", JTL_HEADER.join(","));
    out.write_all(header.as_bytes())?;
    let mut written = header.len() as u64;
    let mut shift = SignedDuration::ZERO;
    let mut time = Vec::new();
    while written < bytes && !lines.is_empty() {
        for (start, rest) in &lines {
            if written >= bytes {
                break;
            }
            time.clear();
            write!(time, "{},", start.checked_add(shift)?.as_millisecond())?;
            out.write_all(&time)?;
            out.write_all(rest)?;
            written += (time.len() + rest.len()) as u64;
        }
        shift += RUN_LENGTH;
    }
    out.flush()?;
    Ok(())
}
