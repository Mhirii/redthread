//! The elements of a script and where each one runs, with modules and includes followed.

use std::collections::HashMap;

use redthread_core::{Assertion, ElementId, ElementKind, GroupLoad, ScriptElement, ScriptGap};
use redthread_ingest::jmx::{Element, Jmx, Property, Value};
use sha2::{Digest, Sha256};

use crate::Error;
use crate::answers::Answers;
use crate::assertions::{check, is_assertion, results};
use crate::flow::{Flow, flow};
use crate::load::{load, may_differ};
use crate::uses::{Attached, Found, Given, Use, uses};
use crate::variables::Variables;

/// Modules that run modules can multiply a small file without end.
const MOST_ELEMENTS: usize = 1_000_000;
/// Elements visited, whether they are kept or not, and their properties.
const MOST_VISITS: usize = 20_000_000;
/// Bytes of the names and texts that are kept.
const MOST_TEXT: usize = 200_000_000;
/// Each level takes room on the stack.
const MOST_LEVELS: usize = 200;
/// Names compared while looking for what modules point to.
const MOST_COMPARISONS: usize = 100_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    /// In the order of the script, each one after its parent. What a module or include runs is
    /// under it, so an element that runs in two places is there twice.
    pub elements: Vec<ScriptElement>,
    /// One for each enabled thread group.
    pub load: Vec<GroupLoad>,
    /// The thread groups whose users or times are the default of a property. The command line may
    /// have given others.
    pub load_may_differ: Vec<ElementId>,
    /// JMeter starts each thread group when the one before it has ended.
    pub one_group_at_a_time: bool,
    /// The enabled ones. What a module or include runs brings its own, once per place.
    pub assertions: Vec<Assertion>,
    /// What each request does with variables, in the order of the script.
    pub uses: Vec<Use>,
    pub given: Vec<Given>,
    /// The scripts that couldn't be fully understood.
    pub gaps: Vec<ScriptGap>,
    pub problems: Vec<Problem>,
    /// How each element runs what is in it, in the order of `elements`.
    pub(crate) flows: Vec<Flow>,
}

impl Script {
    /// Whether one is anywhere inside the other.
    pub fn is_inside(&self, one: ElementId, around: ElementId) -> bool {
        let parent = |id: ElementId| {
            let element = self.elements.iter().find(|element| element.id == id);
            element.and_then(|element| element.parent)
        };
        std::iter::successors(parent(one), |id| parent(*id)).any(|id| id == around)
    }

    /// Whether JMeter writes rows for the element at this position when it runs. It never does for
    /// a Flow Control Action.
    pub fn has_rows(&self, at: usize) -> bool {
        let is_action = |one: &ScriptElement| {
            matches!(
                one.kind,
                ElementKind::Transaction { .. } | ElementKind::Sampler
            )
        };
        self.elements.get(at).is_some_and(is_action) && !self.flows[at].is_silent()
    }
}

/// Part of the script that couldn't be followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub element: ElementId,
    pub kind: ProblemKind,
    /// The file that an Include Controller names, without its folder.
    pub file: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemKind {
    /// An Include Controller names a file that wasn't given with the script.
    MissingFile,
    /// The included file has no test fragment, so JMeter runs nothing.
    NoFragment,
    /// A Module Controller points to something that isn't there, or is in an included file,
    /// where JMeter doesn't follow it.
    MissingModule,
    /// Something in or around it sets a variable whose name only the test knew.
    UnknownVariable,
}

impl Script {
    /// `included` holds the files that Include Controllers name. A path in a script is never
    /// opened: only its file name counts.
    pub fn new(jmx: &Jmx, included: &[(String, Jmx)]) -> Result<Self, Error> {
        Self::with_answers(jmx, included, &Answers::new())
    }

