//! Takes credentials out of a test plan. References such as `${token}` stay, because they show
//! which request needs which other one.
//!
//! It recognises a credential by the name in front of it. One written in free text, under a name
//! that says nothing, can't be found.

use super::{Element, Property, Value};

/// Stands where a credential was.
pub const REMOVED: &str = "«removed»";

pub(super) fn remove(elements: &mut [Element]) {
    for element in elements {
        element.name = clean_text(&element.name, false);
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
        let script = is_script(class, part);
        match &mut property.value {
            Value::Text(text) if text == "true" || text == "false" => {}
            Value::Text(text) if secret => *text = clean_secret(text),
            Value::Text(text) => *text = clean_text(text, script),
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
        .flat_map(|property| property.value.properties())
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

fn is_script(class: &str, part: &str) -> bool {
    let class = class.to_ascii_lowercase();
    part.to_ascii_lowercase().ends_with("script")
        || class.contains("jsr223")
        || class.contains("beanshell")
        || class.contains("bsf")
}

/// Splits `X-Api-Key`, `api_key` and `apiKey` into the same words.
fn words(name: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut previous = ' ';
    for letter in name.chars() {
        if letter.is_alphanumeric() {
            let starts =
                !previous.is_alphanumeric() || letter.is_uppercase() && !previous.is_uppercase();
            if starts {
                words.push(String::new());
            }
            if let Some(word) = words.last_mut() {
                word.extend(letter.to_lowercase());
            }
        }
        previous = letter;
    }
    words
}

/// Also found inside a longer word, such as `accesstoken`.
const SECRET_PARTS: [&str; 14] = [
    "password",
    "passwd",
    "passwort",
    "kennwort",
    "motdepasse",
    "passphrase",
    "passcode",
    "secret",
    "token",
    "apikey",
    "credential",
    "sessionid",
    "sessid",
    "accesskey",
];
const SECRET_WORDS: [&str; 8] = [
    "pass",
    "pwd",
    "pw",
    "mdp",
    "jwt",
    "authorization",
    "cookie",
    "sid",
];
/// What a `key` opens, against a key that only sorts or finds something.
const KEY_KINDS: [&str; 16] = [
    "access",
    "account",
    "api",
    "app",
    "auth",
    "client",
    "consumer",
    "encryption",
    "functions",
    "license",
    "private",
    "secret",
    "shared",
    "signing",
    "storage",
    "subscription",
];

/// A setting of JMeter or a plugin.
fn is_secret_setting(name: &str) -> bool {
    let words = words(name);
    let joined = words.concat();
    let is = |word: &str| words.iter().any(|one| one == word);
    SECRET_PARTS.iter().any(|part| joined.contains(part))
        || SECRET_WORDS.iter().any(|word| is(word))
        || is("key") && KEY_KINDS.iter().any(|kind| is(kind))
}

/// A name given by the person who wrote the script.
fn is_secret_name(name: &str) -> bool {
    is_secret_setting(name) || name.eq_ignore_ascii_case("key")
}

/// How far the reference at the start of `text` goes, nested ones included.
fn reference(text: &str) -> Option<usize> {
    if !text.starts_with("${") {
        return None;
    }
    let mut depth = 0;
    for (at, byte) in text.bytes().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// A variable, or a function that only names one. Other functions can hold a credential.
fn is_plain(reference: &str) -> bool {
    let inside = &reference[2..reference.len() - 1];
    let Some(call) = inside.strip_prefix("__") else {
        return true;
    };
    ["V(", "P(", "property("]
        .iter()
        .find_map(|name| call.strip_prefix(name))
        .is_some_and(|arguments| !arguments.contains(','))
}

/// Keeps the references of a value that is a credential, and what kind of credential it is.
fn clean_secret(value: &str) -> String {
    let mut clean = String::new();
    let mut rest = value;
    for scheme in ["Bearer ", "Basic ", "Digest ", "Token "] {
        if let Some((start, after)) = value.split_at_checked(scheme.len())
            && start.eq_ignore_ascii_case(scheme)
        {
            clean.push_str(start);
            rest = after;
        }
    }
    let mut removed = false;
    while let Some(letter) = rest.chars().next() {
        let length = match reference(rest) {
            Some(length) if is_plain(&rest[..length]) => {
                clean.push_str(&rest[..length]);
                removed = false;
                length
            }
            Some(length) => {
                mark(&mut clean, &mut removed);
                // Only the variables given to the function.
                let mut inside = &rest[2..length - 1];
                while let Some(at) = inside.find("${") {
                    inside = &inside[at..];
                    let Some(length) = reference(inside) else {
                        break;
                    };
                    if is_plain(&inside[..length]) {
                        clean.push_str(&inside[..length]);
                        removed = false;
                        inside = &inside[length..];
                    } else {
                        inside = &inside[2..];
                    }
                }
                length
            }
            None if letter.is_whitespace() => {
                if !removed {
                    clean.push(letter);
                }
                letter.len_utf8()
            }
            None => {
                mark(&mut clean, &mut removed);
                letter.len_utf8()
            }
        };
        rest = &rest[length..];
    }
    clean
}

fn mark(clean: &mut String, removed: &mut bool) {
    if !*removed {
        clean.push_str(REMOVED);
        *removed = true;
    }
}

fn in_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.') || byte >= 0x80
}

/// Finds credentials inside a body, an address, a script or any other text.
fn clean_text(text: &str, script: bool) -> String {
    let mut clean = String::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        if let Some(length) = private_key(rest) {
            clean.push_str(REMOVED);
            at += length;
            continue;
        }
        if let Some(after) = rest.strip_prefix("://") {
            clean.push_str("://");
            at += 3;
            if let Some((user, password)) = login_in_address(after) {
                clean.push_str(&after[..=user]);
                clean.push_str(&clean_secret(&after[user + 1..password]));
                at += password;
            }
            continue;
        }
        let length = rest.bytes().take_while(|byte| in_name(*byte)).count();
        if length == 0 {
            let next = rest.chars().next().map_or(1, char::len_utf8);
            clean.push_str(&rest[..next]);
            at += next;
            continue;
        }
        let (word, after) = rest.split_at(length);
        let tag = opens_tag(&text[..at]);
        if let Some(length) = bare_credential(word, after) {
            // `length` counts what follows the word, and is zero when the word is the credential.
            if length > 0 {
                clean.push_str(word);
                clean.push(' ');
            }
            clean.push_str(REMOVED);
            at += word.len() + length;
            continue;
        }
        clean.push_str(word);
        let start = at;
        at += word.len();
        // `?key=...`, but not `key="name"` in front of a value.
        let query_key = word.eq_ignore_ascii_case("key") && text[..start].ends_with(['?', '&']);
        if is_secret_setting(word) || query_key {
            at += clean_after_name(&mut clean, word, tag, after, script);
        }
    }
    clean
}

/// Copies what stands between a name and its value, then the value without its credential.
/// Returns how much of `after` that was.
fn clean_after_name(clean: &mut String, name: &str, tag: bool, after: &str, script: bool) -> usize {
    let Some(gap) = separator(name, tag, after, script) else {
        return 0;
    };
    let mut at = gap;
    clean.push_str(&after[..gap]);
    loop {
        let value = &after[at..];
        let Some(quote) = opening_quote(value) else {
            break;
        };
        let inside = &value[quote.len()..];
        let end = closing_quote(inside, quote).unwrap_or(inside.len());
        clean.push_str(quote);
        clean.push_str(&clean_secret(&inside[..end]));
        at += quote.len() + end;
        // "a" + "b", or the next item of a list.
        let next = &after[at..];
        let Some(next) = next.strip_prefix(quote) else {
            return at;
        };
        clean.push_str(quote);
        at += quote.len();
        let joined = next.trim_start();
        let Some(joined) = joined.strip_prefix('+').or_else(|| {
            joined
                .strip_prefix(',')
                .filter(|_| after[..gap].contains('['))
        }) else {
            return at;
        };
        let joined = joined.trim_start();
        if opening_quote(joined).is_none() {
            return at;
        }
        let skipped = next.len() - joined.len();
        clean.push_str(&next[..skipped]);
        at += skipped;
    }
    let value = &after[at..];
    let end = unquoted_end(name, &after[..gap], value);
    clean.push_str(&clean_secret(&value[..end]));
    at + end
}

/// Whether what comes next is the name of an XML tag, as in `<` or `<wsse:`.
fn opens_tag(before: &str) -> bool {
    let before = before.strip_suffix(':').map_or(before, |before| {
        before.trim_end_matches(|letter: char| letter.is_ascii_alphanumeric())
    });
    before.ends_with('<')
}

/// How long the text between a name and its value is, or `None` when no value follows.
fn separator(name: &str, tag: bool, after: &str, script: bool) -> Option<usize> {
    if tag {
        let end = after.find(['<', '>'])?;
        let holds_text = after[end..].starts_with('>') && !after[..end].ends_with('/');
        return holds_text.then_some(end + 1);
    }
    let closing = opening_quote(after).unwrap_or("");
    let rest = &after[closing.len()..];
    if !closing.is_empty()
        && let Some(gap) = separate_value(rest)
    {
        return Some(closing.len() + gap);
    }
    // `map["password"] = `
    let rest = if closing.is_empty() {
        rest
    } else {
        rest.strip_prefix(']').unwrap_or(rest)
    };
    let trimmed = rest.trim_start_matches([' ', '\t']);
    let quoted_only = ["==", "!=", ","]
        .into_iter()
        .find(|sign| trimmed.starts_with(sign));
    if let Some(sign) = quoted_only {
        // `password == "..."`, and `put("password", "...")`. In `password,username`, no value follows.
        let value = trimmed[sign.len()..].trim_start_matches('=').trim_start();
        opening_quote(value)?;
        let follows = sign != "," || !closing.is_empty();
        return follows.then_some(after.len() - value.len());
    }
    let sign = if trimmed.starts_with("=>") {
        2
    } else if trimmed.starts_with(['=', ':']) {
        1
    } else if trimmed.starts_with("%3D") || trimmed.starts_with("%3d") {
        3
    } else {
        return None;
    };
    let value = trimmed[sign..].trim_start_matches([' ', '\t']);
    let value = value
        .strip_prefix('[')
        .map(str::trim_start)
        .filter(|value| opening_quote(value).is_some())
        .unwrap_or(value);
    let start = after.len() - value.len();
    if opening_quote(value).is_some() {
        return Some(start);
    }
    // In a script, what isn't in quotes is mostly code. `password=x` is text inside a longer one.
    let tight = trimmed.len() == rest.len() && trimmed[sign..].len() == value.len();
    let in_text = tight && trimmed.starts_with('=');
    let header = is_header(name) && trimmed.starts_with(':');
    (!script || in_text || header).then_some(start)
}

/// After `"password"`, a value with a name of its own: `"value": "..."`, `value="..."`, or the
/// empty line that a multipart form puts before it.
fn separate_value(rest: &str) -> Option<usize> {
    for blank in ["\r\n\r\n", "\n\n"] {
        if rest.starts_with(blank) {
            return Some(blank.len());
        }
    }
    let next = rest.trim_start_matches([',', ' ', '\t', '\r', '\n']);
    if next.len() == rest.len() {
        return None;
    }
    let quote = opening_quote(next).unwrap_or("");
    let next = next[quote.len()..].strip_prefix("value")?;
    let next = next.strip_prefix(quote)?.trim_start();
    let value = next.strip_prefix([':', '='])?.trim_start();
    opening_quote(value)?;
    Some(rest.len() - value.len())
}

fn is_header(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with("authorization") || name.ends_with("cookie")
}

/// A quote, also when it is escaped inside another text.
fn opening_quote(text: &str) -> Option<&str> {
    ["\\\"", "\\'", "\"", "'"]
        .into_iter()
        .find(|quote| text.starts_with(quote))
        .map(|quote| &text[..quote.len()])
}

fn closing_quote(text: &str, quote: &str) -> Option<usize> {
    if quote.len() == 2 {
        return text.find(quote);
    }
    let mut escaped = false;
    text.char_indices().find_map(|(at, letter)| {
        let closes = !escaped && quote.starts_with(letter);
        escaped = !escaped && letter == '\\';
        closes.then_some(at)
    })
}

/// Where a value without quotes stops.
fn unquoted_end(name: &str, gap: &str, value: &str) -> usize {
    // Cookies and authorizations hold spaces and semicolons.
    let to_line_end = is_header(name) && gap.contains(':') || gap.ends_with('\n');
    let mut at = 0;
    while let Some(letter) = value[at..].chars().next() {
        if let Some(length) = reference(&value[at..]) {
            at += length;
            continue;
        }
        let ends = match letter {
            '\n' | '\r' | '"' | '\'' | '<' => true,
            '\\' => value[at..].starts_with("\\n") || value[at..].starts_with("\\\""),
            '%' => value[at..].starts_with("%26"),
            '&' | ';' | ',' | '}' | ')' | ']' => !to_line_end && !gap.contains('>'),
            letter => letter.is_whitespace() && !to_line_end && !gap.contains('>'),
        };
        if ends {
            break;
        }
        at += letter.len_utf8();
    }
    at
}

/// A credential that shows what it is without a name: `Bearer ...`, or a JSON web token.
fn bare_credential(word: &str, after: &str) -> Option<usize> {
    if word.starts_with("eyJ") && word.contains('.') && word.len() > 20 {
        return Some(0);
    }
    let bearer = word.eq_ignore_ascii_case("bearer");
    if !bearer && !word.eq_ignore_ascii_case("basic") {
        return None;
    }
    let value = after.strip_prefix(' ')?;
    let length = value
        .bytes()
        .take_while(|byte| in_name(*byte) || matches!(byte, b'+' | b'/' | b'=' | b'~'))
        .count();
    // "Basic checks" is just English.
    let credential = &value[..length];
    let looks = length >= 8 && credential.bytes().any(|byte| !byte.is_ascii_lowercase());
    looks.then_some(1 + length)
}

/// `user:password@` at the start of an address: where the colon and the `@` are.
fn login_in_address(after: &str) -> Option<(usize, usize)> {
    let host = after
        .split(['/', '?', '#', ' ', '\n', '"', '\'', '<'])
        .next()?;
    let end = host.rfind('@')?;
    let user = host[..end].find(':')?;
    Some((user, end))
}

fn private_key(text: &str) -> Option<usize> {
    let after = text.strip_prefix("-----BEGIN ")?;
    after
        .split("-----")
        .next()?
        .ends_with("PRIVATE KEY")
        .then_some(())?;
    let end = after.find("-----END ")? + "-----END ".len();
    let close = after[end..].find("-----")? + "-----".len();
    Some("-----BEGIN ".len() + end + close)
}

#[cfg(test)]
mod tests {
    use super::{clean_secret, clean_text, is_secret_name, is_secret_setting};

    #[test]
    fn names() {
        for name in [
            "password",
            "Authorization",
            "X-Api-Key",
            "apiKey",
            "api_key",
            "access_token",
            "accesstoken",
            "clientSecret",
            "Ocp-Apim-Subscription-Key",
            "JSESSIONID",
            "Set-Cookie",
            "user.pwd",
            "key",
            "MotDePasse",
        ] {
            assert!(is_secret_name(name), "{name}");
        }
        for name in [
            "username",
            "productId",
            "keyword",
            "monkey",
            "sortKey",
            "compass",
            "passenger",
            "side",
        ] {
            assert!(!is_secret_name(name), "{name}");
        }
        assert!(!is_secret_setting("cacheKey"));
        assert!(!is_secret_setting("key"));
    }

    #[test]
    fn values() {
        for (value, clean) in [
            ("hunter2", "«removed»"),
            ("", ""),
            ("${password}", "${password}"),
            ("Bearer ${token}", "Bearer ${token}"),
            ("Bearer abc.def", "Bearer «removed»"),
            ("pre-${a}-mid-${b}", "«removed»${a}«removed»${b}"),
            ("two words", "«removed»"),
            (
                "Basic ${__base64Encode(${user}:hunter2)}",
                "Basic «removed»${user}",
            ),
            ("${__P(password)}", "${__P(password)}"),
            ("${__P(password,hunter2)}", "«removed»"),
            ("${__V(token_${n})}", "${__V(token_${n})}"),
            ("${unclosed hunter2", "«removed»"),
        ] {
            assert_eq!(clean_secret(value), clean, "{value}");
        }
    }

    #[test]
    fn texts() {
        for (text, clean) in [
            (
                r#"{"user":"ann","password":"hunter2"}"#,
                r#"{"user":"ann","password":"«removed»"}"#,
            ),
            (
                r#"{"password" : "a\"b", "x": 1}"#,
                r#"{"password" : "«removed»", "x": 1}"#,
            ),
            (
                r#"{"password":"${password}"}"#,
                r#"{"password":"${password}"}"#,
            ),
            (r#"{"pwd":1234,"x":2}"#, r#"{"pwd":«removed»,"x":2}"#),
            (
                r#"{"tokens":["a1","b2"],"x":["c"]}"#,
                r#"{"tokens":["«removed»","«removed»"],"x":["c"]}"#,
            ),
            (
                "user=ann&password=hunter2&x=1",
                "user=ann&password=«removed»&x=1",
            ),
            ("/pay?key=abc123&x=1", "/pay?key=«removed»&x=1"),
            ("a%26password%3Dhunter2%26x", "a%26password%3D«removed»%26x"),
            ("/pay?api_key=abc123#top", "/pay?api_key=«removed»"),
            (
                "<password>a &b</password>",
                "<password>«removed»</password>",
            ),
            (
                r#"<login password="hunter2" x="1"/>"#,
                r#"<login password="«removed»" x="1"/>"#,
            ),
            (
                "https://ann:hunter2@shop.example.test/a:b@c",
                "https://ann:«removed»@shop.example.test/a:b@c",
            ),
            (
                "https://shop.example.test/a:b@c",
                "https://shop.example.test/a:b@c",
            ),
            (
                "Authorization: Basic YW5uOmh1bnRlcjI=\nAccept: x",
                "Authorization: Basic «removed»\nAccept: x",
            ),
            (
                "Cookie: a=1; b=2\nAccept: x",
                "Cookie: «removed»\nAccept: x",
            ),
            (
                "sent Bearer abc123def456 to it",
                "sent Bearer «removed» to it",
            ),
            (
                "Basic checks and bearer services",
                "Basic checks and bearer services",
            ),
            ("see eyJhbGciOi.eyJzdWIiOi.SflKxwRJ ok", "see «removed» ok"),
            (
                r#"<wsse:Password Type="Text">hunter2</wsse:Password><b>x</b>"#,
                r#"<wsse:Password Type="Text">«removed»</wsse:Password><b>x</b>"#,
            ),
            ("<token/><b>x</b>", "<token/><b>x</b>"),
            (
                r#"{"name":"password","value":"hunter2"}"#,
                r#"{"name":"password","value":"«removed»"}"#,
            ),
            (
                r#"<add key="password" value="hunter2"/>"#,
                r#"<add key="password" value="«removed»"/>"#,
            ),
            (
                "name=\"password\"\r\n\r\nmy hunter2\r\n--x",
                "name=\"password\"\r\n\r\n«removed»\r\n--x",
            ),
            ("password,username", "password,username"),
            ("The token expired", "The token expired"),
            (
                "-----BEGIN RSA PRIVATE KEY-----\nabc\n-----END RSA PRIVATE KEY----- x",
                "«removed» x",
            ),
        ] {
            assert_eq!(clean_text(text, false), clean, "{text}");
        }
    }

    #[test]
    fn scripts() {
        for (text, clean) in [
            (
                r#"vars.put("token", "abc")"#,
                r#"vars.put("token", "«removed»")"#,
            ),
            (
                r#"vars.put("token", json.token)"#,
                r#"vars.put("token", json.token)"#,
            ),
            (
                r#"def password = 'a' + "b""#,
                r#"def password = '«removed»' + "«removed»""#,
            ),
            ("password = vars.get(\"x\")", "password = vars.get(\"x\")"),
            (r#"map["secret"] = "abc""#, r#"map["secret"] = "«removed»""#),
            (
                r#"post("user=a&password=hunter2")"#,
                r#"post("user=a&password=«removed»")"#,
            ),
            (
                r#"post("{\"password\":\"hunter2\"}")"#,
                r#"post("{\"password\":\"«removed»\"}")"#,
            ),
            ("if (token == \"abc\") {}", "if (token == \"«removed»\") {}"),
            ("if (token == other) {}", "if (token == other) {}"),
        ] {
            assert_eq!(clean_text(text, true), clean, "{text}");
        }
    }
}
