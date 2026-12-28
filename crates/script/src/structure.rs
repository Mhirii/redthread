//! The elements of a script and where each one runs, with modules and includes followed.

use std::collections::HashMap;

use redthread_core::{Assertion, ElementId, ElementKind, GroupLoad, ScriptElement};
use redthread_ingest::jmx::{Element, Jmx, Property, Value};
use sha2::{Digest, Sha256};

use crate::Error;
use crate::assertions::check;
use crate::load::load;
use crate::variables::Variables;

/// Modules that run modules can multiply a small file without end.
const MOST_ELEMENTS: usize = 1_000_000;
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
    /// The enabled ones. What a module or include runs brings its own, once per place.
    pub assertions: Vec<Assertion>,
    pub problems: Vec<Problem>,
}

/// Part of the script that couldn't be followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Problem {
    pub element: ElementId,
    pub kind: ProblemKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemKind {
    /// An Include Controller names a file that wasn't given with the script.
    MissingFile,
    /// The included file has no test fragment, so JMeter runs nothing.
    NoFragment,
    /// A Module Controller points to something that isn't there.
    MissingModule,
}

impl Script {
    /// `included` holds the files that Include Controllers name. A path in a script is never
    /// opened: only its file name counts.
    pub fn new(jmx: &Jmx, included: &[(String, Jmx)]) -> Result<Self, Error> {
        let mut builder = Builder {
            main: jmx,
            included,
            hashes: HashMap::new(),
            running: Vec::new(),
            comparisons: 0,
            variables: Variables::of(&jmx.elements),
            script: Self {
                elements: Vec::new(),
                load: Vec::new(),
                assertions: Vec::new(),
                problems: Vec::new(),
            },
        };
        let place = Place {
            id: first_id(&hash(&jmx.elements)),
            parent: None,
            enabled: true,
            called: false,
            level: 0,
        };
        builder.children(&jmx.elements, place)?;
        Ok(builder.script)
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
    /// A module points here, so it runs even when it is switched off or a fragment.
    called: bool,
    level: usize,
}

struct Builder<'a> {
    main: &'a Jmx,
    included: &'a [(String, Jmx)],
    /// Of the included files, by position.
    hashes: HashMap<usize, [u8; 32]>,
    /// The modules and files being followed, outermost first.
    running: Vec<*const Element>,
    comparisons: usize,
    variables: Variables<'a>,
    script: Script,
}

impl<'a> Builder<'a> {
    fn children(&mut self, elements: &'a [Element], place: Place) -> Result<(), Error> {
        for (index, element) in elements.iter().enumerate() {
            let id = next_id(place.id, &(index as u64).to_le_bytes());
            self.element(element, Place { id, ..place })?;
        }
        Ok(())
    }

    fn element(&mut self, element: &'a Element, place: Place) -> Result<(), Error> {
        let class = class(element);
        let enabled =
            place.enabled && (place.called || (element.enabled && class != Class::Fragment));
        let kind = match class {
            Class::Other => return self.other(element, place),
            Class::Plan => {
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
            self.script
                .load
                .push(load(place.id, element, &self.variables));
        }
        self.room()?;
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
        };
        self.children(&element.children, inside)?;
        match class {
            Class::Module if enabled => self.module(element, inside),
            Class::Include if enabled => self.include(element, inside),
            _ => Ok(()),
        }
    }

    fn other(&mut self, element: &Element, place: Place) -> Result<(), Error> {
        if place.enabled
            && element.enabled
            && let Some(check) = check(element, &self.variables)
        {
            self.room()?;
            self.script.assertions.push(Assertion {
                name: element.name.clone(),
                on: place.parent,
                check,
            });
        }
        Ok(())
    }

    fn room(&self) -> Result<(), Error> {
        if self.script.elements.len() + self.script.assertions.len() < MOST_ELEMENTS {
            Ok(())
        } else {
            Err(Error::TooLarge {
                limit: MOST_ELEMENTS,
            })
        }
    }

    fn module(&mut self, element: &'a Element, place: Place) -> Result<(), Error> {
        let Some(target) = self.target(element)? else {
            self.problem(place.id, ProblemKind::MissingModule);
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
                return Err(Error::TooLarge {
                    limit: MOST_ELEMENTS,
                });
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
        let position = included
            .iter()
            .position(|(name, _)| wanted == Some(file_name(name)));
        let Some(position) = position else {
            self.problem(place.id, ProblemKind::MissingFile);
            return Ok(());
        };
        let elements = &included[position].1.elements;
        let Some(fragment) = fragment(elements) else {
            self.problem(place.id, ProblemKind::NoFragment);
            return Ok(());
        };
        let hash = self
            .hashes
            .entry(position)
            .or_insert_with(|| hash(elements));
        let id = next_id(place.id, hash);
        self.follow(element.line, fragment, |builder| {
            builder.children(&fragment.children, Place { id, ..place })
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

    fn problem(&mut self, element: ElementId, kind: ProblemKind) {
        self.script.problems.push(Problem { element, kind });
    }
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

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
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
