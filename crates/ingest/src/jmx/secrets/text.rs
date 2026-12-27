//! Finds credentials in any text: a body, an address, a header, a comment.

use std::borrow::Cow;
use std::cell::Cell;

use super::REMOVED;
use super::names::{is_secret_name, is_secret_setting};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Text,
    /// Of an element. The results repeat it, so only what is surely a credential goes.
    Name,
    /// What to look for in a response. It holds the names of credentials, not their values.
    Pattern,
    Code,
}

/// References and functions inside each other.
const DEPTH: usize = 20;

pub(super) fn clean(text: &str, kind: Kind) -> String {
    with_budget(text, |cleaner, text| match kind {
        Kind::Code => cleaner.code(text, false, DEPTH),
        _ => cleaner.text(text, kind, DEPTH),
    })
}

/// Cleans a value that is a credential: only its references stay, and what kind it is.
pub(super) fn clean_secret(value: &str) -> String {
    with_budget(value, |cleaner, value| cleaner.secret(value, DEPTH))
}

fn with_budget(text: &str, run: impl FnOnce(&Cleaner, &str) -> String) -> String {
    let cleaner = Cleaner {
        left: Cell::new(text.len().saturating_mul(100) + 100_000),
    };
    let clean = run(&cleaner, &without_private_keys(text));
    if cleaner.is_out() {
        // Made to take forever. No real value comes close.
        REMOVED.to_owned()
    } else {
        clean
    }
}

fn without_private_keys(text: &str) -> Cow<'_, str> {
    const BEGIN: &str = "-----BEGIN ";
    const END: &str = "-----END ";
    let mut clean = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(BEGIN) {
        let title = &rest[at + BEGIN.len()..];
        let length = title.find("-----").unwrap_or(title.len());
        if !title[..length].ends_with("PRIVATE KEY") {
            clean.push_str(&rest[..at + BEGIN.len()]);
            rest = title;
            continue;
        }
        clean.push_str(&rest[..at]);
        clean.push_str(REMOVED);
        // Without an end, all that follows can be the key.
        rest = title.find(END).map_or("", |end| {
            let after = &title[end + END.len()..];
            after.find("-----").map_or("", |end| &after[end + 5..])
        });
    }
    if rest.len() == text.len() {
        return Cow::Borrowed(text);
    }
    clean.push_str(rest);
    Cow::Owned(clean)
}

/// Each step that looks ahead pays for it, so no text can make this slow.
pub(super) struct Cleaner {
    left: Cell<usize>,
}

/// How a value is written, which says where it ends.
enum Value<'a> {
    /// In quotes, and the quote.
    Quoted(&'a str),
    /// Between two tags.
    Element,
    /// A JSON object or list.
    Structure,
    ToLineEnd,
    Bare,
}

impl Cleaner {
    pub(super) fn pay(&self, steps: usize) {
        self.left.set(self.left.get().saturating_sub(steps + 1));
    }

    pub(super) fn is_out(&self) -> bool {
        self.left.get() == 0
    }

