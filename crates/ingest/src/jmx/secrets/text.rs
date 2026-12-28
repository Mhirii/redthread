//! Finds credentials in any text: a body, an address, a header, a comment.

use std::borrow::Cow;
use std::cell::Cell;

use super::super::references::end_of_reference;
use super::REMOVED;
use super::names::{is_secret_name, is_secret_setting};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Text,
    /// Of an element. The results repeat it, so only what is surely a credential goes.
    Name,
    /// What to look for in a response. It holds the names of credentials, not their values.
    Pattern,
    /// What a response must hold: text, or a pattern in the place of a value.
    Check,
    Code,
}

/// How far from a value its name is looked for.
const FAR: usize = 1_000;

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
    /// Between two tags, which are `escaped` in XML that stands as text inside other XML. A plain
    /// one can hold `&lt;` as part of its value.
    Element {
        escaped: bool,
    },
    /// A JSON object or list.
    Structure,
    ToLineEnd,
    Bare,
}

/// `/cart;jsessionid=1A2B?item=5`
fn is_session_in_path(before: &str, name: &str) -> bool {
    before.ends_with(';') && name.eq_ignore_ascii_case("jsessionid")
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
            if let Some(length) = bare_credential(word, after, kind == Kind::Name) {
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
                Kind::Name => in_query || is_session_in_path(before, word),
                Kind::Pattern => false,
                Kind::Text | Kind::Check | Kind::Code => true,
            };
            let secret = is_secret_setting(word)
                || in_query && word.eq_ignore_ascii_case("key")
                || word.eq_ignore_ascii_case("value") && self.is_value_of_secret(before, after);
            if looked_for && secret {
                at += self.after_name(&mut clean, before, word, after, kind, depth);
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
        } else if rest.starts_with(":\\/\\/") {
            // Inside JSON.
            (":\\/\\/", ':')
        } else {
            // `jdbc:oracle:thin:ann/password@host`
            let driver = rest.strip_prefix(ORACLE)?.find(':')?;
            (&rest[..ORACLE.len() + driver + 1], '/')
        };
        let after = &rest[start.len()..];
        let ends = |letter: char| match letter {
            '?' | '#' | ' ' | '\n' | '"' | '\'' | '<' => true,
            '/' | '\\' => separator == ':',
            _ => false,
        };
        let host = &after[..after.find(ends).unwrap_or(after.len())];
        self.pay(host.len());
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
        kind: Kind,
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
                if kind == Kind::Check && is_pattern(inside) {
                    return gap;
                }
                let end = self.closing_quote(inside, quote).unwrap_or(inside.len());
                (quote.len(), quote.len() + end)
            }
            Value::Element { escaped } => {
                let blank = rest.len() - rest.trim_start().len();
                let (data, data_end, end): (_, &[&str], &[&str]) = if escaped {
                    ("&lt;![CDATA[", &["]]&gt;", "]]>"], &["&lt;", "<"])
                } else {
                    ("<![CDATA[", &["]]>"], &["<"])
                };
                if rest[blank..].starts_with(data) {
                    let start = blank + data.len();
                    (start, start + next_of(&rest[start..], data_end))
                } else {
                    (0, next_of(rest, end))
                }
            }
            Value::ToLineEnd => (0, self.line_end(rest)),
            Value::Bare if kind == Kind::Check && is_pattern(rest) => return gap,
            Value::Bare => {
                let end = self.bare_end(rest, after[..gap].contains('%'));
                if matches!(&rest[..end], "true" | "false" | "null") {
                    clean.push_str(&rest[..end]);
                    return gap + end;
                }
                let query = rest[..end]
                    .find('?')
                    .filter(|_| is_session_in_path(before, name));
                (0, query.unwrap_or(end))
            }
        };
        self.pay(end);
        clean.push_str(&rest[..skipped]);
        clean.push_str(&self.secret(&rest[skipped..end], depth));
        gap + end
    }

    /// How long the text between a name and its value is, and how the value is written. `None`
    /// when no value follows.
    fn value<'a>(&self, before: &str, name: &str, after: &'a str) -> Option<(usize, Value<'a>)> {
        // `$password: String!` in GraphQL gives a type, and `(SID=...)` names a database.
        if before.ends_with('$') || name == "SID" && before.ends_with('(') {
            return None;
        }
        let prefix = |after: &str| after.starts_with(|c: char| c.is_ascii_alphanumeric());
        let tag = before.strip_suffix('/').unwrap_or(before);
        if (tag.ends_with('<') || tag.ends_with("&lt;"))
            && after.strip_prefix(':').is_some_and(prefix)
        {
            // `<auth:GetStatus/>` or `</auth:Token>`: only the namespace has such a name.
            return None;
        }
        if let Some(escaped) = opens_tag(before)
            && let Some(gap) = self.opened(after, escaped)
        {
            return Some((gap, Value::Element { escaped }));
        }
        // `--password hunter2`
        if name.starts_with("--") && after.starts_with(' ') {
            return Some((1, Value::Bare));
        }
        // JSON in an address: `%22password%22%3A%20%22hunter2%22`
        for encoded in ["%22%3A", "%22%3a"] {
            if let Some(rest) = after.strip_prefix(encoded) {
                let value = rest.trim_start_matches("%20").trim_start_matches('+');
                self.pay(rest.len() - value.len());
                if value.starts_with("%7B") || value.starts_with("%5B") {
                    return None;
                }
                let value = value.strip_prefix("%22").unwrap_or(value);
                return Some((after.len() - value.len(), Value::Bare));
            }
        }
        let closing = opening_quote(after).unwrap_or("");
        let mut rest = &after[closing.len()..];
        if !closing.is_empty() {
            if let Some(gap) = multipart(rest) {
                return Some((closing.len() + gap, Value::ToLineEnd));
            }
            // `<param name="password">hunter2</param>`
            let attribute = before
                .strip_suffix(closing)
                .is_some_and(|before| before.ends_with('='));
            if attribute {
                let before = near(before);
                let plain = before.rfind('<');
                let escaped = before.rfind("&lt;");
                self.pay(before.len() - plain.max(escaped).unwrap_or(0));
                let escaped = escaped > plain;
                // `<input name="password" value="hunter2">` is left to the name `value`.
                if let Some(gap) = self.opened(rest, escaped)
                    && !rest[..gap].contains("value=")
                {
                    return Some((closing.len() + gap, Value::Element { escaped }));
                }
            }
        }
        // `map["password"] = `, and `user[password]=` in a form.
        for bracket in ["]", "%5D", "%5d"] {
            rest = rest.strip_prefix(bracket).unwrap_or(rest);
        }
        // `password[]=`, `password[0]=` and `password[first]=`.
        for _ in 0..3 {
            let Some(next) = after_index(rest) else {
                break;
            };
            self.pay(rest.len() - next.len());
            rest = next;
        }
        let trimmed = rest.trim_start_matches([' ', '\t']);
        let signs = ["==", "!=", "=>", "=", ":", "%3D", "%3d"];
        let sign = signs.into_iter().find(|sign| trimmed.starts_with(sign))?;
        let value = trimmed[sign.len()..].trim_start_matches([' ', '\t']);
        let below = value.trim_start();
        self.pay(value.len() - below.len());
        let gap = |value: &str| after.len() - value.len();
        if let Some(quote) = opening_quote(below) {
            return Some((gap(below), Value::Quoted(quote)));
        }
        if matches!(sign, "==" | "!=") {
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
    fn opened(&self, after: &str, escaped: bool) -> Option<usize> {
        // `>` is often left as it is in escaped XML.
        let marks: &[&str] = if escaped {
            &["<", "&lt;", ">", "&gt;"]
        } else {
            &["<", ">"]
        };
        let end = next_of(after, marks);
        self.pay(end);
        let close = [">", "&gt;"]
            .into_iter()
            .find(|close| after[end..].starts_with(close))?;
        (!after[..end].ends_with('/')).then_some(end + close.len())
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
                let end = self.closing_quote(inside, quote).unwrap_or(inside.len());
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

    fn line_end(&self, value: &str) -> usize {
        let ends = ["\n", "\r", "\"", "'", "<", "\\n", "\\\"", "\\\\\\\""];
        self.skip(value, |rest| ends.iter().any(|end| rest.starts_with(end)))
    }

    /// Where a value without quotes stops. `encoded` says that it is inside an encoded text, so
    /// that `%26` is a separator there and a part of the value elsewhere.
    fn bare_end(&self, value: &str, encoded: bool) -> usize {
        let ends = ["&", "\"", "'", "<", "\\n", "\\\"", "\\\\\\\""];
        let ends_encoded = ["%26", "%22", "%7D", "%2C"];
        self.skip(value, |rest| {
            rest.starts_with(char::is_whitespace)
                || ends.iter().any(|end| rest.starts_with(end))
                || encoded && ends_encoded.iter().any(|end| rest.starts_with(end))
                || rest.starts_with([';', ',', '}', ')', ']']) && self.starts_anew(&rest[1..])
        })
    }

    /// Whether what follows a separator isn't more of the same value: `, user=ann` or `}`, and
    /// not the end of `Pa)ssword`.
    fn starts_anew(&self, after: &str) -> bool {
        let length = after.bytes().take_while(|byte| in_name(*byte)).count();
        self.pay(length);
        length == 0 && !after.starts_with(['!', '%', '*', '+', '@', '^', '~'])
            || after[length..].starts_with(['=', ':'])
    }

    fn skip(&self, value: &str, ends: impl Fn(&str) -> bool) -> usize {
        let mut at = 0;
        while let Some(letter) = value[at..].chars().next() {
            let rest = &value[at..];
            if self.is_out() {
                break;
            }
            self.pay(0);
            if let Some(length) = self.reference(rest) {
                at += length;
            } else if ends(rest) {
                break;
            } else {
                at += letter.len_utf8();
            }
        }
        at
    }

    /// The end of a text in quotes. A reference can hold the same quotes.
    pub(super) fn closing_quote(&self, text: &str, quote: &str) -> Option<usize> {
        let mut at = 0;
        while let Some(letter) = text[at..].chars().next() {
            let rest = &text[at..];
            self.pay(0);
            if self.is_out() {
                return None;
            }
            if rest.starts_with(quote) {
                return Some(at);
            }
            at += match self.reference(rest) {
                Some(length) => length,
                // One level deeper, a quote or a backslash inside the value.
                None if quote == "\\\""
                    && (rest.starts_with("\\\\\\\"") || rest.starts_with("\\\\\\\\")) =>
                {
                    4
                }
                None if letter == '\\' && !quote.starts_with('\\') => {
                    1 + rest[1..].chars().next().map_or(0, char::len_utf8)
                }
                None => letter.len_utf8(),
            };
        }
        None
    }

    /// Whether a `value` belongs to an object with the name of a credential:
    /// `{"value":"...","name":"password"}`, `<add key="password" value="..."/>` or
    /// `<name>password</name><value>...</value>`.
    fn is_value_of_secret(&self, before: &str, after: &str) -> bool {
        let before = near(before);
        self.pay(before.len());
        if self.names_secret(before, after) {
            return true;
        }
        if !before.contains('&') {
            return false;
        }
        let after = &after[..after.floor_char_boundary(FAR)];
        self.names_secret(&unescaped(before), &unescaped(after))
    }

    fn names_secret(&self, before: &str, after: &str) -> bool {
        const NAMES: [&str; 5] = ["name", "key", "id", "field", "param"];
        if opens_tag(before) == Some(false) {
            let sibling = before.rsplit_once('<').map_or("", |(sibling, _)| sibling);
            return sibling
                .trim_end()
                .rsplit_once("</")
                .and_then(|(content, _)| content.rsplit_once('>'))
                .is_some_and(|(_, name)| is_secret_name(name.trim()));
        }
        let start = before
            .rmatch_indices(['{', '<'])
            .find(|&(at, _)| !before[..at].ends_with('$'))
            .map(|(at, _)| at);
        let Some(start) = start else {
            return false;
        };
        let end = self.skip(after, |rest| {
            rest.starts_with(['}', '>']) || after.len() - rest.len() > FAR
        });
        [&before[start..], &after[..end]].into_iter().any(|part| {
            NAMES.iter().any(|name| {
                part.match_indices(name).any(|(at, _)| {
                    let whole = !part[..at].ends_with(|letter: char| letter.is_alphanumeric());
                    let rest = &part[at + name.len()..];
                    let rest = rest.trim_start_matches(['"', '\'', '\\']).trim_start();
                    let Some(rest) = rest.strip_prefix([':', '=']) else {
                        return false;
                    };
                    let given = rest.trim_start().trim_start_matches(['"', '\'', '\\']);
                    let length = given.bytes().take_while(|byte| in_name(*byte)).count();
                    whole && is_secret_name(&given[..length])
                })
            })
        })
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
        let inside = text.strip_prefix("${")?;
        if inside.starts_with("__") {
            let end = end_of_reference(inside);
            self.pay(end.unwrap_or(text.len()));
            return end.map(|end| end + 3);
        }
        // Groovy's own can hold any code.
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

    /// Cleans what a reference gives its function, and code or a default value in a script's own
    /// `${...}`. A variable is only a name, so it stays.
    /// `secret` says that the whole is a credential.
    pub(super) fn in_reference(&self, reference: &str, secret: bool, depth: usize) -> String {
        let Some(depth) = depth.checked_sub(1) else {
            return REMOVED.to_owned();
        };
        let inside = &reference[2..reference.len() - 1];
        let call = inside
            .strip_prefix("__")
            .and_then(|call| call.split_once('('));
        let Some((function, arguments)) = call else {
            return format!("${{{}}}", self.in_own(inside, secret, depth));
        };
        // JMeter runs it without its last `)` too, or with more after it.
        let (arguments, end) = match arguments.strip_suffix(')') {
            Some(arguments) => (arguments, ")"),
            None => (arguments, ""),
        };
        self.pay(arguments.len());
        // Which arguments can be a credential: the value that a name gets or falls back to, or
        // what is worked on. None listed means any.
        let (named, values): (bool, &[usize]) = match function {
            "V" | "P" | "setProperty" => (true, &[1]),
            "property" | "env" => (true, &[2]),
            "digest" => (false, &[1, 2]),
            "changeCase" => (false, &[0]),
            _ => (false, &[]),
        };
        let clean = match function {
            "groovy" | "javaScript" | "BeanShell" | "jexl2" | "jexl3" => {
                self.code(arguments, secret, depth)
            }
            // They make their value up or read it, so what they are given isn't one.
            "evalVar"
            | "CSVRead"
            | "FileToString"
            | "RandomString"
            | "StringFromFile"
            | "UUID"
            | "counter"
            | "Random"
            | "RandomDate"
            | "RandomFromMultipleVars"
            | "time"
            | "timeShift" => arguments.to_owned(),
            _ => {
                let arguments = split(arguments);
                let secret =
                    secret || named && arguments.first().is_some_and(|n| is_secret_name(n));
                let clean: Vec<String> = arguments
                    .iter()
                    .enumerate()
                    .map(|(at, argument)| {
                        if !values.is_empty() && !values.contains(&at) {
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
        format!("${{__{function}({clean}{end}}}")
    }

    /// A name, a name with a default value as in `${DB_PASSWORD:-abc}`, or code.
    fn in_own(&self, inside: &str, secret: bool, depth: usize) -> String {
        self.pay(inside.len());
        if inside.contains(['"', '\'', '(', '/', '`']) && !inside.contains("://") {
            return self.code(inside, secret, depth);
        }
        match inside.split_once(':') {
            Some((name, value)) if secret || is_secret_name(name) => {
                let sign = if value.starts_with('-') { "-" } else { "" };
                let value = self.secret(&value[sign.len()..], depth);
                format!("{name}:{sign}{value}")
            }
            Some(_) => self.text(inside, Kind::Text, depth),
            None => inside.to_owned(),
        }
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

/// The last part of what comes before a value, where its name is looked for.
fn near(before: &str) -> &str {
    &before[before.ceil_char_boundary(before.len().saturating_sub(FAR))..]
}

/// Whether what comes next is the name of an XML tag, as in `<` or `<wsse:`, and if so, whether
/// the tag is escaped, as in `&lt;`.
fn opens_tag(before: &str) -> Option<bool> {
    let before = before.strip_suffix(':').map_or(before, |before| {
        before.trim_end_matches(|letter: char| letter.is_alphanumeric() || "-_.".contains(letter))
    });
    if before.ends_with('<') {
        Some(false)
    } else {
        before.ends_with("&lt;").then_some(true)
    }
}

/// Where the first of these starts, or the end of the text.
fn next_of(text: &str, marks: &[&str]) -> usize {
    text.char_indices()
        .map(|(at, _)| at)
        .find(|&at| marks.iter().any(|mark| text[at..].starts_with(mark)))
        .unwrap_or(text.len())
}

/// XML that stands as text inside other XML, as it was.
fn unescaped(text: &str) -> String {
    let text = text.replace("&lt;", "<").replace("&gt;", ">");
    text.replace("&quot;", "\"").replace("&apos;", "'")
}

/// After `name="password"` in a multipart form, the headers of the part and an empty line.
fn multipart(rest: &str) -> Option<usize> {
    let line_break = |text: &str| {
        ["\r\n", "\n"]
            .into_iter()
            .find(|b| text.starts_with(b))
            .map(str::len)
    };
    let mut at = 0;
    for _ in 0..5 {
        at += line_break(&rest[at..])?;
        if let Some(length) = line_break(&rest[at..]) {
            return Some(at + length);
        }
        if !rest[at..].starts_with("Content-") {
            return None;
        }
        at += rest[at..].find(['\r', '\n'])?;
    }
    None
}

/// What follows an index: the `[]` of `password[]=`, `[0]` or `[first]`.
fn after_index(text: &str) -> Option<&str> {
    [("[", "]"), ("%5B", "%5D"), ("%5b", "%5d")]
        .into_iter()
        .find_map(|(open, close)| {
            text.strip_prefix(open)?
                .trim_start_matches(|letter: char| u8::try_from(letter).is_ok_and(in_name))
                .strip_prefix(close)
        })
}

/// A regular expression in the place of a value: `"access_token":"[^"]+"`.
fn is_pattern(value: &str) -> bool {
    let starts = [
        "(?", "[^", "[A-", "[a-", "[0-", "[\\", "(.", "([", "(\\", ".*", ".+", ".{", "\\w", "\\d",
        "\\s", "\\S",
    ];
    starts.iter().any(|start| value.starts_with(start))
}

/// A quote, also when it is escaped inside another text.
fn opening_quote(text: &str) -> Option<&str> {
    let quotes = [
        "\"\"\"",
        "\\\"\\\"\\\"",
        "\\\\\\\"",
        "\\\"",
        "\\'",
        "\"",
        "'",
        "&quot;",
        "&apos;",
    ];
    quotes
        .into_iter()
        .find(|quote| text.starts_with(quote))
        .map(|quote| &text[..quote.len()])
}

/// A credential that shows what it is without a name: `Bearer ...`, `Basic ...`, or a JSON web
/// token. `strict` is for names, which are mostly plain words.
pub(super) fn bare_credential(word: &str, after: &str, strict: bool) -> Option<usize> {
    if word.starts_with("eyJ") && word.contains('.') && word.len() > 20 {
        return Some(0);
    }
    let value = after.strip_prefix(' ')?;
    let length = value
        .bytes()
        .take_while(|byte| in_name(*byte) || matches!(byte, b'+' | b'/' | b'=' | b'~'))
        .count();
    let value = &value[..length];
    let is = if word.eq_ignore_ascii_case("basic") {
        is_login(value)
    } else {
        // "Bearer Authentication" is just English.
        let least = if strict { 16 } else { 8 };
        let looks = value.bytes().any(|byte| byte.is_ascii_digit()) || length >= 24;
        word.eq_ignore_ascii_case("bearer") && length >= least && looks
    };
    is.then_some(1 + length)
}

/// Whether it is `user:password` in base64.
fn is_login(value: &str) -> bool {
    let mut bits = 0_u32;
    let mut held = 0;
    let mut colon = false;
    for byte in value.trim_end_matches('=').bytes() {
        let six = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return false,
        };
        bits = bits << 6 | u32::from(six);
        held += 6;
        if held >= 8 {
            held -= 8;
            let letter = bits >> held & 0xff;
            if letter < 0x20 {
                return false;
            }
            colon |= letter == u32::from(b':');
        }
    }
    colon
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
            ("${__evalVar(password)}", "${__evalVar(password)}"),
            (
                "${__changeCase(${password},UPPER,)}",
                "${__changeCase(${password},UPPER,)}",
            ),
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
            (
                r#"{"grant_type":"password","username":"ann","password":"hunter2"}"#,
                r#"{"grant_type":"password","username":"ann","password":"«removed»"}"#,
            ),
            (
                r#"{"fields":["password","email"],"type":"token","id":5}"#,
                r#"{"fields":["password","email"],"type":"token","id":5}"#,
            ),
            (
                r#"{"password":"${__groovy(vars.get("pwd"))}"}"#,
                r#"{"password":"${__groovy(vars.get("pwd"))}"}"#,
            ),
            (
                r#"{"password":"${__CSVRead(users.csv,1)}"}"#,
                r#"{"password":"${__CSVRead(users.csv,1)}"}"#,
            ),
            (
                "signature=${__digest(SHA-256,hunter2,,,sigVar)}",
                "signature=${__digest(SHA-256,«removed»,,,sigVar)}",
            ),
            ("password=P%26ss&x=1", "password=«removed»&x=1"),
            ("password=Pa)ss&x=1", "password=«removed»&x=1"),
            ("password=ab;cd,ef;user=ann", "password=«removed»;user=ann"),
            ("{user=ann, password=ab}", "{user=ann, password=«removed»}"),
            ("(password=ab)(SID=ORCL)", "(password=«removed»)(SID=ORCL)"),
            ("user[password]=hunter2&x=1", "user[password]=«removed»&x=1"),
            ("password[]=hunter2&x=1", "password[]=«removed»&x=1"),
            (
                "form[newPassword][first]=hunter2&x=1",
                "form[newPassword][first]=«removed»&x=1",
            ),
            (
                "form%5BnewPassword%5D%5Bfirst%5D=hunter2&x=1",
                "form%5BnewPassword%5D%5Bfirst%5D=«removed»&x=1",
            ),
            (
                "<arg0>&lt;password&gt;hunter2&lt;/password&gt;&lt;x&gt;1&lt;/x&gt;</arg0>",
                "<arg0>&lt;password&gt;«removed»&lt;/password&gt;&lt;x&gt;1&lt;/x&gt;</arg0>",
            ),
            (
                "&lt;ns:Password a=&quot;b&quot;&gt;&lt;![CDATA[hunter2]]&gt;&lt;/ns:Password&gt;",
                "&lt;ns:Password a=&quot;b&quot;&gt;&lt;![CDATA[«removed»]]&gt;&lt;/ns:Password&gt;",
            ),
            (
                "{&quot;password&quot;:&quot;hunter2&quot;,&quot;x&quot;:&quot;y&quot;}",
                "{&quot;password&quot;:&quot;«removed»&quot;,&quot;x&quot;:&quot;y&quot;}",
            ),
            (
                "&lt;name&gt;password&lt;/name&gt;&lt;value&gt;hunter2&lt;/value&gt;",
                "&lt;name&gt;password&lt;/name&gt;&lt;value&gt;«removed»&lt;/value&gt;",
            ),
            (
                "&lt;add key=&quot;password&quot; value=&quot;hunter2&quot;/&gt;",
                "&lt;add key=&quot;password&quot; value=&quot;«removed»&quot;/&gt;",
            ),
            (
                "&lt;add key=&quot;a&quot; value=&quot;1&quot;/&gt;&lt;add key=&quot;token&quot;/&gt;",
                "&lt;add key=&quot;a&quot; value=&quot;1&quot;/&gt;&lt;add key=&quot;token&quot;/&gt;",
            ),
            (
                "&lt;param name=&quot;password&quot;&gt;hunter2&lt;/param&gt;",
                "&lt;param name=&quot;password&quot;&gt;«removed»&lt;/param&gt;",
            ),
            (
                "q=%7B%22password%22%3A%20%22hunter2%22%2C%22x%22%3A1%7D",
                "q=%7B%22password%22%3A%20%22«removed»%22%2C%22x%22%3A1%7D",
            ),
            ("q=%7B%22pwd%22%3A1234%7D", "q=%7B%22pwd%22%3A«removed»%7D"),
            (
                r#"{\\\"password\\\":\\\"hunter2\\\",\\\"x\\\":1}"#,
                r#"{\\\"password\\\":\\\"«removed»\\\",\\\"x\\\":1}"#,
            ),
            (
                r#"{\"password\":\"a\\\"b\",\"x\":1}"#,
                r#"{\"password\":\"«removed»\",\"x\":1}"#,
            ),
            (
                r#"{"resetPassword":true,"mfaToken":null,"pwd":"x"}"#,
                r#"{"resetPassword":true,"mfaToken":null,"pwd":"«removed»"}"#,
            ),
            // An escaped mark inside a plain value is a part of it.
            (
                "<password>P&lt;ssw0rd&gt;</password>",
                "<password>«removed»</password>",
            ),
            (
                "<password><![CDATA[hunt]]&gt;er2]]></password>",
                "<password><![CDATA[«removed»]]></password>",
            ),
            (
                r#"<password hint="at least &lt;8&gt;">hunter2</password>"#,
                r#"<password hint="at least &lt;8&gt;">«removed»</password>"#,
            ),
            (
                r#"{"name":"password","label":"&lt;b&gt;Pass&lt;/b&gt;","value":"hunter2"}"#,
                r#"{"name":"password","label":"&lt;b&gt;Pass&lt;/b&gt;","value":"«removed»"}"#,
            ),
            (
                r#"<add key="password" value="hunt&gt;er2"/>"#,
                r#"<add key="password" value="«removed»"/>"#,
            ),
            (
                r#"<input name="password" value="hunter2"><b>Hi</b>"#,
                r#"<input name="password" value="«removed»"><b>Hi</b>"#,
            ),
            (
                r#"<add key="password" value="hunter2"></add>"#,
                r#"<add key="password" value="«removed»"></add>"#,
            ),
            (
                "&lt;input name=&quot;password&quot; value=&quot;hunter2&quot;&gt;",
                "&lt;input name=&quot;password&quot; value=&quot;«removed»&quot;&gt;",
            ),
            (
                r#"<![CDATA[&lt;param name="password"&gt;hunter2&lt;/param&gt;]]>"#,
                r#"<![CDATA[&lt;param name="password"&gt;«removed»&lt;/param&gt;]]>"#,
            ),
            ("<auth:GetStatus/>", "<auth:GetStatus/>"),
            (
                "<auth:Token>hunter2</auth:Token>",
                "<auth:Token>«removed»</auth:Token>",
            ),
            ("Cookie: a=&quot;x&quot;; b=hunter2", "Cookie: «removed»"),
            (
                "&lt;password>hunter2&lt;/password>",
                "&lt;password>«removed»&lt;/password>",
            ),
            ("<password=hunter2&x=1", "<password=«removed»&x=1"),
            (
                "/cart;jsessionid=1A2B?item=5",
                "/cart;jsessionid=«removed»?item=5",
            ),
            (
                "password%5B0%5D=hunter2&x=1",
                "password%5B0%5D=«removed»&x=1",
            ),
            (
                "user%5Bpassword%5D=hunter2&x=1",
                "user%5Bpassword%5D=«removed»&x=1",
            ),
            (
                "<soap-env:Password>hunter2</soap-env:Password>",
                "<soap-env:Password>«removed»</soap-env:Password>",
            ),
            (
                "login(password: \"\"\"hunter2\"\"\", x: 1)",
                "login(password: \"\"\"«removed»\"\"\", x: 1)",
            ),
            (
                "query($password: String!) { x }",
                "query($password: String!) { x }",
            ),
            (
                "name=\"password\"\r\nContent-Type: text/plain\r\n\r\nhunter2\r\n--x",
                "name=\"password\"\r\nContent-Type: text/plain\r\n\r\n«removed»\r\n--x",
            ),
            (
                r#"{"name":"password","type":"string","value":"hunter2"}"#,
                r#"{"name":"password","type":"string","value":"«removed»"}"#,
            ),
            (
                r#"{"value":"hunter2${x}","name":"password"},{"name":"a","value":"b"}"#,
                r#"{"value":"«removed»${x}","name":"password"},{"name":"a","value":"b"}"#,
            ),
            (
                "<key>password</key>\n<value>hunter2</value><key>a</key><value>b</value>",
                "<key>password</key>\n<value>«removed»</value><key>a</key><value>b</value>",
            ),
            (
                r#"{"url":"https:\/\/ann:hunter2@shop.example.test"}"#,
                r#"{"url":"https:\/\/ann:«removed»@shop.example.test"}"#,
            ),
            ("Basic Authentication", "Basic Authentication"),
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
            ("Basic Checkout-Flow", "Basic Checkout-Flow"),
            ("01 Bearer Authentication", "01 Bearer Authentication"),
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
    fn checks_keep_their_patterns() {
        for (check, expected) in [
            (r#""access_token":"[^"]+""#, r#""access_token":"[^"]+""#),
            (
                r#""access_token":"(?:[^"]+)""#,
                r#""access_token":"(?:[^"]+)""#,
            ),
            (r#""refresh_token":\w+"#, r#""refresh_token":\w+"#),
            (r#""token":\s*"[^"]+""#, r#""token":\s*"[^"]+""#),
            (r#""token":".{36}""#, r#""token":".{36}""#),
            (r#""password":"hunter2""#, r#""password":"«removed»""#),
        ] {
            assert_eq!(clean(check, Kind::Check), expected);
        }
    }

    #[test]
    fn many_addresses_stay() {
        let all = "https://cdn.example.test/img/1.png,".repeat(3_000);
        assert_eq!(clean(&all, Kind::Text), all);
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
            "{value",
            "password=a;b",
            "'password'='${",
            "\n",
            "\u{b}\n",
            "=\n \n",
            "a/",
            "=/",
            "= /",
            "password[password]",
            "&lt;password",
            "&quot;password&quot;",
            "%22password%22%3A%20%20",
            "&lt;value",
        ] {
            // Looking for the next slash is quick, so only a long text shows it.
            let length = if piece == "a/" { 3_000_000 } else { 200_000 };
            let text = piece.repeat(length / piece.len());
            let started = std::time::Instant::now();
            for kind in [Kind::Text, Kind::Code] {
                clean(&text, kind);
            }
            clean_secret(&text);
            assert!(started.elapsed().as_secs() < 30, "{piece}");
        }
    }
}
