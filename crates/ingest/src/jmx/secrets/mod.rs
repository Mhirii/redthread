//! Takes credentials out of a test plan. References such as `${token}` stay, because they show
//! which request needs which other one.
//!
//! It recognises a credential by the name in front of it. One written in free text, under a name
//! that says nothing, can't be found.

use super::{Element, Property, Value};

mod code;
mod names;
mod text;

use names::{is_secret_name, is_secret_setting};
use text::{Kind, clean, clean_secret};

/// Stands where a credential was.
pub const REMOVED: &str = "«removed»";

pub(super) fn remove(elements: &mut [Element]) {
    for element in elements {
        element.name = clean(&element.name, Kind::Name);
        let class = element.short_class().to_owned();
        in_properties(&class, &mut element.properties);
        remove(&mut element.children);
    }
}

fn in_properties(class: &str, properties: &mut [Property]) {
    if class == "UserParameters" {
        in_user_parameters(properties);
    }
    // An argument, a header or a cookie: its name is in one property, its value in another.
    let named_secret = class == "Cookie"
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
            Value::List(items) => in_properties("", items),
            Value::Object { class, properties } => in_properties(class, properties),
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
fn kind(class: &str, part: &str) -> Kind {
    let class = class.to_ascii_lowercase();
    let part = part.to_ascii_lowercase();
    let old_script = class.contains("beanshell") || class.contains("bsf");
    if part.ends_with("script") || part == "condition" || old_script && part == "query" {
        Kind::Code
    } else if class == "modulecontroller" {
        // The path to the module is made of element names, and has to stay equal to them.
        Kind::Name
    } else if class.contains("extractor") || class == "jsonpostprocessor" {
        Kind::Pattern
    } else if class.ends_with("assertion") {
        Kind::Check
    } else {
        Kind::Text
    }
}