    pub(super) fn text(&self, text: &str, kind: Kind, depth: usize) -> String {
        let mut clean = String::with_capacity(text.len());
        let mut at = 0;
        while at < text.len() && !self.is_out() {
            self.pay(0);
            let rest = &text[at..];
            if let Some(length) = self.reference(rest) {
                clean.push_str(&self.in_reference(&rest[..length], false, depth));
                at += length;
                continue;
            }
            if let Some(length) = self.login(rest, &mut clean, depth) {
                at += length;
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
            if let Some(length) = bare_credential(word, after) {
                // `length` counts what follows the word, and is zero when the word is it.
                if length > 0 {
                    clean.push_str(word);
                    clean.push(' ');
                }
                clean.push_str(REMOVED);
                at += word.len() + length;
                continue;
            }
            clean.push_str(word);
            let before = &text[..at];
            at += word.len();
            let in_query = before.ends_with(['?', '&']) && after.starts_with('=');
            let looked_for = match kind {
                Kind::Name => in_query,
                Kind::Pattern => false,
                Kind::Text | Kind::Code => true,
            };
            let secret = is_secret_setting(word) || in_query && word.eq_ignore_ascii_case("key");
            if looked_for && secret {
                at += self.after_name(&mut clean, before, word, after, depth);
            }
        }
        clean
    }

    /// A login at the start of an address. Copies it without the password, and returns how much
    /// that was.
    fn login(&self, rest: &str, clean: &mut String, depth: usize) -> Option<usize> {
        const ORACLE: &str = "jdbc:oracle:";
        let (start, separator) = if rest.starts_with("://") {
            ("://", ':')
        } else {
            // `jdbc:oracle:thin:ann/password@host`
            let driver = rest.strip_prefix(ORACLE)?.find(':')?;
            (&rest[..ORACLE.len() + driver + 1], '/')
        };
        let after = &rest[start.len()..];
        let host = after
            .find(['?', '#', ' ', '\n', '"', '\'', '<'])
            .unwrap_or(after.len());
        let host = &after[..host];
        self.pay(host.len());
        let host = match separator {
            ':' => host.split('/').next()?,
            _ => host,
        };
        clean.push_str(start);
        let Some(end) = host.rfind('@') else {
            return Some(start.len());
        };
        let password = match host[..end].find(separator) {
            Some(user) => user + 1,
            // A long one alone is a token.
            None if end >= 16 => 0,
            None => return Some(start.len()),
        };
        clean.push_str(&host[..password]);
        clean.push_str(&self.secret(&host[password..end], depth));
        Some(start.len() + end)
    }

    /// Copies what stands between a name and its value, then the value without its credential.
    /// Returns how much of `after` that was.
    fn after_name(
        &self,
        clean: &mut String,
        before: &str,
        name: &str,
        after: &str,
        depth: usize,
    ) -> usize {
        let Some((gap, value)) = self.value(before, name, after) else {
            return 0;
        };
        clean.push_str(&after[..gap]);
        let rest = &after[gap..];
        let (skipped, end) = match value {
            Value::Structure => return gap + self.structure(clean, rest, depth),
            Value::Quoted(quote) => {
                let inside = &rest[quote.len()..];
                let end = closing_quote(inside, quote).unwrap_or(inside.len());
                (quote.len(), quote.len() + end)
            }
            Value::Element => {
                let blank = rest.len() - rest.trim_start().len();
                match rest[blank..].strip_prefix("<![CDATA[") {
                    Some(inside) => {
                        let end = inside.find("]]>").unwrap_or(inside.len());
                        (blank + 9, blank + 9 + end)
                    }
                    None => (0, rest.find('<').unwrap_or(rest.len())),
                }
            }
            Value::ToLineEnd => (0, self.bare_end(rest, true)),
            Value::Bare => (0, self.bare_end(rest, false)),
        };
        self.pay(end);
        clean.push_str(&rest[..skipped]);
        clean.push_str(&self.secret(&rest[skipped..end], depth));
        gap + end
    }

    /// How long the text between a name and its value is, and how the value is written. `None`
    /// when no value follows.
    fn value<'a>(&self, before: &str, name: &str, after: &'a str) -> Option<(usize, Value<'a>)> {
        if opens_tag(before) {
            return self.opened(after).map(|gap| (gap, Value::Element));
        }
        // `--password hunter2`
        if name.starts_with("--") && after.starts_with(' ') {
            return Some((1, Value::Bare));
        }
        for encoded in ["%22%3A%22", "%22%3a%22"] {
            if after.starts_with(encoded) {
                return Some((encoded.len(), Value::Bare));
            }
        }
        let closing = opening_quote(after).unwrap_or("");
        let mut rest = &after[closing.len()..];
        if !closing.is_empty() {
            // The empty line that a multipart form puts between a name and its value.
            for blank in ["\r\n\r\n", "\n\n"] {
                if rest.starts_with(blank) {
                    return Some((closing.len() + blank.len(), Value::ToLineEnd));
                }
            }
            if let Some(value) = sibling(rest) {
                return Some((
                    after.len() - value.len(),
                    Value::Quoted(opening_quote(value)?),
                ));
            }
            // `<param name="password">hunter2</param>`
            let attribute = before.ends_with("=\"") || before.ends_with("='");
            if attribute && let Some(gap) = self.opened(rest) {
                return Some((closing.len() + gap, Value::Element));
            }
            // `map["password"] = `
            rest = rest.strip_prefix(']').unwrap_or(rest);
        }
        let trimmed = rest.trim_start_matches([' ', '\t']);
        let signs = ["==", "!=", "=>", "=", ":", "%3D", "%3d"];
        let sign = signs.into_iter().find(|sign| trimmed.starts_with(sign));
        // `"password", "hunter2"`. In `password,username`, no value follows.
        let sign =
            sign.or_else(|| (!closing.is_empty() && trimmed.starts_with(',')).then_some(","))?;
        let value = trimmed[sign.len()..].trim_start_matches([' ', '\t']);
        let below = value.trim_start();
        self.pay(value.len() - below.len());
        let gap = |value: &str| after.len() - value.len();
        if let Some(quote) = opening_quote(below) {
            return Some((gap(below), Value::Quoted(quote)));
        }
        if matches!(sign, "==" | "!=" | ",") {
            return None;
        }
        if below.starts_with(['{', '[']) {
            return Some((gap(below), Value::Structure));
        }
        // Cookies and authorizations hold spaces and semicolons.
        let header = name.to_ascii_lowercase();
        let header = header.ends_with("authorization") || header.ends_with("cookie");
        let value_kind = if header && sign == ":" {
            Value::ToLineEnd
        } else {
            Value::Bare
        };
        Some((gap(value), value_kind))
    }