    /// `answers` fill in what the code of a script doesn't show.
    pub fn with_answers(
        jmx: &Jmx,
        included: &[(String, Jmx)],
        answers: &Answers,
    ) -> Result<Self, Error> {
        let one_group_at_a_time = jmx
            .elements
            .iter()
            .any(|element| element.text("TestPlan.serialize_threadgroups") == Some("true"));
        let mut builder = Builder {
            main: jmx,
            included,
            answers,
            hashes: HashMap::new(),
            running: Vec::new(),
            visits: 0,
            text: 0,
            comparisons: 0,
            variables: Variables::default(),
            groups: Vec::new(),
            checks: Vec::new(),
            nodes: Vec::new(),
            attached: Vec::new(),
            script: Self {
                elements: Vec::new(),
                load: Vec::new(),
                load_may_differ: Vec::new(),
                one_group_at_a_time,
                assertions: Vec::new(),
                uses: Vec::new(),
                given: Vec::new(),
                gaps: Vec::new(),
                flows: Vec::new(),
                problems: Vec::new(),
            },
        };
        let place = Place {
            id: first_id(&hash(&jmx.elements)),
            parent: None,
            enabled: true,
            read: true,
            called: false,
            included: false,
            level: 0,
        };
        builder.children(&jmx.elements, place)?;
        builder.finish()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Plan,
    Group,
    Transaction,
    Fragment,
    Module,
    Include,
    Controller,
    Sampler,
    /// Timers, assertions, extractors, listeners and settings.
    Other,
}

fn class(element: &Element) -> Class {
    match element.short_class() {
        "TestPlan" => Class::Plan,
        "TransactionController" => Class::Transaction,
        "TestFragmentController" => Class::Fragment,
        "ModuleController" => Class::Module,
        "IncludeController" => Class::Include,
        // Controllers whose names don't say so.
        "InterleaveControl" | "RunTime" | "ParallelSampler" => Class::Controller,
        name if name.ends_with("ThreadGroup") => Class::Group,
        name if name.ends_with("Controller") => Class::Controller,
        // `HTTPSamplerProxy` and `TestAction`, the Flow Control Action, are requests in JMeter's
        // tree too, though the second one writes no result.
        name if name.contains("Sampler") || name == "TestAction" => Class::Sampler,
        _ => Class::Other,
    }
}

/// Where an element is, however it was reached.
#[derive(Clone, Copy)]
struct Place {
    id: ElementId,
    parent: Option<ElementId>,
    enabled: bool,
    /// Nothing around it is switched off. A test fragment isn't run where it is, but JMeter does
    /// read the variables in it.
    read: bool,
    /// A module points here, so it runs even when it is switched off or a fragment.
    called: bool,
    /// In a file that an include names.
    included: bool,
    level: usize,
}

struct Builder<'a> {
    main: &'a Jmx,
    included: &'a [(String, Jmx)],
    answers: &'a Answers,
    /// Of the included files, by position.
    hashes: HashMap<usize, [u8; 32]>,
    /// The modules and files being followed, outermost first.
    running: Vec<*const Element>,
    visits: usize,
    text: usize,
    comparisons: usize,
    variables: Variables<'a>,
    /// The enabled thread groups and assertions. A variable they use can be defined after them.
    groups: Vec<(ElementId, &'a Element)>,
    checks: Vec<Attached<'a>>,
    /// The element that each of the script's elements comes from.
    nodes: Vec<&'a Element>,
    /// The enabled extractors, managers, scripts and the like, with what they are under.
    attached: Vec<Attached<'a>>,
    script: Script,
}

impl<'a> Builder<'a> {
    fn finish(self) -> Result<Script, Error> {
        let mut script = self.script;
        for (id, group) in self.groups {
            script.load.push(load(id, group, &self.variables));
            if may_differ(group, &self.variables) {
                script.load_may_differ.push(id);
            }
        }
        for (on, element) in self.checks {
            script.assertions.push(Assertion {
                name: element.name.clone(),
                on,
                results: results(element),
                check: check(element, &self.variables),
            });
        }
        let flows = self.nodes.iter().map(|node| flow(node, &self.variables));
        script.flows = flows.collect();
        let found = uses(
            &script.elements,
            &self.nodes,
            &self.attached,
            &self.variables,
            self.answers,
        )?;
        let Found {
            uses,
            given,
            gaps,
            problems,
        } = found;
        script.problems.extend(problems);
        Ok(Script {
            uses,
            given,
            gaps,
            ..script
        })
    }

    fn children(&mut self, elements: &'a [Element], place: Place) -> Result<(), Error> {
        for (index, element) in elements.iter().enumerate() {
            let id = next_id(place.id, &(index as u64).to_le_bytes());
            self.element(element, Place { id, ..place })?;
        }
        Ok(())
    }

