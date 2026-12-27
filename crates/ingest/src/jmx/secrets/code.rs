//! Finds credentials in a script. Only what is in quotes can be one.
//!
//! Once a statement names a credential, the texts after it are taken for its value, except
//! those that name what to read: `password = vars.get("x")`.

use super::REMOVED;
use super::names::{is_secret_name, is_secret_setting};
use super::text::{Cleaner, Kind, bare_credential, in_name};

impl Cleaner {
    /// `secret` says that whatever the script gives is a credential.
    pub(super) fn code(&self, code: &str, secret: bool, depth: usize) -> String {
        let mut clean = String::with_capacity(code.len());
        let mut at = 0;
        let mut named = secret;
        let mut open = 0_usize;
        while let Some(letter) = code[at..].chars().next() {
            if self.is_out() {
                break;
            }
            self.pay(0);
            let rest = &code[at..];
            if let Some(length) = comment(rest) {
                clean.push_str(&self.text(&rest[..length], Kind::Text, depth));
                at += length;
            } else if let Some(length) = self.reference(rest) {
                clean.push_str(&self.in_reference(&rest[..length], named, depth));
                at += length;
            } else if let Some(quote) = quote(rest).or_else(|| slashes(&clean, rest)) {
                let inside = &rest[quote.len()..];
                let end = self
                    .closing_quote(inside, quote)
                    .or_else(|| inside.find('\n'))
                    .unwrap_or(inside.len());
                self.pay(end);
                let text = &inside[..end];
                let is_name = !text.is_empty() && text.bytes().all(in_name) && is_secret_name(text);
                let reads = names_what_to_read(&clean);
                clean.push_str(quote);
                if named && !is_name && !reads {
                    clean.push_str(&self.secret(text, depth));
                } else {
                    clean.push_str(&self.text(text, Kind::Text, depth));
                }
                named |= is_name || ends_with_name(text);
                at += quote.len() + end;
                if code[at..].starts_with(quote) {
                    clean.push_str(quote);
                    at += quote.len();
                }
            } else if letter.is_ascii() && !in_name(letter as u8) {
                match letter {
                    '(' => open += 1,
                    ')' => open = open.saturating_sub(1),
                    ';' | '{' | '}' => {
                        named = secret;
                        open = 0;
                    }
                    '\n' if open == 0 && ends_statement(&clean) => named = secret,
                    _ => {}
                }
                clean.push(letter);
                at += 1;
            } else {
                let length = rest.bytes().take_while(|byte| in_name(*byte)).count();
                let (word, after) = rest.split_at(length);
                if bare_credential(word, after, false) == Some(0) {
                    clean.push_str(REMOVED);
                } else {
                    clean.push_str(word);
                }
                named |= is_secret_setting(word);
                at += length;
            }
        }
        clean
    }
}

fn comment(code: &str) -> Option<usize> {
    if code.starts_with("//") {
        return Some(code.find('\n').unwrap_or(code.len()));
    }
    let inside = code.strip_prefix("/*")?;
    Some(inside.find("*/").map_or(code.len(), |end| end + 4))
}

fn quote(code: &str) -> Option<&'static str> {
    ["\"\"\"", "'''", "\"", "'"]
        .into_iter()
        .find(|quote| code.starts_with(quote))
}

/// Groovy's `/text/`, where a value can stand. Elsewhere a slash divides.
fn slashes(before: &str, code: &str) -> Option<&'static str> {
    let inside = code.strip_prefix('/')?;
    let starts = before
        .trim_end_matches([' ', '\t'])
        .ends_with(['=', '(', ',', ':', '+']);
    // The next slash is where the following look starts, so together they read the script once.
    let end = inside.find(['/', '\n']).filter(|_| starts)?;
    inside[end..].starts_with('/').then_some("/")
}

/// Whether a line break after `before` ends the statement.
fn ends_statement(before: &str) -> bool {
    // Only this line. When it is blank, the break before it has already told.
    let line = before.trim_end_matches(|letter: char| letter != '\n' && letter.is_whitespace());
    !line.ends_with(['\n', '=', '+', ',', '(', '[', '?', ':', '.'])
}