    /// Where the text of an element starts, given what follows its name in the tag.
    fn opened(&self, after: &str) -> Option<usize> {
        let end = after.find(['<', '>']).unwrap_or(after.len());
        self.pay(end);
        let holds_text = after[end..].starts_with('>') && !after[..end].ends_with('/');
        holds_text.then_some(end + 1)
    }

    /// Cleans every value of a JSON object or list, and keeps the names in it.
    fn structure(&self, clean: &mut String, text: &str, depth: usize) -> usize {
        let mut open = 0_usize;
        let mut at = 0;
        while let Some(letter) = text[at..].chars().next() {
            let rest = &text[at..];
            if self.is_out() {
                break;
            }
            self.pay(0);
            if let Some(quote) = opening_quote(rest) {
                let inside = &rest[quote.len()..];
                let end = closing_quote(inside, quote).unwrap_or(inside.len());
                self.pay(end);
                let after = inside[end..].strip_prefix(quote).unwrap_or_default();
                clean.push_str(quote);
                if after.trim_start().starts_with(':') {
                    clean.push_str(&inside[..end]);
                } else {
                    clean.push_str(&self.secret(&inside[..end], depth));
                }
                at = text.len() - after.len();
                if !inside[end..].is_empty() {
                    clean.push_str(quote);
                }
                continue;
            }
            let length = match self.reference(rest) {
                Some(length) => length,
                None => rest
                    .find(|c: char| c.is_whitespace() || ",:{}[]\"'\\".contains(c))
                    .unwrap_or(rest.len()),
            };
            if length > 0 {
                let value = &rest[..length];
                if matches!(value, "true" | "false" | "null") {
                    clean.push_str(value);
                } else {
                    clean.push_str(&self.secret(value, depth));
                }
                at += length;
                continue;
            }
            clean.push(letter);
            at += letter.len_utf8();
            match letter {
                '{' | '[' => open += 1,
                '}' | ']' => open = open.saturating_sub(1),
                _ => {}
            }
            if open == 0 {
                break;
            }
        }
        at
    }

