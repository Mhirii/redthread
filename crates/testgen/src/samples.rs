//! Results written by JMeter itself, from a made-up script. See `samples/README.md`.

/// Modules, an include, fragments, nested controllers and awkward names.
pub const SCRIPT: &[u8] = include_bytes!("../samples/structure.jmx");
/// The file that [`SCRIPT`] includes, under the name it uses.
pub const INCLUDED: (&str, &[u8]) = ("included.jmx", include_bytes!("../samples/included.jmx"));
/// With JMeter's default settings.
pub const RESULTS: &[u8] = include_bytes!("../samples/structure.jtl");
/// The same script, saved as XML.
pub const RESULTS_XML: &[u8] = include_bytes!("../samples/structure-xml.jtl");
/// The same script, with `jmeter.save.saveservice.subresults=false`.
pub const RESULTS_WITHOUT_SUBRESULTS: &[u8] =
    include_bytes!("../samples/structure-no-subresults.jtl");
