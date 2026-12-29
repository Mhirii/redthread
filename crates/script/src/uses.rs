//! What each request reads and sets, with everything around it that applies to it.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use redthread_core::{ElementId, ElementKind, ScriptElement, ScriptGap};
use redthread_ingest::jmx::{Element, Property, Value};

use crate::Error;
use crate::answers::Answers;
use crate::structure::{Problem, ProblemKind};
use crate::text::{Gap, Parts, hash};
use crate::variables::Variables;

/// Variables read and set by all the requests together.
const MOST_USES: usize = 1_000_000;
/// Elements looked at while finding what applies to each request.
const MOST_LOOKS: usize = 50_000_000;
/// Bytes of the names and gaps that are kept.
const MOST_TEXT: usize = 200_000_000;

/// What a request or a controller does with variables each time it runs. Those that do nothing
/// have none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    pub element: ElementId,
    /// Before it is sent, in this order.
    pub before: Vec<Set>,
    /// What it sends: the URL, headers and body, and what its own scripts ask for. By name.
    pub reads: Vec<Read>,
    /// Once it has its answer, in this order.
    pub after: Vec<Set>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub variable: String,
    /// Recognised in the code of a script.
    pub guessed: bool,
    /// Otherwise it stands in code, where it can also be a name of the script's own.
    pub certain: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Set {
    pub variable: String,
    pub gives: Gives,
    /// The value comes from the request itself: its answer, or a script that runs with it.
    pub own: bool,
    /// The variables it can be made of. If the request doesn't give it, it only passes them on.
    pub from: Arc<[String]>,
    /// The old value can stay: nothing is found, or this part of a script doesn't run.
    pub keeps: bool,
    /// Recognised in the code of a script.
    pub guessed: bool,
}

/// The names that come with a variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gives {
    Itself,
    /// What an extractor adds: `ids_matchNr`, `ids_g1`, and `ids_1` when it takes all it finds.
    Found {
        groups: bool,
        numbered: bool,
    },
    /// What `${__split()}` adds: `ids_1` and `ids_n`.
    List,
}

impl Set {
    pub fn gives(&self, name: &str) -> bool {
        let Some(rest) = name.strip_prefix(&self.variable) else {
            return false;
        };
        if rest.is_empty() {
            return true;
        }
        let Some(rest) = rest.strip_prefix('_') else {
            return false;
        };
        let digits = |text: &str| text.bytes().all(|one| one.is_ascii_digit());
        let number = |text: &str| !text.is_empty() && digits(text);
        // `ids_g` holds how many there are.
        let group = |text: &str| text.strip_prefix('g').is_some_and(digits);
        match self.gives {
            Gives::Itself => false,
            Gives::List => rest == "n" || number(rest),
            Gives::Found { groups, numbered } => {
                let (first, last) = rest.split_once('_').unwrap_or((rest, "g"));
                matches!(rest, "matchNr" | "ALL")
                    || (groups && group(rest))
                    || (numbered && number(first) && (groups || first == rest) && group(last))
            }
        }
    }
}

/// A variable that has a value without any request: from a CSV file, a counter or the script
/// itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Given {
    /// `None` for the whole script.
    pub group: Option<ElementId>,
    pub variable: String,
}

/// Something that isn't a request or a controller, and works on those around it.
pub(crate) type Attached<'a> = (Option<ElementId>, &'a Element);

#[derive(Default)]
pub(crate) struct Found {
    pub uses: Vec<Use>,
    pub given: Vec<Given>,
    pub gaps: Vec<ScriptGap>,
    pub problems: Vec<Problem>,
}