    /// Where a value without quotes stops.
    fn bare_end(&self, value: &str, to_line_end: bool) -> usize {
        let mut at = 0;
        while let Some(letter) = value[at..].chars().next() {
            let rest = &value[at..];
            if self.is_out() {
                break;
            }
            self.pay(0);
            if let Some(length) = self.reference(rest) {
                at += length;
                continue;
            }
            let ends = match letter {
                '\n' | '\r' | '"' | '\'' | '<' => true,
                '\\' => rest.starts_with("\\n") || rest.starts_with("\\\""),
                '%' => rest.starts_with("%26") || rest.starts_with("%22"),
                '&' | ';' | ',' | '}' | ')' | ']' => !to_line_end,
                letter => letter.is_whitespace() && !to_line_end,
            };
            if ends {
                break;
            }
            at += letter.len_utf8();
        }
        at
    }

    pub(super) fn secret(&self, value: &str, depth: usize) -> String {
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
            if self.is_out() {
                break;
            }
            self.pay(0);
            let length = if let Some(length) = self.reference(rest) {
                clean.push_str(&self.in_reference(&rest[..length], true, depth));
                removed = false;
                length
            } else {
                if letter.is_whitespace() {
                    if !removed {
                        clean.push(letter);
                    }
                } else if !removed {
                    clean.push_str(REMOVED);
                    removed = true;
                }
                letter.len_utf8()
            };
            rest = &rest[length..];
        }
        clean
    }

    /// How far the reference at the start of `text` goes, those inside it included.
    pub(super) fn reference(&self, text: &str) -> Option<usize> {
        if !text.starts_with("${") {
            return None;
        }
        let mut open = 0;
        for (at, byte) in text.bytes().enumerate() {
            match byte {
                b'{' => open += 1,
                b'}' => {
                    open -= 1;
                    if open == 0 {
                        self.pay(at);
                        return Some(at + 1);
                    }
                }
                _ => {}
            }
        }
        self.pay(text.len());
        None
    }

    /// Cleans what a reference gives its function. A variable is only a name, so it stays.
    /// `secret` says that the whole is a credential.
    pub(super) fn in_reference(&self, reference: &str, secret: bool, depth: usize) -> String {
        let Some(depth) = depth.checked_sub(1) else {
            return REMOVED.to_owned();
        };
        let call = reference[2..reference.len() - 1]
            .strip_prefix("__")
            .and_then(|call| call.strip_suffix(')'))
            .and_then(|call| call.split_once('('));
        let Some((function, arguments)) = call else {
            return reference.to_owned();
        };
        self.pay(arguments.len());
        // Which argument is the value that a name gets, or falls back to.
        let value_at = match function {
            "V" | "P" | "setProperty" => Some(1),
            "property" => Some(2),
            _ => None,
        };
        let clean = match function {
            "groovy" | "javaScript" | "BeanShell" | "jexl2" | "jexl3" => {
                self.code(arguments, secret, depth)
            }
            // They make their value up, so what they are given isn't one.
            "counter"
            | "Random"
            | "RandomDate"
            | "RandomFromMultipleVars"
            | "time"
            | "timeShift" => arguments.to_owned(),
            _ => {
                let arguments = split(arguments);
                let secret = secret
                    || value_at.is_some() && arguments.first().is_some_and(|n| is_secret_name(n));
                let clean: Vec<String> = arguments
                    .iter()
                    .enumerate()
                    .map(|(at, argument)| {
                        if value_at.is_some_and(|value| value != at) {
                            (*argument).to_owned()
                        } else if secret {
                            self.secret(argument, depth)
                        } else {
                            self.text(argument, Kind::Text, depth)
                        }
                    })
                    .collect();
                clean.join(",")
            }
        };
        format!("${{__{function}({clean})}}")
    }
}

