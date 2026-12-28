//! What the code of a script does with JMeter's variables, as far as it can be recognised.
//!
//! Only a plain name counts: `vars.put("token", ...)` and `vars.get("token")`. Any other use of
//! `vars` is a gap, which is never the same as "does nothing".

use std::cell::Cell;

use redthread_ingest::jmx::REMOVED;

/// Code inside a text inside code, and so on.
const DEPTH: usize = 20;
/// Letters looked at for each letter of the code. Quotes that never close are read again and
/// again, and a script made for that could take forever.
const LOOKS: usize = 20;

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Code {
    pub puts: Vec<Put>,
    pub gets: Vec<String>,
    /// It uses variables in a way that isn't recognised.
    pub gap: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Put {
    pub name: String,
    /// It runs each time the script does.
    pub always: bool,
    /// The value is a plain text or number, so it comes from no other variable.
    pub constant: bool,
}

/// `language` is what JMeter calls it. Without one, it is Groovy.
pub(crate) fn read(code: &str, language: &str) -> Code {
    let mut found = Code::default();
    let language = language.trim().to_ascii_lowercase();
    let known = [
        "",
        "groovy",
        "java",
        "beanshell",
        "bsh",
        "javascript",
        "js",
        "ecmascript",
        "nashorn",
        "rhino",
        "jexl",
    ];
    if !known.contains(&language.trim_end_matches(|last: char| last.is_ascii_digit())) {
        // Its texts and comments can look different.
        found.gap = code.contains("vars") || code.contains("ariables");
        return found;
    }
    let looks = Cell::new(code.len().saturating_mul(LOOKS));
    follow(&mut found, Scanner::new(code, 0, &looks), true);
    found.gap |= looks.get() == 0 && !code.is_empty();
    found
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token<'a> {
    Word(&'a str),
    /// A text, and whether Groovy fills in its `${...}`.
    Text(&'a str, bool),
    Sign(char),
}

fn follow(found: &mut Code, scanner: Scanner<'_>, always: bool) {
    let (depth, looks) = (scanner.depth, scanner.looks);
    let tokens: Vec<Token<'_>> = scanner.collect();
    let mut braces = 0_usize;
    let mut always = always;
    for (at, token) in tokens.iter().enumerate() {
        match *token {
            Token::Sign('{') => braces += 1,
            Token::Sign('}') => braces = braces.saturating_sub(1),
            // What follows one of these may not run.
            Token::Word("if" | "else" | "for" | "while" | "switch" | "return" | "throw")
            | Token::Sign('?' | '&' | '|') => always = false,
            Token::Word("vars") => usage(found, &tokens[at + 1..], always && braces == 0),
            // `ctx.variables`, whatever `ctx` is called here.
            Token::Word("getVariables" | "variables") => found.gap = true,
            // `binding["vars"]` and `binding.getVariable("vars")`.
            Token::Text("vars", _)
                if matches!(
                    tokens[..at],
                    [.., Token::Sign('[')] | [.., Token::Word("getVariable"), Token::Sign('(')]
                ) =>
            {
                found.gap = true;
            }
            Token::Text(text, filled) => {
                let parts = if filled {
                    braced(text, depth + 1, looks)
                } else {
                    Parts::whole(text)
                };
                found.gap |= parts.hidden;
                for part in parts.code {
                    let scanner = Scanner::new(part, depth + 1, looks);
                    follow(found, scanner, always && braces == 0);
                }
            }
            _ => {}
        }
    }
}

/// One use of `vars`, given what follows it.
fn usage(found: &mut Code, rest: &[Token<'_>], always: bool) {
    // `vars?.get("a")`
    let rest = rest.strip_prefix(&[Token::Sign('?')]).unwrap_or(rest);
    let [
        Token::Sign('.'),
        Token::Word(method),
        Token::Sign('('),
        arguments @ ..,
    ] = rest
    else {
        found.gap = true;
        return;
    };
    let name = match arguments {
        [Token::Text(name, filled), after, ..] => plain(name, *filled).map(|name| (name, *after)),
        _ => None,
    };
    match (*method, name) {
        ("put" | "putObject", Some((name, Token::Sign(',')))) => found.puts.push(Put {
            name,
            always,
            constant: is_constant(&arguments[2..]),
        }),
        ("get" | "getObject", Some((name, Token::Sign(')')))) => found.gets.push(name),
        ("remove", Some((_, Token::Sign(')')))) | ("getIteration" | "getThreadName", _) => {}
        _ => found.gap = true,
    }
}

/// The name in a text, when it is always the same.
fn plain(name: &str, filled: bool) -> Option<String> {
    let fixed = !name.contains('\\')
        && !name.contains("${")
        && !name.contains(REMOVED)
        && !(filled && name.contains('$'));
    (fixed && !name.is_empty()).then(|| name.to_owned())
}

/// A single text or number, up to the end of the call.
fn is_constant(value: &[Token<'_>]) -> bool {
    match value {
        [Token::Text(text, filled), Token::Sign(')'), ..] => {
            !text.contains("${") && !(*filled && text.contains('$'))
        }
        [Token::Word(word), Token::Sign(')'), ..] => {
            word.starts_with(|first: char| first.is_ascii_digit())
                || matches!(*word, "null" | "true" | "false")
        }
        _ => false,
    }
}

/// A text, taken apart.
#[derive(Default)]
struct Parts<'a> {
    /// Between each `${` and its `}`: `"Bearer ${vars.get('token')}"`.
    code: Vec<&'a str>,
    /// `vars` is used in the rest: `evaluate("vars.put(...)")`, or a quote was read as the wrong
    /// one of a pair. Better a gap too many than a variable nobody hears about.
    hidden: bool,
}

impl<'a> Parts<'a> {
    fn whole(text: &str) -> Self {
        let mut parts = Self::default();
        parts.around(text, false);
        parts
    }

    fn around(&mut self, text: &str, filled: bool) {
        self.hidden |= text.match_indices("vars").any(|(at, word)| {
            let before = text[..at].chars().next_back();
            let after = text[at + word.len()..].chars().next();
            (filled && before == Some('$')) || (after == Some('.') && !before.is_some_and(is_word))
        });
    }
}

fn braced<'a>(text: &'a str, depth: usize, looks: &Cell<usize>) -> Parts<'a> {
    let mut parts = Parts::default();
    let mut rest = text;
    let mut from = 0;
    while let Some(start) = rest[from..].find("${").map(|at| from + at) {
        let code = &rest[start + 2..];
        if let Some(end) = end_of_braces(code, depth, looks) {
            parts.around(&rest[..start], true);
            parts.code.push(&code[..end]);
            rest = &code[end + 1..];
            from = 0;
        } else {
            from = start + 2;
        }
    }
    parts.around(rest, true);
    parts
}

/// Where the `}` is, given what follows its `${`.
fn end_of_braces(code: &str, depth: usize, looks: &Cell<usize>) -> Option<usize> {
    if depth > DEPTH {
        return None;
    }
    let mut scanner = Scanner::new(code, depth, looks);
    let mut open = 0_usize;
    loop {
        match scanner.next()? {
            Token::Sign('{') => open += 1,
            Token::Sign('}') if open == 0 => return Some(scanner.at - 1),
            Token::Sign('}') => open -= 1,
            _ => {}
        }
    }
}

fn is_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_' || letter == '$'
}

struct Scanner<'a> {
    code: &'a str,
    at: usize,
    /// A slash starts a text here. After a value, it divides.
    value_next: bool,
    depth: usize,
    /// How many are left. At 0 everything stops.
    looks: &'a Cell<usize>,
}