/// `nodes` are the elements themselves, in the same order as `elements`.
pub(crate) fn uses<'a>(
    elements: &[ScriptElement],
    nodes: &[&'a Element],
    attached: &[Attached<'a>],
    variables: &Variables<'a>,
    answers: &Answers,
) -> Result<Found, Error> {
    let mut reader = Reader {
        variables,
        answers,
        around: HashMap::new(),
        known: HashMap::new(),
        uses: 0,
        looks: 0,
        text: 0,
        found: Found::default(),
    };
    for (on, element) in attached {
        reader.around.entry(*on).or_default().push(element);
    }
    let parents: HashMap<ElementId, Option<ElementId>> =
        elements.iter().map(|one| (one.id, one.parent)).collect();
    let groups: Vec<ElementId> = elements
        .iter()
        .filter(|one| one.enabled && one.kind == ElementKind::ThreadGroup)
        .map(|one| one.id)
        .collect();
    reader.given(attached, &parents)?;
    for (on, element) in attached {
        let part = reader.part(element);
        for gap in &part.parts().gaps {
            match on {
                Some(on) => reader.gap(*on, gap)?,
                // Threads never share variables, so each group needs its own answer.
                None => {
                    for group in &groups {
                        reader.gap(*group, gap)?;
                    }
                }
            }
        }
    }
    let mut path: Vec<Option<ElementId>> = Vec::new();
    for (element, node) in elements.iter().zip(nodes) {
        if !element.enabled {
            continue;
        }
        match element.kind {
            ElementKind::Sampler => {
                path.clear();
                path.push(Some(element.id));
                let mut on = element.parent;
                while let Some(id) = on {
                    path.push(Some(id));
                    on = parents.get(&id).copied().flatten();
                }
                path.push(None);
                reader.look(path.len())?;
                reader.request(element.id, node, &path)?;
            }
            ElementKind::Controller | ElementKind::Transaction { .. } => {
                reader.controller(element.id, node)?;
            }
            ElementKind::ThreadGroup => {}
        }
    }
    Ok(reader.found)
}

/// What an attached element does to the requests around it.
enum Part<'a> {
    Before(Order, Parts),
    After(Order, Parts),
    Headers(Vec<(&'a str, Parts)>, Parts),
    Cookies(Parts),
    Logins(Parts),
    /// By property, and the arguments under an empty name.
    Defaults(Vec<(&'a str, Parts)>, Parts),
    Other(Parts),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Order {
    Processor,
    Timer,
    Assertion,
    Listener,
}

impl Part<'_> {
    /// Everything in it.
    fn parts(&self) -> &Parts {
        match self {
            Self::Before(_, parts)
            | Self::After(_, parts)
            | Self::Headers(_, parts)
            | Self::Cookies(parts)
            | Self::Logins(parts)
            | Self::Defaults(_, parts)
            | Self::Other(parts) => parts,
        }
    }
}

struct Reader<'a, 'v> {
    variables: &'v Variables<'a>,
    answers: &'v Answers,
    around: HashMap<Option<ElementId>, Vec<&'a Element>>,
    /// A module can put the same element in many places.
    known: HashMap<*const Element, Rc<Part<'a>>>,
    uses: usize,
    looks: usize,
    text: usize,
    found: Found,
}

impl<'a> Reader<'a, '_> {
    fn look(&mut self, count: usize) -> Result<(), Error> {
        self.looks += count;
        if self.looks > MOST_LOOKS {
            return Err(Error::TooLarge);
        }
        Ok(())
    }

    fn room(&mut self, uses: usize, text: usize) -> Result<(), Error> {
        self.uses += uses;
        self.text += text;
        if self.uses > MOST_USES || self.text > MOST_TEXT {
            return Err(Error::TooLarge);
        }
        Ok(())
    }

    fn keep(&mut self, one: Use) -> Result<(), Error> {
        let sets = || one.before.iter().chain(&one.after);
        let count = one.reads.len() + sets().count();
        let read: usize = one.reads.iter().map(|read| read.variable.len()).sum();
        let set: usize = sets().map(|set| set.variable.len()).sum();
        self.room(count, read + set)?;
        if count > 0 {
            self.found.uses.push(one);
        }
        Ok(())
    }

    fn gap(&mut self, element: ElementId, gap: &Gap) -> Result<(), Error> {
        let (content_hash, excerpt) = match gap {
            Gap::Code { hash, excerpt } => (hash.clone(), excerpt.clone()),
            // Two files can share a name, so an answer about one is never used for another.
            Gap::File(name) => (hash(&format!("{:x} {name}", element.0)), String::new()),
            Gap::Name => {
                self.room(1, 0)?;
                self.found.problems.push(Problem {
                    element,
                    kind: ProblemKind::UnknownVariable,
                    file: None,
                });
                return Ok(());
            }
        };
        self.room(1, content_hash.len() + excerpt.len())?;
        self.found.gaps.push(ScriptGap {
            element,
            content_hash,
            excerpt,
        });
        Ok(())
    }

    fn given(
        &mut self,
        attached: &[Attached<'a>],
        parents: &HashMap<ElementId, Option<ElementId>>,
    ) -> Result<(), Error> {
        let mut seen = HashSet::new();
        let mut names: Vec<&str> = self.variables.names().collect();
        // The map has no order of its own.
        names.sort_unstable();
        let mut names: Vec<(Option<ElementId>, &str)> =
            names.into_iter().map(|name| (None, name)).collect();
        for (on, element) in attached {
            let property = match element.short_class() {
                "CSVDataSet" => "variableNames",
                "CounterConfig" => "CounterConfig.name",
                "RandomVariableConfig" => "variableName",
                _ => continue,
            };
            let mut group = *on;
            while let Some(parent) = group.and_then(|id| parents.get(&id).copied().flatten()) {
                self.look(1)?;
                group = Some(parent);
            }
            for name in element.text(property).unwrap_or_default().split(',') {
                names.push((group, name.trim()));
            }
        }
        for (group, name) in names {
            if !name.is_empty() && seen.insert((group, name)) {
                self.room(1, name.len())?;
                self.found.given.push(Given {
                    group,
                    variable: name.to_owned(),
                });
            }
        }
        Ok(())
    }

    fn part(&mut self, element: &'a Element) -> Rc<Part<'a>> {
        let key = std::ptr::from_ref(element);
        if let Some(part) = self.known.get(&key) {
            return Rc::clone(part);
        }
        let part = Rc::new(part(element, self.variables, self.answers));
        self.known.insert(key, Rc::clone(&part));
        part
    }

    fn controller(&mut self, id: ElementId, element: &'a Element) -> Result<(), Error> {
        if element.short_class() == "ModuleController" {
            return Ok(());
        }
        let mut parts = texts(element, self.answers);
        if element.short_class() == "ForeachController" {
            match for_each(element, self.variables) {
                Some(set) => parts.sets.push(set),
                None => parts.gaps.push(Gap::Name),
            }
        }
        for gap in &parts.gaps {
            self.gap(id, gap)?;
        }
        self.keep(Use {
            element: id,
            before: parts.sets,
            reads: Vec::new(),
            after: Vec::new(),
        })
    }

    /// `path` goes from the request up to the test plan.
    fn request(
        &mut self,
        id: ElementId,
        element: &'a Element,
        path: &[Option<ElementId>],
    ) -> Result<(), Error> {
        let mut around: Vec<Vec<Rc<Part<'a>>>> = Vec::with_capacity(path.len());
        for on in path {
            let elements = self.around.get(on).cloned().unwrap_or_default();
            self.look(elements.len())?;
            around.push(elements.into_iter().map(|one| self.part(one)).collect());
        }
        let own = texts(element, self.answers);
        for gap in &own.gaps {
            self.gap(id, gap)?;
        }
        let mut sent = Parts::default();
        sent.add(&own);
        if element.short_class().starts_with("HTTP") {
            settings(element, &around, &mut sent);
        }
        let mut before = Vec::new();
        let mut after = Vec::new();
        for part in around.iter().rev().flatten() {
            match &**part {
                Part::Before(order, parts) => {
                    before.extend(parts.sets.iter().map(|set| (*order, set.clone())));
                    sent.add_reads(parts);
                }
                Part::After(order, parts) => {
                    after.extend(parts.sets.iter().map(|set| (*order, set.clone())));
                }
                _ => {}
            }
        }
        let in_order = |mut sets: Vec<(Order, Set)>| -> Vec<Set> {
            sets.sort_by_key(|(order, _)| *order);
            sets.into_iter().map(|(_, set)| set).collect()
        };
        let mut before = in_order(before);
        let mut after = in_order(after);
        before.append(&mut sent.sets);
        let code = script(element, self.answers);
        for gap in &code.gaps {
            self.gap(id, gap)?;
        }
        sent.add_reads(&code);
        after.splice(0..0, code.sets);
        self.keep(Use {
            element: id,
            before,
            reads: sent.into_reads(),
            after,
        })
    }
}

/// Adds what the managers and defaults around an HTTP request put in it. `around` starts with
/// the request's own.
fn settings(element: &Element, around: &[Vec<Rc<Part<'_>>>], sent: &mut Parts) {
    // The closest header with a name wins, and so does the closest default.
    let mut headers: HashSet<String> = HashSet::new();
    let mut filled: HashSet<&str> = HashSet::new();
    for part in around.iter().flatten() {
        match &**part {
            Part::Headers(list, _) => {
                let mut own = Vec::new();
                for (name, parts) in list {
                    let name = name.trim().to_lowercase();
                    if !headers.contains(&name) {
                        sent.add(parts);
                        own.push(name);
                    }
                }
                headers.extend(own);
            }
            Part::Defaults(list, _) => {
                for (name, parts) in list {
                    let empty = element.text(name).is_none_or(str::is_empty);
                    // Arguments don't replace each other.
                    if name.is_empty() || (empty && filled.insert(name)) {
                        sent.add(parts);
                    }
                }
            }
            _ => {}
        }
    }
    // Of these there is only one, and JMeter ends up with the outermost.
    let last = |wanted: fn(&Part<'_>) -> bool| {
        let level = around
            .iter()
            .rev()
            .find_map(|level| level.iter().rev().find(|part| wanted(part)));
        level.map(|part| part.parts())
    };
    let cookies = last(|part| matches!(part, Part::Cookies(_)));
    let logins = last(|part| matches!(part, Part::Logins(_)));
    for parts in cookies.into_iter().chain(logins) {
        sent.add(parts);
    }
}

fn part<'a>(element: &'a Element, variables: &Variables<'a>, answers: &Answers) -> Part<'a> {
    let class = element.short_class();
    let mut parts = texts(element, answers);
    match class {
        "HeaderManager" => {
            let one = |header: &'a Property| {
                let name = header.value.text("Header.name").unwrap_or_default();
                (name, texts_in(class, std::slice::from_ref(header)))
            };
            let list = list(element, "HeaderManager.headers");
            return Part::Headers(list.iter().map(one).collect(), parts);
        }
        "CookieManager" => return Part::Cookies(parts),
        "AuthManager" => return Part::Logins(parts),
        "ConfigTestElement" => return Part::Defaults(defaults(element), parts),
        _ => {}
    }
    if let Some(sets) = extractor(element, variables) {
        parts.forget_reads();
        for set in sets {
            match set {
                Some(set) => parts.sets.push(set),
                None => parts.gaps.push(Gap::Name),
            }
        }
        return Part::After(Order::Processor, parts);
    }
    if class == "UserParameters" {
        parts.sets.extend(user_parameters(element));
        parts.forget_reads();
        return Part::Before(Order::Processor, parts);
    }
    if !is_script(class) {
        // What a timer or an assertion reads isn't sent.
        parts.forget_reads();
    }
    parts.add(&script(element, answers));
    if class.contains("PreProcessor") || class.contains("Timer") {
        for set in &mut parts.sets {
            set.own = false;
        }
        let order = if class.contains("Timer") {
            Order::Timer
        } else {
            Order::Processor
        };
        Part::Before(order, parts)
    } else if class.contains("PostProcessor") {
        Part::After(Order::Processor, parts)
    } else if class.contains("Assertion") {
        Part::After(Order::Assertion, parts)
    } else if class.contains("Listener") {
        Part::After(Order::Listener, parts)
    } else {
        Part::Other(parts)
    }
}

/// Everything except the names and comments, and the code of scripts, which isn't only a text.
fn texts(element: &Element, answers: &Answers) -> Parts {
    let mut parts = texts_in(element.short_class(), &element.properties);
    // Functions are filled in before there is an answer.
    parts.settle(answers, false);
    parts
}

fn texts_in(class: &str, properties: &[Property]) -> Parts {
    fn follow(class: &str, properties: &[Property], parts: &mut Parts) {
        for property in properties {
            let last = property.name.rsplit('.').next().unwrap_or_default();
            if last == "comments" || property.name == "TestElement.name" || is_code(class, last) {
                continue;
            }
            match &property.value {
                Value::Text(text) => parts.text(text),
                value => follow(class, value.properties(), parts),
            }
        }
    }
    let mut parts = Parts::default();
    follow(class, properties, &mut parts);
    parts
}

fn is_script(class: &str) -> bool {
    ["JSR223", "BeanShell", "BSF"]
        .iter()
        .any(|kind| class.starts_with(kind))
}

/// `BeanShell` and BSF call their script `query`. Elsewhere that is SQL or the like. Plugins such
/// as `WebDriver` have a `script` too.
fn is_code(class: &str, last: &str) -> bool {
    let old = || class.starts_with("BeanShell") || class.starts_with("BSF");
    last == "script" || (last == "query" && old())
}

fn script(element: &Element, answers: &Answers) -> Parts {
    let class = element.short_class();
    let named = |wanted: &dyn Fn(&str) -> bool| {
        let fits =
            |property: &&Property| wanted(property.name.rsplit('.').next().unwrap_or_default());
        let text = element.properties.iter().find(fits)?.value.as_text()?;
        (!text.trim().is_empty()).then_some(text)
    };
    // With both, JMeter runs the file.
    if is_script(class)
        && let Some(file) = named(&|last| last == "filename")
    {
        let mut parts = Parts::default();
        parts.gaps.push(Gap::File(file.to_owned()));
        return parts;
    }
    let language = named(&|last| matches!(last, "scriptLanguage" | "language")).unwrap_or_default();
    named(&|last| is_code(class, last))
        .map(|code| {
            let mut parts = Parts::of_code(code, language);
            parts.settle(answers, true);
            parts
        })
        .unwrap_or_default()
}

fn list<'a>(element: &'a Element, name: &str) -> &'a [Property] {
    element.property(name).map_or(&[], Value::properties)
}

/// HTTP Request Defaults. The other defaults share the class, but not the names.
fn defaults<'a>(element: &'a Element) -> Vec<(&'a str, Parts)> {
    let http = |property: &&Property| {
        let name = property.name.get(..12).unwrap_or_default();
        name.eq_ignore_ascii_case("HTTPSampler.")
    };
    let one = |property: &'a Property| {
        let name = match property.value {
            Value::Text(_) => property.name.as_str(),
            _ => "",
        };
        (name, texts_in("", std::slice::from_ref(property)))
    };
    let filled = |property: &&Property| property.value.as_text() != Some("");
    element
        .properties
        .iter()
        .filter(http)
        .filter(filled)
        .map(one)
        .collect()
}

fn set(variable: String, gives: Gives, own: bool, from: Vec<String>, keeps: bool) -> Set {
    Set {
        variable,
        gives,
        own,
        from: from.into(),
        keeps,
        guessed: false,
    }
}

/// The variables an extractor fills, or `None` when it isn't one. A name that only the test knew
/// is `None` too.
fn extractor(element: &Element, variables: &Variables<'_>) -> Option<Vec<Option<Set>>> {
    let (prefix, name, number) = match element.short_class() {
        "RegexExtractor" => ("RegexExtractor", "refname", "match_number"),
        "BoundaryExtractor" => ("BoundaryExtractor", "refname", "match_number"),
        "HtmlExtractor" => ("HtmlExtractor", "refname", "match_number"),
        "XPathExtractor" => ("XPathExtractor", "refname", "matchNumber"),
        "XPath2Extractor" => ("XPathExtractor2", "refname", "matchNumber"),
        "JMESPathExtractor" => ("JMESExtractor", "referenceName", "matchNumber"),
        "JSONPostProcessor" => ("JSONPostProcessor", "referenceNames", "match_numbers"),
        _ => return None,
    };
    let text = |name: &str| {
        element
            .text(&format!("{prefix}.{name}"))
            .unwrap_or_default()
    };
    let is_json = prefix == "JSONPostProcessor";
    let several = |text: &str| -> Vec<String> {
        let parts = text.split(';').map(|one| one.trim().to_owned());
        if is_json {
            parts.collect()
        } else {
            vec![text.trim().to_owned()]
        }
    };
    // The others empty the variable.
    let keeps = matches!(
        prefix,
        "RegexExtractor" | "BoundaryExtractor" | "HtmlExtractor"
    ) && text("default").is_empty()
        && text("default_empty_value") != "true";
    // It can look in a variable and not in the answer.
    let from = (element.text("Sample.scope") == Some("variable")).then(|| {
        element
            .text("Scope.variable")
            .unwrap_or_default()
            .to_owned()
    });
    let numbers = several(text(number));
    let one = |(at, name): (usize, String)| {
        let number = numbers.get(at).map(String::as_str).unwrap_or_default();
        let gives = Gives::Found {
            groups: prefix == "RegexExtractor",
            // Written as a variable, it could be anything. Without one, only XPath takes all.
            numbered: if number.is_empty() {
                prefix.starts_with("XPath")
            } else {
                !number.parse::<i64>().is_ok_and(|number| number >= 0)
            },
        };
        let from: Vec<String> = from.iter().cloned().collect();
        let name = variables.resolve(&name)?;
        Some(set(name, gives, from.is_empty(), from, keeps))
    };
    let names = several(text(name));
    let named = names.into_iter().enumerate();
    let named = named.filter(|(_, name)| !name.is_empty());
    Some(named.map(one).collect())
}

/// One column of values for each name, one row for each thread.
fn user_parameters(element: &Element) -> Vec<Set> {
    let rows = list(element, "UserParameters.thread_values");
    // Only for the first request of the iteration, so later ones see what came after it.
    let keeps = element.text("UserParameters.per_iteration") == Some("true");
    let one = |(at, name): (usize, &Property)| {
        let name = name.value.as_text()?.trim();
        let mut values = Parts::default();
        for row in rows {
            if let Some(value) = row.value.properties().get(at) {
                values.text(value.value.as_text().unwrap_or_default());
            }
        }
        let from = values.names().to_vec();
        (!name.is_empty()).then(|| set(name.to_owned(), Gives::Itself, false, from, keeps))
    };
    list(element, "UserParameters.names")
        .iter()
        .enumerate()
        .filter_map(one)
        .collect()
}

/// It takes each of `ids_1`, `ids_2` and so on, and gives it to the requests inside as `id`.
fn for_each(element: &Element, variables: &Variables<'_>) -> Option<Set> {
    let name = |property| {
        let name = variables.resolve(element.text(property)?.trim())?;
        (!name.is_empty()).then_some(name)
    };
    let separator = match element.text("ForeachController.useSeparator") {
        Some("false") => "",
        _ => "_",
    };
    let list = name("ForeachController.inputVal")?;
    let one = name("ForeachController.returnVal")?;
    let from = vec![format!("{list}{separator}1")];
    Some(set(one, Gives::Itself, false, from, false))
}