/// The arguments of a function, split at the commas that aren't inside a reference.
fn split(arguments: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut open = 0_usize;
    let mut start = 0;
    let mut escaped = false;
    for (at, letter) in arguments.char_indices() {
        match letter {
            _ if escaped => {}
            '{' => open += 1,
            '}' => open = open.saturating_sub(1),
            ',' if open == 0 => {
                found.push(&arguments[start..at]);
                start = at + 1;
            }
            _ => {}
        }
        escaped = letter == '\\' && !escaped;
    }
    found.push(&arguments[start..]);
    found
}

pub(super) fn in_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.') || byte >= 0x80
}

/// Whether what comes next is the name of an XML tag, as in `<` or `<wsse:`.
fn opens_tag(before: &str) -> bool {
    let before = before.strip_suffix(':').map_or(before, |before| {
        before.trim_end_matches(|letter: char| letter.is_ascii_alphanumeric())
    });
    before.ends_with('<')
}

/// After `"password"`, a value with a name of its own: `"value": "..."` or `value="..."`.
fn sibling(rest: &str) -> Option<&str> {
    let next = rest.trim_start_matches([',', ' ', '\t', '\r', '\n']);
    if next.len() == rest.len() {
        return None;
    }
    let quote = opening_quote(next).unwrap_or("");
    let next = next[quote.len()..].strip_prefix("value")?;
    let next = next.strip_prefix(quote)?.trim_start();
    let value = next.strip_prefix([':', '='])?.trim_start();
    opening_quote(value).map(|_| value)
}

/// A quote, also when it is escaped inside another text.
fn opening_quote(text: &str) -> Option<&str> {
    ["\\\"", "\\'", "\"", "'"]
        .into_iter()
        .find(|quote| text.starts_with(quote))
        .map(|quote| &text[..quote.len()])
}

pub(super) fn closing_quote(text: &str, quote: &str) -> Option<usize> {
    if quote.len() == 2 {
        return text.find(quote);
    }
    let mut escaped = false;
    text.char_indices().find_map(|(at, letter)| {
        let closes = !escaped && text[at..].starts_with(quote);
        escaped = !escaped && letter == '\\';
        closes.then_some(at)
    })
}