impl<'a> Scanner<'a> {
    fn new(code: &'a str, depth: usize, looks: &'a Cell<usize>) -> Self {
        Self {
            code,
            at: 0,
            value_next: true,
            depth,
            looks,
        }
    }

    fn look(&self, count: usize) -> Option<()> {
        self.looks.set(self.looks.get().saturating_sub(count));
        (self.looks.get() > 0).then_some(())
    }

    /// The text up to `end`, which is skipped. Without one, `None`.
    fn until(&mut self, start: usize, end: &str, filled: bool) -> Option<&'a str> {
        let same_line = end.len() == 1;
        let bytes = self.code.as_bytes();
        let mut at = start;
        while at < bytes.len() {
            self.look(1)?;
            if bytes[at..].starts_with(end.as_bytes()) {
                self.at = at + end.len();
                return Some(&self.code[start..at]);
            }
            match bytes[at] {
                b'\\' => at += 2,
                b'\n' if same_line => return None,
                // What is in there can hold the same quotes.
                b'$' if filled && bytes.get(at + 1) == Some(&b'{') => {
                    let code = &self.code[at + 2..];
                    let end = end_of_braces(code, self.depth + 1, self.looks);
                    at += end.map_or(2, |end| end + 3);
                }
                _ => at += 1,
            }
        }
        None
    }

    /// Past a comment, when there is one.
    fn comment(&mut self, rest: &str) -> bool {
        let length = if rest.starts_with("//") || (self.at == 0 && rest.starts_with("#!")) {
            rest.find('\n').unwrap_or(rest.len())
        } else if let Some(inside) = rest.strip_prefix("/*") {
            inside.find("*/").map_or(rest.len(), |end| end + 4)
        } else {
            return false;
        };
        self.at += length;
        true
    }

    fn text(&mut self, rest: &str) -> Option<Token<'a>> {
        let start = self.at;
        for (quote, filled) in [("\"\"\"", true), ("'''", false)] {
            if rest.starts_with(quote)
                && let Some(text) = self.until(start + 3, quote, filled)
            {
                return Some(Token::Text(text, filled));
            }
        }
        if let Some(inside) = rest.strip_prefix("$/") {
            let end = inside.find("/$");
            self.look(end.unwrap_or(rest.len()))?;
            let end = end?;
            self.at = start + end + 4;
            return Some(Token::Text(&self.code[start + 2..start + 2 + end], true));
        }
        let (quote, filled) = match rest.as_bytes()[0] {
            b'"' => ("\"", true),
            b'\'' => ("'", false),
            b'/' if self.value_next => ("/", true),
            _ => return None,
        };
        let text = self.until(start + 1, quote, filled)?;
        Some(Token::Text(text, filled))
    }
}

