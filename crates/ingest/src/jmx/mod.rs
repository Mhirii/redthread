//! A JMeter test plan as a tree. Credentials are gone before anything outside this module sees it.

use std::borrow::Cow;
use std::io::{Read, Seek};

use quick_xml::escape::resolve_xml_entity;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use crate::Error;
use crate::input::{Limits, open};

mod references;
mod secrets;

pub use references::end_of_reference;
pub use secrets::{REMOVED, clean_label};
pub(crate) use secrets::{clean_text, is_secret_name};

/// A made-up file of tiny elements would take far more memory than its size.
const MOST_ELEMENTS: usize = 2_000_000;

/// The elements at the top of the file: a test plan, or for a saved part of one, that part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Jmx {
    pub elements: Vec<Element>,
}

/// Something in JMeter's tree: a thread group, controller, sampler, timer and so on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    /// As in the file. Plugins write the full Java name.
    pub class: String,
    pub name: String,
    pub enabled: bool,
    pub line: u64,
    pub properties: Vec<Property>,
    pub children: Vec<Element>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Property {
    /// Empty inside a list, where JMeter writes a hash of the value.
    pub name: String,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// Text, numbers and booleans alike: any of them can hold a variable.
    Text(String),
    List(Vec<Property>),
    Object {
        class: String,
        properties: Vec<Property>,
    },
}

impl Element {
    /// The class without its Java package.
    pub fn short_class(&self) -> &str {
        self.class.rsplit('.').next().unwrap_or(&self.class)
    }

    pub fn property(&self, name: &str) -> Option<&Value> {
        find(&self.properties, name)
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        self.property(name).and_then(Value::as_text)
    }
}

impl Value {
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            Self::List(_) | Self::Object { .. } => None,
        }
    }

    /// The properties of a list or an object.
    pub fn properties(&self) -> &[Property] {
        match self {
            Self::Text(_) => &[],
            Self::List(properties) | Self::Object { properties, .. } => properties,
        }
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        find(self.properties(), name).and_then(Value::as_text)
    }
}

fn find<'a>(properties: &'a [Property], name: &str) -> Option<&'a Value> {
    properties
        .iter()
        .find(|property| property.name == name)
        .map(|property| &property.value)
}

pub fn read<R: Read + Seek>(input: R, limits: &Limits) -> Result<Jmx, Error> {
    open(input, limits, |mut text| {
        let mut content = String::new();
        if !text.xml {
            return Err(Error::NotAJmx { line: 1 });
        }
        text.reader.read_to_string(&mut content)?;
        let root = parse(&content, limits)?;
        let mut elements = Vec::new();
        for child in root.children {
            if child.tag == "hashTree" {
                elements.append(&mut tree(child));
            }
        }
        secrets::remove(&mut elements);
        Ok(Jmx { elements })
    })
}

/// An XML element, before it has a meaning.
#[derive(Default)]
struct Node {
    tag: String,
    /// `name` of a property, `testname` of an element.
    name: String,
    /// `elementType` of a property that holds an object.
    object: String,
    disabled: bool,
    line: u64,
    text: String,
    children: Vec<Node>,
}

/// Counts lines up to a position that only moves forward.
struct Lines<'a> {
    content: &'a str,
    at: usize,
    line: u64,
}

impl Lines<'_> {
    fn at(&mut self, position: u64) -> u64 {
        let position = usize::try_from(position).unwrap_or(usize::MAX);
        let passed = self.content.as_bytes().get(self.at..position);
        if let Some(passed) = passed {
            self.line += passed.iter().filter(|byte| **byte == b'\n').count() as u64;
            self.at = position;
        }
        self.line
    }
}

