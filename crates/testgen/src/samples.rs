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

/// Every kind of extractor, scope and controller that decides which request needs which. Each
/// request's name ends with its iteration, which JMeter fills in.
pub const DEPENDENCIES_SCRIPT: &[u8] = include_bytes!("../samples/dependencies.jmx");
/// 12 loops with JMeter's default settings. A request fails when a value it reads wasn't found.
pub const DEPENDENCIES_RESULTS: &[u8] = include_bytes!("../samples/dependencies.jtl");

/// `to` reads a variable that `from` gives a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Needs {
    pub from: &'static str,
    pub to: &'static str,
    pub variable: &'static str,
    /// The code of a script stands between the two.
    pub guessed: bool,
}

const fn needs(from: &'static str, to: &'static str, variable: &'static str) -> Needs {
    Needs {
        from,
        to,
        variable,
        guessed: false,
    }
}

const fn guess(from: &'static str, to: &'static str, variable: &'static str) -> Needs {
    Needs {
        guessed: true,
        ..needs(from, to, variable)
    }
}

/// All the dependencies in [`DEPENDENCIES_SCRIPT`], written by hand. Requests are named without
/// their iteration.
pub const DEPENDENCIES: &[Needs] = &[
    needs("Get JSON", "Read regex", "regexDefault"),
    needs("Get JSON", "Read regex", "regexEmpty"),
    needs("Get JSON", "Read regex keeps", "regexKeeps"),
    needs("Get JSON", "Read json", "jsonDefault"),
    needs("Get JSON", "Read json", "jsonSecond"),
    needs("Get JSON", "Read json none", "jsonNone"),
    needs("Get JSON", "Read boundary", "boundaryDefault"),
    needs("Get JSON", "Read boundary", "boundaryEmpty"),
    needs("Get JSON", "Read boundary keeps", "boundaryKeeps"),
    needs("Get JSON", "Read jmes", "jmesDefault"),
    needs("Get JSON", "Read jmes", "jmesNone"),
    needs("Get page", "Read css", "cssDefault"),
    needs("Get page", "Read css", "cssEmpty"),
    needs("Get page", "Read css keeps", "cssKeeps"),
    needs("Get page", "Read xpath", "xpathDefault"),
    needs("Get page", "Read xpath", "xpathNone"),
    needs("Get page", "Read xpath2", "xpath2Default"),
    needs("Get page", "Read xpath2", "xpath2None"),
    // The request that logs in is in a fragment, and a module runs it.
    needs("Log in", "Read header", "token"),
    needs("Log in", "Read body", "token"),
    needs("Log in", "Read cookie", "token"),
    needs("Log in", "Read defaults", "token"),
    // One extractor for two requests. The second one always replaces what the first one found.
    needs("Shared second", "Read shared", "shared"),
    // Here the second one finds nothing and leaves it.
    needs("Kept first", "Read kept", "kept"),
    needs("Kept nothing", "Read kept", "kept"),
    // Passed on by the reader's own script, and by a request that is a script.
    guess("Log in", "Read pre", "fromPre"),
    guess("Log in", "Read pre", "token"),
    guess("Log in", "Make fromScript", "token"),
    guess("Log in", "Read script", "fromScript"),
    guess("Make fromScript", "Read script", "fromScript"),
    // Set after it is read, but a loop runs both again.
    needs("Set in loop", "Read in loop", "inLoop"),
    // The loop goes through the list `ids` and calls each one `id`.
    needs("Get list", "Read each", "id"),
    needs("Get list", "Read first id", "ids_1"),
    // The second one is in an If, so the first one can still count.
    needs("Set choice", "Read choice", "choice"),
    needs("Set choice again", "Read choice", "choice"),
    needs("Log in", "Read any 1", "token"),
    needs("Log in", "Read any 2", "token"),
    needs("Log in", "Read any 3", "token"),
    needs("Log in once", "Read once", "onceToken"),
    needs("Log in once", "Read once again", "onceToken"),
    needs("Log in once per loop", "Read loop once", "loopToken"),
    needs("Get ticket", "Read ticket", "ticket"),
];

/// Requests in [`DEPENDENCIES_SCRIPT`] that read a variable nothing before them sets: one is set
/// too late, the other in another thread group.
pub const WITHOUT_SOURCE: &[(&str, &str)] = &[("Read later", "later"), ("Read elsewhere", "token")];