/// Whether the text that comes next is a key or a variable name: `vars.get(`, `json[`.
fn names_what_to_read(before: &str) -> bool {
    let before = before.trim_end_matches([' ', '\t']);
    if before.ends_with('[') {
        return true;
    }
    let Some(before) = before.strip_suffix('(') else {
        return false;
    };
    let name = before
        .rsplit(|letter: char| !letter.is_ascii_alphanumeric() && letter != '_')
        .next()
        .unwrap_or_default();
    ["get", "put", "has", "contains", "remove"]
        .iter()
        .any(|verb| name.starts_with(verb))
}

/// `"/login?password="` or `"Authorization: Bearer "`, joined with the value that follows.
fn ends_with_name(text: &str) -> bool {
    let text = text.trim_end_matches([' ', '"', '\'', '\\']);
    let scheme = |scheme: &str| {
        text.len() >= scheme.len()
            && text.is_char_boundary(text.len() - scheme.len())
            && text[text.len() - scheme.len()..].eq_ignore_ascii_case(scheme)
    };
    if scheme("bearer") || scheme("basic") {
        return true;
    }
    let Some(text) = text.strip_suffix(['=', ':']) else {
        return false;
    };
    let text = text.trim_end_matches([' ', '"', '\'', '\\']);
    let start = text
        .bytes()
        .rposition(|byte| !in_name(byte))
        .map_or(0, |at| at + 1);
    is_secret_name(&text[start..])
}

#[cfg(test)]
mod tests {
    use super::super::text::{Kind, clean};

    #[test]
    fn scripts() {
        for (code, expected) in [
            (
                r#"vars.put("token", "abc")"#,
                r#"vars.put("token", "«removed»")"#,
            ),
            (
                "vars.put(\"token\",\n  \"abc\")\nx = \"abc\"",
                "vars.put(\"token\",\n  \"«removed»\")\nx = \"abc\"",
            ),
            (
                r#"vars.put("token", json.token)"#,
                r#"vars.put("token", json.token)"#,
            ),
            (
                r#"vars.put("token", json["data"]["id"])"#,
                r#"vars.put("token", json["data"]["id"])"#,
            ),
            (
                r#"def password = 'a' + "b""#,
                r#"def password = '«removed»' + "«removed»""#,
            ),
            (
                r#"def password = """hunter2""""#,
                r#"def password = """«removed»""""#,
            ),
            (
                r#"def password = new String("hunter2")"#,
                r#"def password = new String("«removed»")"#,
            ),
            (
                r#"req.setPassword("hunter2")"#,
                r#"req.setPassword("«removed»")"#,
            ),
            (
                r#"new UsernamePasswordCredentials("ann", "hunter2")"#,
                r#"new UsernamePasswordCredentials("«removed»", "«removed»")"#,
            ),
            (
                "def token = vars.get('t') ?: 'hunter2'",
                "def token = vars.get('t') ?: '«removed»'",
            ),
            (
                r#"get("/x?password=" + "hunter2")"#,
                r#"get("/x?password=" + "«removed»")"#,
            ),
            (
                r#"get("/x?token=" + vars.get("token"))"#,
                r#"get("/x?token=" + vars.get("token"))"#,
            ),
            (
                r#"password = vars.get("x"); vars.put("userId", "7")"#,
                r#"password = vars.get("x"); vars.put("userId", "7")"#,
            ),
            (r#"map["secret"] = "abc""#, r#"map["secret"] = "«removed»""#),
            (
                r#"post("user=a&password=hunter2")"#,
                r#"post("user=a&password=«removed»")"#,
            ),
            (
                r#"post("{\"password\":\"hunter2\"}")"#,
                r#"post("{\"password\":\"«removed»\"}")"#,
            ),
            (
                "def password = /hunter2/\nx = 4 / 2 / 1",
                "def password = /«removed»/\nx = 4 / 2 / 1",
            ),
            (
                "def password =\n  'hunter2'\nx = 'y'",
                "def password =\n  '«removed»'\nx = 'y'",
            ),
            (
                r#"def password = "${vars.get("x")}hunter2""#,
                r#"def password = "${vars.get("x")}«removed»""#,
            ),
            (
                "// password: hunter2\ndef a = 'b'",
                "// password: «removed»\ndef a = 'b'",
            ),
            (
                r#"if (token == "abc") {}"#,
                r#"if (token == "«removed»") {}"#,
            ),
            (
                r#"if (token == null) { vars.put("ok", "no") }"#,
                r#"if (token == null) { vars.put("ok", "no") }"#,
            ),
        ] {
            assert_eq!(clean(code, Kind::Code), expected, "{code}");
        }
    }
}