fn parse(content: &str, limits: &Limits) -> Result<Node, Error> {
    let mut reader = Reader::from_str(content);
    let mut lines = Lines {
        content,
        at: 0,
        line: 1,
    };
    let mut open: Vec<Node> = Vec::new();
    let mut count = 0;
    loop {
        // The start of the next event, so its line is where it begins.
        let line = lines.at(reader.buffer_position());
        let event = reader.read_event().map_err(|_| Error::BrokenXml { line })?;
        let started = match &event {
            Event::Start(start) | Event::Empty(start) => {
                count += 1;
                if count > MOST_ELEMENTS {
                    return Err(Error::TooManyElements {
                        limit: MOST_ELEMENTS,
                    });
                }
                Some(node(start, line, limits)?)
            }
            _ => None,
        };
        match (event, started) {
            (Event::Start(_), Some(node)) => {
                if open.is_empty() && node.tag != "jmeterTestPlan" {
                    return Err(Error::NotAJmx { line });
                }
                if open.len() >= limits.depth {
                    return Err(Error::TooDeep {
                        line,
                        limit: limits.depth,
                    });
                }
                open.push(node);
            }
            (Event::Empty(_), Some(node)) => match open.last_mut() {
                Some(parent) => parent.children.push(node),
                None => return Err(Error::NotAJmx { line }),
            },
            (Event::End(_), _) => {
                let Some(mut done) = open.pop() else {
                    return Err(Error::BrokenXml { line });
                };
                // Indentation around child elements isn't content.
                if !done.children.is_empty() {
                    done.text = String::new();
                }
                match open.last_mut() {
                    Some(parent) => parent.children.push(done),
                    None => return Ok(done),
                }
            }
            (Event::Text(text), _) => append(&mut open, &text.xml10_content(), line, limits)?,
            (Event::CData(text), _) => append(&mut open, &text.xml10_content(), line, limits)?,
            (Event::GeneralRef(reference), _) => {
                let text: Cow<str> = match reference.resolve_char_ref() {
                    Ok(Some(character)) => character.to_string().into(),
                    Ok(None) => resolve_xml_entity(&reference)
                        .ok_or(Error::BrokenXml { line })?
                        .into(),
                    // JMeter can write characters that XML doesn't allow.
                    Err(_) => char::REPLACEMENT_CHARACTER.to_string().into(),
                };
                append(&mut open, &text, line, limits)?;
            }
            (Event::DocType(_), _) => return Err(Error::Doctype { line }),
            (Event::Eof, _) if open.is_empty() => return Err(Error::NotAJmx { line }),
            (Event::Eof, _) => return Err(Error::BrokenXml { line }),
            _ => {}
        }
    }
}

fn append(open: &mut [Node], text: &str, line: u64, limits: &Limits) -> Result<(), Error> {
    let Some(node) = open.last_mut() else {
        return Ok(());
    };
    if node.text.len() + text.len() > limits.value_bytes {
        return Err(Error::ValueTooLong {
            line,
            limit: limits.value_bytes,
        });
    }
    node.text.push_str(text);
    Ok(())
}

fn node(start: &BytesStart, line: u64, limits: &Limits) -> Result<Node, Error> {
    let mut node = Node {
        tag: start.name().as_ref().to_owned(),
        line,
        ..Node::default()
    };
    // An object inside a property has both, and there `testname` is only its label.
    let name = if node.tag.ends_with("Prop") {
        "name"
    } else {
        "testname"
    };
    for attribute in start.attributes() {
        let attribute = attribute.map_err(|_| Error::BrokenXml { line })?;
        let value = attribute
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|_| Error::BrokenXml { line })?;
        if value.len() > limits.value_bytes {
            return Err(Error::ValueTooLong {
                line,
                limit: limits.value_bytes,
            });
        }
        match attribute.key.as_ref() {
            key if key == name => node.name = value.into_owned(),
            "elementType" => node.object = value.into_owned(),
            "enabled" => node.disabled = value == "false",
            _ => {}
        }
    }
    Ok(node)
}

/// JMeter writes each element's children in the `hashTree` that follows it.
fn tree(node: Node) -> Vec<Element> {
    let mut elements: Vec<Element> = Vec::new();
    for child in node.children {
        if child.tag == "hashTree" {
            let mut children = tree(child);
            if let Some(parent) = elements.last_mut() {
                parent.children.append(&mut children);
            }
        } else {
            elements.push(Element {
                class: child.tag,
                name: child.name,
                enabled: !child.disabled,
                line: child.line,
                properties: properties(child.children),
                children: Vec::new(),
            });
        }
    }
    elements
}

fn properties(nodes: Vec<Node>) -> Vec<Property> {
    nodes
        .into_iter()
        .filter_map(|node| {
            let value = match node.tag.as_str() {
                "collectionProp" => Value::List(
                    properties(node.children)
                        .into_iter()
                        .map(|property| Property {
                            name: String::new(),
                            ..property
                        })
                        .collect(),
                ),
                "mapProp" => Value::List(properties(node.children)),
                "elementProp" => Value::Object {
                    class: node.object,
                    properties: properties(node.children),
                },
                // What a listener saves. Nothing about the test itself.
                "objProp" => return None,
                _ => Value::Text(node.text),
            };
            Some(Property {
                name: node.name,
                value,
            })
        })
        .collect()
}