    fn element(&mut self, element: &'a Element, place: Place) -> Result<(), Error> {
        self.visit(1 + element.properties.len())?;
        let class = class(element);
        let on = place.called || element.enabled;
        let place = Place {
            read: place.read && on,
            ..place
        };
        let enabled = place.enabled && on && (place.called || class != Class::Fragment);
        let kind = match class {
            Class::Other => return self.other(element, place),
            Class::Plan => {
                if let Some(own) = element.property("TestPlan.user_defined_variables") {
                    self.define(own.properties(), place)?;
                }
                return self.children(&element.children, Place { enabled, ..place });
            }
            // A module can point to a whole thread group, and runs it as a controller.
            Class::Group if !place.called => ElementKind::ThreadGroup,
            Class::Transaction => ElementKind::Transaction {
                parent_sample: element.text("TransactionController.parent") == Some("true"),
            },
            Class::Sampler => ElementKind::Sampler,
            _ => ElementKind::Controller,
        };
        if place.level >= MOST_LEVELS {
            return Err(Error::TooDeep {
                line: element.line,
                limit: MOST_LEVELS,
            });
        }
        if kind == ElementKind::ThreadGroup && enabled {
            self.room(size(&element.properties))?;
            self.groups.push((place.id, element));
        }
        self.room(element.name.len())?;
        self.nodes.push(element);
        self.script.elements.push(ScriptElement {
            id: place.id,
            parent: place.parent,
            kind,
            name: element.name.clone(),
            enabled,
            is_user_action: matches!(kind, ElementKind::Transaction { .. }),
        });
        let inside = Place {
            id: place.id,
            parent: Some(place.id),
            enabled,
            called: false,
            level: place.level + 1,
            ..place
        };
        let run = match class {
            Class::Module if enabled => Self::module,
            Class::Include if enabled => Self::include,
            _ => return self.children(&element.children, inside),
        };
        // JMeter puts what they run in place of what they hold.
        let replaced = Place {
            enabled: false,
            read: false,
            ..inside
        };
        self.children(&element.children, replaced)?;
        run(self, element, inside)
    }

    fn other(&mut self, element: &'a Element, place: Place) -> Result<(), Error> {
        if element.short_class() == "Arguments" {
            self.define(&element.properties, place)?;
        }
        if place.enabled && element.enabled {
            self.room(0)?;
            self.attached.push((place.parent, element));
        }
        if place.enabled && element.enabled && is_assertion(element) {
            self.room(element.name.len() + size(&element.properties))?;
            self.checks.push((place.parent, element));
        }
        Ok(())
    }

    /// The variables of an element that holds `Arguments.arguments`.
    fn define(&mut self, holder: &'a [Property], place: Place) -> Result<(), Error> {
        let list = holder
            .iter()
            .find(|property| property.name == "Arguments.arguments")
            .map_or(&[][..], |list| list.value.properties());
        self.visit(list.len())?;
        if place.read {
            self.variables.add(list);
        }
        Ok(())
    }

    fn visit(&mut self, count: usize) -> Result<(), Error> {
        self.visits += count;
        if self.visits > MOST_VISITS {
            return Err(Error::TooLarge);
        }
        Ok(())
    }

    fn room(&mut self, text: usize) -> Result<(), Error> {
        self.text += text;
        let elements = self.script.elements.len() + self.checks.len() + self.attached.len();
        if elements < MOST_ELEMENTS && self.text <= MOST_TEXT {
            Ok(())
        } else {
            Err(Error::TooLarge)
        }
    }

    fn module(&mut self, element: &'a Element, place: Place) -> Result<(), Error> {
        // JMeter only looks for the targets of modules in the main script.
        let target = if place.included {
            None
        } else {
            self.target(element)?
        };
        let Some(target) = target else {
            self.problem(place.id, ProblemKind::MissingModule, None);
            return Ok(());
        };
        let id = next_id(place.id, b"module");
        let place = Place {
            id,
            called: true,
            ..place
        };
        self.follow(element.line, target, |builder| {
            builder.element(target, place)
        })
    }

    /// The element whose path of names a module holds. JMeter keeps the last one that fits, and
    /// never looks inside other modules.
    fn target(&mut self, module: &Element) -> Result<Option<&'a Element>, Error> {
        let Some(path) = module.property("ModuleController.node_path") else {
            return Ok(None);
        };
        // The first name is the root of JMeter's window, above the test plan.
        let path: Vec<&str> = path
            .properties()
            .iter()
            .skip(1)
            .filter_map(|name| name.value.as_text())
            .collect();
        let main = self.main;
        let mut found = None;
        let mut open = vec![(&main.elements[..], 0)];
        while let Some((elements, level)) = open.pop() {
            let Some(name) = path.get(level) else {
                continue;
            };
            self.comparisons += elements.len();
            if self.comparisons > MOST_COMPARISONS {
                return Err(Error::TooLarge);
            }
            // Last first, so the first one found is the last one of the script.
            for element in elements {
                if element.name != *name || class(element) == Class::Module {
                    continue;
                }
                if level + 1 == path.len() {
                    found = Some(element);
                } else {
                    open.push((&element.children, level + 1));
                }
            }
            if found.is_some() {
                break;
            }
        }
        Ok(found)
    }

