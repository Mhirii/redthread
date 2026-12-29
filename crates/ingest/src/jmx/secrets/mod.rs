//! Takes credentials out of a test plan. References such as `${token}` stay, because they show
//! which request needs which other one.
//!
//! It recognises a credential by the name in front of it. One written in free text, under a name
//! that says nothing, can't be found.

use super::{Element, Property, Value};

mod code;
mod names;
mod text;

pub(crate) use names::is_secret_name;
use names::is_secret_setting;
use text::{Kind, clean, clean_secret};

/// Stands where a credential was.
pub const REMOVED: &str = "«removed»";

/// A label of the results without what is surely a credential, as in `/x?token=abc`.
pub fn clean_label(label: &str) -> String {
    clean(label, Kind::Name)
}

/// The same for a message of a log.
pub(crate) fn clean_text(text: &str) -> String {
    clean(text, Kind::Text)
}

pub(super) fn remove(elements: &mut [Element]) {
    for element in elements {
        element.name = clean(&element.name, Kind::Name);
        let class = Class::of(element.short_class());
        in_properties(class, &mut element.properties);
        remove(&mut element.children);
    }
}

/// What the class of an element says about its properties. Worked out once for each element,
/// because a file can give one a very long class and millions of properties.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Cookie,
    UserParameters,
    /// BeanShell and BSF call their script `query`.
    OldScript,
    /// The path to the module is made of element names, and has to stay equal to them.
    Module,
    Extractor,
    Assertion,
    Other,
}

impl Class {
    fn of(name: &str) -> Self {
        let name = name.to_ascii_lowercase();
        if name.contains("beanshell") || name.contains("bsf") {
            Self::OldScript
        } else if name.contains("extractor") || name == "jsonpostprocessor" {
            Self::Extractor
        } else if name.ends_with("assertion") {
            Self::Assertion
        } else {
            match name.as_str() {
                "cookie" => Self::Cookie,
                "userparameters" => Self::UserParameters,
                "modulecontroller" => Self::Module,
                _ => Self::Other,
            }
        }
    }
}

fn in_properties(class: Class, properties: &mut [Property]) {
    if class == Class::UserParameters {
        in_user_parameters(properties);
    }
    // An argument, a header or a cookie: its name is in one property, its value in another.
    let named_secret = class == Class::Cookie
        || properties.iter().any(|property| {
            last_part(&property.name) == "name"
                && property.value.as_text().is_some_and(is_secret_name)
        });
    for property in properties {
        let part = last_part(&property.name);
        let secret = part == "value" && named_secret || is_secret_setting(part);
        let kind = kind(class, part);
        match &mut property.value {
            Value::Text(text) if text == "true" || text == "false" => {}
            Value::Text(text) if secret => *text = clean_secret(text),
            Value::Text(text) => *text = clean(text, kind),
            // The items keep the meaning of the list they are in.
            Value::List(items) if matches!(kind, Kind::Name | Kind::Pattern | Kind::Check) => {
                in_properties(class, items);
            }
            Value::List(items) => in_properties(Class::Other, items),
            Value::Object { class, properties } => in_properties(Class::of(class), properties),
        }
    }
}

/// Names in one list, and for each user a list of values in the same order.
fn in_user_parameters(properties: &mut [Property]) {
    let secret: Vec<bool> = properties
        .iter()
        .filter(|property| last_part(&property.name) == "names")
        .flat_map(|names| names.value.properties())
        .map(|name| name.value.as_text().is_some_and(is_secret_name))
        .collect();
    for property in properties {
        let Value::List(users) = &mut property.value else {
            continue;
        };
        if last_part(&property.name) == "names" {
            continue;
        }
        for user in users {
            let Value::List(values) = &mut user.value else {
                continue;
            };
            for (value, secret) in values.iter_mut().zip(&secret) {
                if let (Value::Text(text), true) = (&mut value.value, secret) {
                    *text = clean_secret(text);
                }
            }
        }
    }
}

fn last_part(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// What the text of a property is.
fn kind(class: Class, part: &str) -> Kind {
    let part = part.to_ascii_lowercase();
    if part.ends_with("script")
        || part == "condition"
        || class == Class::OldScript && part == "query"
    {
        return Kind::Code;
    }
    match class {
        Class::Module => Kind::Name,
        Class::Extractor => Kind::Pattern,
        Class::Assertion => Kind::Check,
        _ => Kind::Text,
    }
}