/// A credential that shows what it is without a name: `Bearer ...`, or a JSON web token.
pub(super) fn bare_credential(word: &str, after: &str) -> Option<usize> {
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

#[cfg(test)]
mod tests {
    use super::{Kind, clean, clean_secret};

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
                "Basic ${__base64Encode(${user}«removed»)}",
            ),
            ("${__P(password)}", "${__P(password)}"),
            ("${__P(password,)}", "${__P(password,)}"),
            ("${__P(password,hunter2)}", "${__P(password,«removed»)}"),
            ("${__V(token_${n})}", "${__V(token_${n})}"),
            (
                "Bearer ${__groovy(vars.get('token'))}",
                "Bearer ${__groovy(vars.get('token'))}",
            ),
            ("${unclosed hunter2", "«removed»"),
        ] {
            assert_eq!(clean_secret(value), clean, "{value}");
        }
    }

    #[test]
    fn texts() {
        for (text, expected) in [
            (
                r#"{"user":"ann","password":"hunter2"}"#,
                r#"{"user":"ann","password":"«removed»"}"#,
            ),
            (
                r#"{"password" : "a\"b", "x": 1}"#,
                r#"{"password" : "«removed»", "x": 1}"#,
            ),
            (
                "{\"password\":\n  \"hunter2\"}",
                "{\"password\":\n  \"«removed»\"}",
            ),
            (
                r#"{"password":{"value":"hunter2","n":7,"ok":true},"x":"y"}"#,
                r#"{"password":{"value":"«removed»","n":«removed»,"ok":true},"x":"y"}"#,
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
            ("max_tokens=100&x=1", "max_tokens=100&x=1"),
            ("/pay?key=abc123&x=1", "/pay?key=«removed»&x=1"),
            (
                "/x?p=${__P(password,hunter2)}",
                "/x?p=${__P(password,«removed»)}",
            ),
            (
                "${__setProperty(token,hunter2)}",
                "${__setProperty(token,«removed»)}",
            ),
            ("${__P(threads,10)}", "${__P(threads,10)}"),
            ("a%26password%3Dhunter2%26x", "a%26password%3D«removed»%26x"),
            (
                "%7B%22password%22%3A%22hunter2%22%7D",
                "%7B%22password%22%3A%22«removed»%22%7D",
            ),
            ("/pay?api_key=abc123#top", "/pay?api_key=«removed»"),
            (
                "<password>a &b</password>",
                "<password>«removed»</password>",
            ),
            (
                "<password>\n  hunter2\n</password>",
                "<password>\n  «removed»</password>",
            ),
            (
                "<password><![CDATA[hunter2]]></password>",
                "<password><![CDATA[«removed»]]></password>",
            ),
            (
                r#"<param name="password">hunter2</param><b>x</b>"#,
                r#"<param name="password">«removed»</param><b>x</b>"#,
            ),
            (
                "<tokenRequest>\n<id>5</id></tokenRequest>",
                "<tokenRequest>\n<id>5</id></tokenRequest>",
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
                "https://ghp0123456789abcdef@shop.example.test",
                "https://«removed»@shop.example.test",
            ),
            (
                "jdbc:oracle:thin:ann/hunter2@//db.example.test/x",
                "jdbc:oracle:thin:ann/«removed»@//db.example.test/x",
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
            ("run --password hunter2 -v", "run --password «removed» -v"),
            ("password,username", "password,username"),
            ("The token expired", "The token expired"),
        ] {
            assert_eq!(clean(text, Kind::Text), expected, "{text}");
        }
    }

    #[test]
    fn private_keys() {
        let line = |word: &str, kind: &str| format!("-----{word} {kind}-----");
        let (begin, end) = (
            line("BEGIN", "RSA PRIVATE KEY"),
            line("END", "RSA PRIVATE KEY"),
        );
        let public = line("BEGIN", "PUBLIC KEY");
        for (text, expected) in [
            (format!("{begin}\nabc\n{end} x"), "«removed» x"),
            (
                format!(r#"{{"k":"\n{begin}\nabc"}}"#),
                r#"{"k":"\n«removed»"#,
            ),
            (format!("{public}\nabc"), public.as_str()),
        ] {
            let clean = clean(&text, Kind::Text);
            assert!(clean.starts_with(expected), "{clean}");
            assert_eq!(clean.contains("abc"), text.starts_with(&public), "{clean}");
        }
    }

    #[test]
    fn names_of_elements() {
        for (name, expected) in [
            ("T05_Reset password: step 2", "T05_Reset password: step 2"),
            ("Get token = OK", "Get token = OK"),
            ("GET /x?token=abc&y=1", "GET /x?token=«removed»&y=1"),
            ("GET /x?token=${token}", "GET /x?token=${token}"),
        ] {
            assert_eq!(clean(name, Kind::Name), expected, "{name}");
        }
    }

    #[test]
    fn patterns_stay() {
        for pattern in [
            r#""access_token":"(.+?)""#,
            r#"name="csrf_token" value="(.+?)""#,
            "$.password",
        ] {
            assert_eq!(clean(pattern, Kind::Pattern), pattern);
        }
    }

    #[test]
    fn no_text_takes_forever() {
        for piece in [
            "${",
            "${__a(",
            "password=",
            "\"password\":[",
            "<password",
            "-----BEGIN PRIVATE KEY-----\n",
            "\"token\", ",
            "://a",
            "(\"token\"",
        ] {
            let text = piece.repeat(200_000 / piece.len());
            let started = std::time::Instant::now();
            for kind in [Kind::Text, Kind::Code] {
                clean(&text, kind);
            }
            clean_secret(&text);
            assert!(started.elapsed().as_secs() < 30, "{piece}");
        }
    }
}