impl<'a> Iterator for Scanner<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Token<'a>> {
        loop {
            let code = self.code;
            let rest = code.get(self.at..)?;
            let first = rest.chars().next()?;
            self.look(1)?;
            if first.is_whitespace() {
                self.at += first.len_utf8();
                continue;
            }
            if self.comment(rest) {
                continue;
            }
            if let Some(text) = self.text(rest) {
                self.value_next = false;
                return Some(text);
            }
            if is_word(first) {
                let length = rest.find(|one| !is_word(one)).unwrap_or(rest.len());
                self.look(length)?;
                self.at += length;
                let word = &rest[..length];
                self.value_next = matches!(word, "return" | "case" | "in");
                return Some(Token::Word(word));
            }
            self.at += first.len_utf8();
            self.value_next = !matches!(first, ')' | ']' | '}');
            return Some(Token::Sign(first));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Written as `put name`, `maybe name`, `get name` and `gap`. A constant value has an `=`.
    fn shown(code: &str) -> String {
        let found = read(code, "groovy");
        let mut shown = Vec::new();
        for put in &found.puts {
            let kind = if put.always { "put" } else { "maybe" };
            let value = if put.constant { "=" } else { "" };
            shown.push(format!("{kind} {}{value}", put.name));
        }
        shown.extend(found.gets.iter().map(|name| format!("get {name}")));
        if found.gap {
            shown.push("gap".to_owned());
        }
        shown.join(", ")
    }

    #[test]
    fn uses_of_vars() {
        let cases = [
            // Recognised.
            (r#"vars.put("a", x)"#, "put a"),
            (r"vars.put('a', x);", "put a"),
            (r#"vars.put("a", "1")"#, "put a="),
            (r#"vars.put("a", 1)"#, "put a="),
            (r#"vars.put("a", "1" + x)"#, "put a"),
            (r#"vars.put("a", "x$y")"#, "put a"),
            (r#"vars.putObject("a", list)"#, "put a"),
            (r#"vars.get("a")"#, "get a"),
            (r#"vars.getObject("a").size()"#, "get a"),
            (r#"vars?.get("a")"#, "get a"),
            ("vars\n  .put(\n    \"a\", // why\n    x)", "put a"),
            (r#"vars.put("a", vars.get("b"))"#, "put a, get b"),
            (
                r#"vars.put("a", "Bearer ${vars.get('b')}")"#,
                "put a, get b",
            ),
            (
                r#"vars.put("a", "Bearer ${vars.get("b")}")"#,
                "put a, get b",
            ),
            (r#"log.info("a ${"b ${vars.get('c')}"}")"#, "get c"),
            (r#"def x = """one "two" ${vars.get("a")}""""#, "get a"),
            (r#"def x = a / 2; vars.put("b", x / 3)"#, "put b"),
            (
                r#"def m = (text =~ /"id":"(.+?)"/); vars.put("a", m[0][1])"#,
                "put a",
            ),
            (r#"def m = $/"/$; vars.put("a", m)"#, "put a"),
            // Changes nothing that is followed.
            (r#"vars.remove("a")"#, ""),
            ("vars.getIteration()", ""),
            ("def id = ctx.getThreadNum(); prev.setSuccessful(false)", ""),
            (r#"def myvars = 1; log.info("vars")"#, ""),
            (r#"// vars.put("a", x)"#, ""),
            (r#"/* vars.put("a", x) */"#, ""),
            ("#!/usr/bin/env vars\nx()", ""),
            (r#"log.info("http://a.test") // vars.get(x)"#, ""),
            ("", ""),
            // May not run.
            (r#"if (x) vars.put("a", y)"#, "maybe a"),
            (r#"if (x) { return }; vars.put("a", y)"#, "maybe a"),
            (r#"ok && vars.put("a", y)"#, "maybe a"),
            (r#"list.each { vars.put("a", it) }"#, "maybe a"),
            (r#"try { vars.put("a", y) } catch (e) { }"#, "maybe a"),
            (
                r#"vars.put("a", y); if (x) { vars.put("b", y) }"#,
                "put a, maybe b",
            ),
            // Gaps. What is recognised next to one is kept.
            (r#"vars.put("id_$i", x)"#, "gap"),
            (r#"vars.put("id_${i}", x)"#, "gap"),
            (r"vars.put('id_${i}', x)", "gap"),
            (r#"vars.put("id_" + i, x)"#, "gap"),
            (r#"vars.put("a\n", x)"#, "gap"),
            (r#"vars.put("", x)"#, "gap"),
            (r"vars.put(name, x)", "gap"),
            (r"vars.get(name)", "gap"),
            (r#"vars.get("a" + i)"#, "gap"),
            (r"vars.remove(name)", "gap"),
            (r#"vars.put "a", x"#, "gap"),
            (r#"vars["a"] = x"#, "gap"),
            ("vars.putAll(map)", "gap"),
            ("vars.entrySet().each { }", "gap"),
            ("def v = vars", "gap"),
            ("helper.fill(vars)", "gap"),
            (r#"ctx.getVariables().put("a", x)"#, "gap"),
            (r#"ctx.variables.put("a", x)"#, "gap"),
            (r#"ctx?.variables.put("a", x)"#, "gap"),
            (r#"def c = ctx; c.variables.put("a", x)"#, "gap"),
            (r#"ctx.with { variables.put("a", x) }"#, "gap"),
            (r#"binding["vars"].put("a", x)"#, "gap"),
            (r#"binding.getVariable("vars").put("a", x)"#, "gap"),
            (r#"vars.get("«removed»")"#, "gap"),
            (r#"evaluate("vars.put('a', x)")"#, "gap"),
            (r#"log.info("$vars")"#, "gap"),
            (r#"vars.put("a", x); helper.fill(vars)"#, "put a, gap"),
            // Broken code never hides what follows.
            ("def x = \"never closed\n vars.put(\"a\", x)", "put a"),
            (r#"vars.put("a""#, "gap"),
            ("vars", "gap"),
        ];
        for (code, expected) in cases {
            assert_eq!(shown(code), expected, "{code}");
        }
    }

    #[test]
    fn a_language_we_do_not_read_is_a_gap() {
        assert!(read("a // 2; vars.put('a', x)", "jython").gap);
        assert!(!read("a // 2", "jython").gap);
        assert!(!read("vars.put('a', x)", "JavaScript").gap);
        assert!(!read("vars.put('a', x)", "jexl3").gap);
    }

    #[test]
    fn code_made_to_be_slow_is_a_gap() {
        let mut deep = String::from("vars.get(name)");
        for _ in 0..100 {
            deep = format!("\"${{{deep}}}\"");
        }
        let codes = [
            deep,
            "\"${".repeat(100_000),
            "/${\"".repeat(100_000),
            "$/ ".repeat(100_000),
            format!("{}vars.get(name)", "\"${'".repeat(100_000)),
        ];
        for code in codes {
            let start = std::time::Instant::now();
            assert!(read(&code, "").gap, "{}", &code[..20]);
            assert!(start.elapsed().as_secs() < 5, "{}", &code[..20]);
        }
    }
}