    fn include(&mut self, element: &'a Element, place: Place) -> Result<(), Error> {
        let wanted = element.text("IncludeController.includepath").map(file_name);
        let included = self.included;
        let named = |same: fn(&str, &str) -> bool| {
            let fits = |(name, _): &(String, Jmx)| {
                wanted.is_some_and(|wanted| same(wanted, file_name(name)))
            };
            included.iter().position(fits)
        };
        // Written on Windows, where both are the same file.
        let position = named(|a, b| a == b).or_else(|| named(str::eq_ignore_ascii_case));
        let Some(position) = position else {
            self.problem(place.id, ProblemKind::MissingFile, wanted);
            return Ok(());
        };
        let elements = &included[position].1.elements;
        let Some(fragment) = fragment(elements) else {
            self.problem(place.id, ProblemKind::NoFragment, wanted);
            return Ok(());
        };
        let hash = self
            .hashes
            .entry(position)
            .or_insert_with(|| hash(elements));
        let id = next_id(place.id, hash);
        self.follow(element.line, fragment, |builder| {
            let place = Place {
                id,
                included: true,
                ..place
            };
            builder.children(&fragment.children, place)
        })
    }

    fn follow(
        &mut self,
        line: u64,
        target: &Element,
        run: impl FnOnce(&mut Self) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let target = std::ptr::from_ref(target);
        if self.running.contains(&target) {
            return Err(Error::RunsItself { line });
        }
        self.running.push(target);
        run(self)?;
        self.running.pop();
        Ok(())
    }

    fn problem(&mut self, element: ElementId, kind: ProblemKind, file: Option<&str>) {
        self.script.problems.push(Problem {
            element,
            kind,
            file: file.map(str::to_owned),
        });
    }
}

/// The names of the files that the Include Controllers of a script ask for, without their folders.
pub(crate) fn included_files(jmx: &Jmx) -> Vec<String> {
    let mut names = Vec::new();
    let mut open: Vec<&Element> = jmx.elements.iter().collect();
    while let Some(element) = open.pop() {
        if class(element) == Class::Include && element.enabled {
            let path = element.text("IncludeController.includepath");
            names.extend(path.map(|path| file_name(path).to_owned()));
        }
        open.extend(&element.children);
    }
    names
}

/// The first test fragment, which is all that JMeter runs of an included file.
fn fragment(elements: &[Element]) -> Option<&Element> {
    for element in elements {
        match class(element) {
            Class::Plan => return fragment(&element.children),
            Class::Fragment => return Some(element),
            _ => {}
        }
    }
    None
}

/// About how much room the texts of these take.
fn size(properties: &[Property]) -> usize {
    let one = |property: &Property| {
        let value = match &property.value {
            Value::Text(text) => text.len(),
            value => size(value.properties()),
        };
        size_of::<String>() + value
    };
    properties.iter().map(one).sum()
}

fn file_name(path: &str) -> &str {
    path.trim().rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The same script gives the same IDs each time it is read, and a changed one gives others.
fn hash(elements: &[Element]) -> [u8; 32] {
    let mut sha = Sha256::new();
    hash_elements(&mut sha, elements);
    sha.finalize().into()
}

fn hash_text(sha: &mut Sha256, text: &str) {
    sha.update((text.len() as u64).to_le_bytes());
    sha.update(text);
}

fn hash_elements(sha: &mut Sha256, elements: &[Element]) {
    sha.update((elements.len() as u64).to_le_bytes());
    for element in elements {
        hash_text(sha, &element.class);
        hash_text(sha, &element.name);
        sha.update([u8::from(element.enabled)]);
        hash_properties(sha, &element.properties);
        hash_elements(sha, &element.children);
    }
}

fn hash_properties(sha: &mut Sha256, properties: &[Property]) {
    sha.update((properties.len() as u64).to_le_bytes());
    for property in properties {
        hash_text(sha, &property.name);
        match &property.value {
            Value::Text(text) => {
                sha.update([0]);
                hash_text(sha, text);
            }
            Value::List(properties) => {
                sha.update([1]);
                hash_properties(sha, properties);
            }
            Value::Object { class, properties } => {
                sha.update([2]);
                hash_text(sha, class);
                hash_properties(sha, properties);
            }
        }
    }
}

fn first_id(hash: &[u8; 32]) -> ElementId {
    let mut id = [0; 16];
    id.copy_from_slice(&hash[..16]);
    ElementId(u128::from_be_bytes(id))
}

fn next_id(parent: ElementId, step: &[u8]) -> ElementId {
    let mut sha = Sha256::new();
    sha.update(parent.0.to_be_bytes());
    sha.update(step);
    first_id(&sha.finalize().into())
}
