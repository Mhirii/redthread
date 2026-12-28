//! What each request reads and sets, on small scripts and on the one that JMeter ran.

mod common;

use std::collections::BTreeMap;

use common::{controller, element, group, jmx, module, paths, read, script};
use redthread_core::{ElementId, ScriptGap};
use redthread_script::{ProblemKind, Script, Set};
use redthread_testgen::{Scenario, generate, samples, secrets};

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;")
}

fn text(name: &str, value: &str) -> String {
    format!(
        "<stringProp name=\"{name}\">{}</stringProp>",
        escaped(value)
    )
}

fn texts(list: &[(&str, &str)]) -> String {
    list.iter().map(|(name, value)| text(name, value)).collect()
}

fn list(name: &str, items: &[String]) -> String {
    format!(
        "<collectionProp name=\"{name}\">{}</collectionProp>",
        items.concat()
    )
}

fn object(class: &str, properties: &[(&str, &str)]) -> String {
    format!(
        "<elementProp name=\"\" elementType=\"{class}\">{}</elementProp>",
        texts(properties)
    )
}

fn arguments(values: &[(&str, &str)]) -> String {
    let one = |(name, value): &(&str, &str)| {
        object(
            "Argument",
            &[("Argument.name", name), ("Argument.value", value)],
        )
    };
    let items: Vec<String> = values.iter().map(one).collect();
    list("Arguments.arguments", &items)
}

fn sent(values: &[(&str, &str)]) -> String {
    format!(
        "<elementProp name=\"HTTPsampler.Arguments\" elementType=\"Arguments\">{}</elementProp>",
        arguments(values)
    )
}

/// An HTTP request to this path, with what is attached to it.
fn get(name: &str, path: &str, attached: &[String]) -> String {
    let path = text("HTTPSampler.path", path);
    element("HTTPSamplerProxy", name, &path, attached)
}

fn regex(name: &str, more: &[(&str, &str)]) -> String {
    let mut properties = text("RegexExtractor.refname", name);
    if !more.iter().any(|(name, _)| name.ends_with(".default")) {
        properties += &text("RegexExtractor.default", "none");
    }
    if !more.iter().any(|(name, _)| name.ends_with("match_number")) {
        properties += &text("RegexExtractor.match_number", "1");
    }
    properties += &texts(more);
    element("RegexExtractor", "Extract", &properties, &[])
}

fn code(class: &str, script: &str) -> String {
    element(class, "Script", &text("script", script), &[])
}

fn headers(values: &[(&str, &str)]) -> String {
    let one = |(name, value): &(&str, &str)| {
        object("Header", &[("Header.name", name), ("Header.value", value)])
    };
    let items: Vec<String> = values.iter().map(one).collect();
    element(
        "HeaderManager",
        "Headers",
        &list("HeaderManager.headers", &items),
        &[],
    )
}

fn cookies(value: &str) -> String {
    let items = [object("Cookie", &[("Cookie.value", value)])];
    let properties = list("CookieManager.cookies", &items);
    element("CookieManager", "Cookies", &properties, &[])
}

fn login(user: &str) -> String {
    let items = [object("Authorization", &[("Authorization.username", user)])];
    let properties = list("AuthManager.auth_list", &items);
    element("AuthManager", "Logins", &properties, &[])
}

fn defaults(properties: &str) -> String {
    element("ConfigTestElement", "Defaults", properties, &[])
}

/// `token`, or `~token` when it is guessed. `token?` keeps the old value, and `token < a b` is
/// made of others. A `+` says that the request itself gives it.
fn set(set: &Set) -> String {
    let mut shown = String::new();
    shown += if set.guessed { "~" } else { "" };
    shown += if set.own { "+" } else { "" };
    shown += &set.variable;
    shown += if set.keeps { "?" } else { "" };
    if !set.from.is_empty() {
        shown += " < ";
        shown += &set.from.join(" ");
    }
    shown
}

/// Before, reads and after, for each request and controller that does something. A read in code
/// that can be a name of its own ends with `?`.
fn uses(script: &Script) -> BTreeMap<String, String> {
    let paths = paths(script);
    let sets = |list: &[Set]| list.iter().map(set).collect::<Vec<_>>().join(", ");
    let mut found = BTreeMap::new();
    for one in &script.uses {
        let reads: Vec<String> = one
            .reads
            .iter()
            .map(|read| {
                let guess = if read.guessed { "~" } else { "" };
                let maybe = if read.certain { "" } else { "?" };
                format!("{guess}{}{maybe}", read.variable)
            })
            .collect();
        let shown = format!(
            "{} | {} | {}",
            sets(&one.before),
            reads.join(", "),
            sets(&one.after)
        );
        let name = paths[&one.element].rsplit(" > ").next().expect("a name");
        found.insert(name.to_owned(), shown.trim().to_owned());
    }
    found
}

/// One thread group with these, and what its requests should do.
fn check(rule: &str, children: &[String], expected: &[(&str, &str)]) {
    let found = uses(&script(&[group("G", children)]));
    let expected: BTreeMap<String, String> = expected
        .iter()
        .map(|(name, uses)| ((*name).to_owned(), (*uses).to_owned()))
        .collect();
    assert_eq!(found, expected, "{rule}");
}

#[test]
fn what_a_request_sends() {
    let body = format!(
        "{}{}{}{}",
        text("HTTPSampler.path", "/a/${id}?x=${__V(ids_${n})}"),
        sent(&[("${name}", "${value}")]),
        text("TestPlan.comments", "${comment}"),
        text("HTTPSampler.domain", "${host}"),
    );
    check(
        "everything but the name and the comment",
        &[element("HTTPSamplerProxy", "A ${label}", &body, &[])],
        &[("A ${label}", "| host, id, ids_1, n, name, value |")],
    );
    check(
        "inside a function, and what a function reads by name",
        &[get(
            "A",
            "${__urlencode(${a})}${__evalVar(b)}${__RandomFromMultipleVars(c|d)}${__eval(x ${e})}\\${f}",
            &[],
        )],
        &[("A", "| a, b, c, d, e |")],
    );
    check(
        "another kind of sampler",
        &[element(
            "TCPSampler",
            "A",
            &text("TCPSampler.request", "${a}"),
            &[headers(&[("H", "${b}")])],
        )],
        &[("A", "| a |")],
    );
    check(
        "what JMeter sets itself is no variable",
        &[get("A", "${JMeterThread.last_sample_ok}${START.MS}", &[])],
        &[],
    );
}

#[test]
fn managers_and_defaults_around_a_request() {
    check(
        "headers add up, and the closest one with a name wins",
        &[
            headers(&[("X-A", "${far}"), ("X-B", "${b}")]),
            controller("C", &[get("A", "/", &[headers(&[("x-a", "${near}")])])]),
            get("B", "/", &[]),
        ],
        &[("A", "| b, near |"), ("B", "| b, far |")],
    );
    check(
        "of cookie managers and logins, the outermost is used",
        &[
            cookies("${outer}"),
            login("${user}"),
            get("A", "/", &[cookies("${inner}"), login("${other}")]),
        ],
        &[("A", "| outer, user |")],
    );
    check(
        "defaults only fill what is empty, the closest first, and arguments are added",
        &[
            defaults(
                &(text("HTTPSampler.path", "/${far}")
                    + &text("HTTPSampler.domain", "${host}")
                    + &sent(&[("a", "${a}")])),
            ),
            controller(
                "C",
                &[
                    defaults(&(text("HTTPSampler.path", "/${near}") + &sent(&[("b", "${b}")]))),
                    get("Empty", "", &[]),
                    get("Full", "/", &[]),
                ],
            ),
            element("TCPSampler", "Other", "", &[]),
        ],
        &[
            ("Empty", "| a, b, host, near |"),
            ("Full", "| a, b, host |"),
        ],
    );
    check(
        "nothing that is switched off counts",
        &[
            headers(&[("X", "${a}")]).replace("enabled=\"true\"", "enabled=\"false\""),
            get("A", "/", &[]),
        ],
        &[],
    );
}

#[test]
fn extractors() {
    let found = |class: &str, properties: &[(&str, &str)]| {
        let extractor = element(class, "Extract", &texts(properties), &[]);
        let script = script(&[group("G", &[get("A", "/", &[extractor])])]);
        uses(&script).remove("A").unwrap_or_default()
    };
    // Regex, Boundary and CSS keep the old value when nothing says what to put instead.
    for prefix in ["RegexExtractor", "BoundaryExtractor", "HtmlExtractor"] {
        let name = format!("{prefix}.refname");
        let default = format!("{prefix}.default");
        let empty = format!("{prefix}.default_empty_value");
        assert_eq!(found(prefix, &[(&name, "a"), (&default, "x")]), "|  | +a");
        assert_eq!(found(prefix, &[(&name, "a"), (&default, "")]), "|  | +a?");
        assert_eq!(found(prefix, &[(&name, "a"), (&empty, "true")]), "|  | +a");
    }
    let others = [
        ("XPathExtractor", "XPathExtractor.refname"),
        ("XPath2Extractor", "XPathExtractor2.refname"),
        ("JMESPathExtractor", "JMESExtractor.referenceName"),
    ];
    for (class, name) in others {
        assert_eq!(found(class, &[(name, "a")]), "|  | +a", "{class}");
    }
    assert_eq!(
        found(
            "JSONPostProcessor",
            &[("JSONPostProcessor.referenceNames", "a; b;c")]
        ),
        "|  | +a, +b, +c"
    );
    // It looks in a variable, so the request itself gives nothing.
    assert_eq!(
        found(
            "RegexExtractor",
            &[
                ("RegexExtractor.refname", "a"),
                ("RegexExtractor.default", "x"),
                ("Sample.scope", "variable"),
                ("Scope.variable", "page"),
            ]
        ),
        "|  | a < page"
    );
}

#[test]
fn names_that_come_with_an_extractor() {
    let gives = |class: &str, name: &str, number: (&str, &str), asked: &str| {
        let properties = texts(&[(name, "ids"), number]);
        let extractor = element(class, "Extract", &properties, &[]);
        let script = script(&[group("G", &[get("A", "/", &[extractor])])]);
        script.uses[0].after[0].gives(asked)
    };
    let all = [
        "ids",
        "ids_matchNr",
        "ids_g",
        "ids_g0",
        "ids_g12",
        "ids_1",
        "ids_12",
        "ids_1_g",
        "ids_1_g1",
        "ids_",
        "ids_x",
        "ids_gx",
        "ids_1_x",
        "idsx",
        "id",
        "other",
    ];
    let given = |class: &str, name: &str, number: (&str, &str)| -> Vec<&str> {
        let gives = |asked: &&str| gives(class, name, number, asked);
        all.iter().copied().filter(gives).collect()
    };
    let regex = |number| {
        given(
            "RegexExtractor",
            "RegexExtractor.refname",
            ("RegexExtractor.match_number", number),
        )
    };
    let one = ["ids", "ids_matchNr", "ids_g", "ids_g0", "ids_g12"];
    assert_eq!(regex("1"), one);
    assert_eq!(regex("0"), one);
    assert_eq!(regex(""), one);
    let every = [&one[..], &["ids_1", "ids_12", "ids_1_g", "ids_1_g1"]].concat();
    assert_eq!(regex("-1"), every);
    // Only the test knew which.
    assert_eq!(regex("${n}"), every);
    let json = |number| {
        given(
            "JSONPostProcessor",
            "JSONPostProcessor.referenceNames",
            ("JSONPostProcessor.match_numbers", number),
        )
    };
    assert_eq!(json("1"), ["ids", "ids_matchNr"]);
    assert_eq!(json("-1"), ["ids", "ids_matchNr", "ids_1", "ids_12"]);
}

#[test]
fn an_extractor_works_on_everything_around_it() {
    let token = |name: &str| regex(name, &[]);
    check(
        "a request, a controller, and what is outside; its own one comes last",
        &[
            controller(
                "C",
                &[
                    token("shared"),
                    get("A", "/", &[token("own")]),
                    get("B", "/", &[]),
                ],
            ),
            get("C1", "/", &[]),
        ],
        &[("A", "|  | +shared, +own"), ("B", "|  | +shared")],
    );
    check(
        "after a switched off one, nothing",
        &[get(
            "A",
            "/",
            &[element(
                "!RegexExtractor",
                "Extract",
                &text("RegexExtractor.refname", "a"),
                &[],
            )],
        )],
        &[],
    );
    // A fragment counts where a module runs it, with what is around the module.
    let fragment = element(
        "TestFragmentController",
        "Fragment",
        "",
        &[token("inside"), get("A", "/", &[])],
    );
    let script = script(&[
        token("everywhere"),
        fragment,
        group("G", &[token("around"), module("M", &["Plan", "Fragment"])]),
        group("H", &[get("B", "/", &[])]),
    ]);
    let found = uses(&script);
    assert_eq!(found["A"], "|  | +everywhere, +around, +inside");
    assert_eq!(found["B"], "|  | +everywhere");
    assert_eq!(found.len(), 2);
}

#[test]
fn scripts_around_a_request() {
    check(
        "one before passes on, and what it asks for is needed; one after gives",
        &[
            get(
                "A",
                "/",
                &[
                    code("JSR223PreProcessor", "vars.put('b', vars.get('a'))"),
                    code("JSR223PostProcessor", "vars.put('d', vars.get('c'))"),
                    code("JSR223Assertion", "vars.put('e', '1')"),
                    code("BeanShellListener", "vars.put(\"f\", \"1\");"),
                ],
            ),
            get("B", "/", &[code("JSR223Timer", "vars.put('g', '1')")]),
        ],
        &[("A", "~b < a | ~a | ~+d < c, ~+e, ~+f"), ("B", "~g |  |")],
    );
    check(
        "a request that is a script, and one with its script under another name",
        &[
            code("JSR223Sampler", "vars.put('b', vars.get('a') + '${x}')"),
            element(
                "BeanShellSampler",
                "Bean",
                &text("BeanShellSampler.query", "vars.put(\"c\", \"1\");"),
                &[],
            ),
        ],
        &[("Script", "| ~a, x? | ~+b < a x"), ("Bean", "|  | ~+c")],
    );
    check(
        "timers run after the ones before the request, wherever they are",
        &[
            code("JSR223Timer", "vars.put('late', '1')"),
            get(
                "A",
                "/",
                &[code("JSR223PreProcessor", "vars.put('early', '1')")],
            ),
        ],
        &[("A", "~early, ~late |  |")],
    );
    check(
        "a query is only code in BeanShell and BSF, and plugins have scripts too",
        &[
            element(
                "JDBCSampler",
                "SQL",
                &text("query", "where id = ${id}"),
                &[],
            ),
            element(
                "WebDriverSampler",
                "Browser",
                &text(
                    "WebDriverSampler.script",
                    "WDS.vars.put('a', WDS.vars.get('b'))",
                ),
                &[],
            ),
        ],
        &[("SQL", "| id |"), ("Browser", "| ~b | ~+a < b")],
    );
    check(
        "Groovy's own names in a text",
        &[code("JSR223Sampler", "log.info(\"${a.b(1)} ${c}\")")],
        &[("Script", "| c? |")],
    );
}

#[test]
fn values_that_come_without_a_request() {
    check(
        "functions that keep their result",
        &[get(
            "A",
            "${__Random(1,9,a)}${__time(,b)}${__intSum(1,2,c)}${__intSum(1,2,3)}\
             ${__split(${x},d)}${__groovy(vars.get('y'),e)}${__Random(1,9)}\
             ${__groovy(vars.put('f'\\,'1'))}",
            &[],
        )],
        &[("A", "a, b, c, d < x, ~e < y, ~f | x, ~y |")],
    );
    check(
        "the code of a function goes on after its braces",
        &[get(
            "A",
            "${__groovy([1].each { it }; vars.put('b'\\,'1'),kept)}",
            &[],
        )],
        &[("A", "~b, ~kept |  |")],
    );
    let parameters = |once: &str| {
        let names = list("UserParameters.names", &[text("", "a"), text("", "b")]);
        let row = |a, b| list("", &[text("", a), text("", b)]);
        let rows = list(
            "UserParameters.thread_values",
            &[row("1", "x"), row("${t}", "y")],
        );
        let once = format!("<boolProp name=\"UserParameters.per_iteration\">{once}</boolProp>");
        element("UserParameters", "Users", &(names + &rows + &once), &[])
    };
    check(
        "user parameters",
        &[
            get("A", "/", &[parameters("false")]),
            get("B", "/", &[parameters("true")]),
        ],
        &[("A", "a < t, b |  |"), ("B", "a? < t, b? |  |")],
    );
    let loops = |name: &str, more: &str, separator: &str| {
        let properties = texts(&[
            ("ForeachController.inputVal", "ids"),
            ("ForeachController.returnVal", "id"),
        ]) + more
            + separator;
        element("ForeachController", name, &properties, &[])
    };
    check(
        "a ForEach passes on the list it goes through",
        &[
            loops("Each", "", ""),
            loops(
                "Joined",
                "",
                "<boolProp name=\"ForeachController.useSeparator\">false</boolProp>",
            ),
        ],
        &[("Each", "id < ids_1 |  |"), ("Joined", "id < ids1 |  |")],
    );
    let csv = |names| element("CSVDataSet", "CSV", &text("variableNames", names), &[]);
    let script = script(&[
        element("Arguments", "Own", &arguments(&[("host", "x")]), &[]),
        csv("user, password"),
        group("G", &[csv("item"), controller("C", &[csv("deep")])]),
        group(
            "H",
            &[
                element("CounterConfig", "N", &text("CounterConfig.name", "n"), &[]),
                element("RandomVariableConfig", "R", &text("variableName", "r"), &[]),
            ],
        ),
    ]);
    let paths = paths(&script);
    let given: Vec<String> = script
        .given
        .iter()
        .map(|one| match &one.group {
            Some(group) => format!("{} {}", paths[group], one.variable),
            None => one.variable.clone(),
        })
        .collect();
    let expected = ["host", "user", "password", "G item", "G deep", "H n", "H r"];
    assert_eq!(given, expected);
}

/// The element of each gap, and the start of its text.
fn gaps(script: &Script) -> Vec<(String, String)> {
    let paths = paths(script);
    let shown = |gap: &ScriptGap| (paths[&gap.element].clone(), gap.excerpt.clone());
    script.gaps.iter().map(shown).collect()
}

#[test]
fn a_gap_says_where_it_is() {
    let gap = |name: &str| code("JSR223PreProcessor", &format!("fill(vars) // {name}"));
    let found = gaps(&script(&[
        gap("plan"),
        group(
            "G",
            &[
                gap("group"),
                controller("C", &[gap("controller"), get("A", "/", &[gap("request")])]),
                code("JSR223Sampler", "vars.put(name, 1)"),
                get("B", "${__groovy(vars.get(name))}", &[]),
                element(
                    "IfController",
                    "If",
                    &text("IfController.condition", "${__groovy(vars.a == 1)}"),
                    &[],
                ),
                code("JSR223Sampler", "log.info('nothing')"),
                code("!JSR223Sampler", "fill(vars)"),
            ],
        ),
        group("H", &[]),
        element("!ThreadGroup", "Off", "", &[]),
    ]));
    let expected = [
        ("G", "fill(vars) // plan"),
        ("H", "fill(vars) // plan"),
        ("G", "fill(vars) // group"),
        ("G > C", "fill(vars) // controller"),
        ("G > C > A", "fill(vars) // request"),
        ("G > Script", "vars.put(name, 1)"),
        ("G > B", "vars.get(name)"),
        ("G > If", "vars.a == 1"),
    ];
    let expected = expected.map(|(on, code)| (on.to_owned(), code.to_owned()));
    assert_eq!(found, expected);
}

#[test]
fn a_name_that_only_the_test_knew_is_reported() {
    let script = script(&[group("G", &[get("A", "/", &[regex("${prefix}_id", &[])])])]);
    assert!(script.uses.is_empty());
    let paths = paths(&script);
    let found: Vec<_> = script
        .problems
        .iter()
        .map(|one| (paths[&one.element].as_str(), one.kind))
        .collect();
    assert_eq!(found, [("G > A", ProblemKind::UnknownVariable)]);
}

#[test]
fn a_script_in_a_file_is_a_gap_without_content() {
    let file = |more: &str| {
        let properties = text("filename", "login.groovy") + more;
        element("JSR223Sampler", "Script", &properties, &[])
    };
    let one = script(&[group("G", &[file("")])]);
    assert_eq!(gaps(&one), [("G > Script".to_owned(), String::new())]);
    assert!(one.uses.is_empty());
    // JMeter runs the file, whatever else is written there.
    let both = script(&[group("G", &[file(&text("script", "vars.put('a', 1)"))])]);
    assert_eq!(both.gaps[0].excerpt, "");
    assert!(both.uses.is_empty());
    // Two files can share a name.
    assert_ne!(one.gaps[0].content_hash, both.gaps[0].content_hash);
}

#[test]
fn the_same_script_has_the_same_hash_everywhere() {
    let hash = |code_: &str, before: &str| {
        let children = [get(before, "/", &[]), code("JSR223Sampler", code_)];
        let script = script(&[group("G", &children)]);
        let [gap] = &script.gaps[..] else {
            panic!("one gap");
        };
        (gap.content_hash.clone(), gap.excerpt.len())
    };
    let (first, _) = hash("fill(vars)", "A");
    assert_eq!(first.len(), 64);
    assert_eq!(first, hash("fill(vars)", "Another").0);
    assert_ne!(first, hash("fill(vars) ", "A").0);
    // Only the start is kept, but the end counts. `é` would be cut in two.
    let long = format!("fill(vars) {}", "é".repeat(50_000));
    let (one, length) = hash(&format!("{long}1"), "A");
    let (other, _) = hash(&format!("{long}2"), "A");
    assert_ne!(one, other);
    assert_eq!(length, 64 * 1024 - 1);
}

#[test]
fn a_gap_never_holds_a_planted_secret() {
    let planted = secrets::SCRIPT;
    let known = Script::new(&read(planted.as_bytes()), &[]).expect("followed");
    // The same script, made to be a gap.
    let start = "<stringProp name=\"script\">";
    assert!(planted.contains(start));
    let changed = planted.replace(start, &format!("{start}fill(vars)\n"));
    let script = Script::new(&read(changed.as_bytes()), &[]).expect("followed");
    assert!(script.gaps.len() > known.gaps.len());
    let everything = format!("{script:?}");
    for (place, secret) in secrets::PLANTED {
        assert!(!everything.contains(secret), "{place}");
    }
}

#[test]
fn the_login_cascade() {
    let data = generate(Scenario::LoginCascade, 1).expect("generates");
    let script = Script::new(&read(&data.script), &[]).expect("followed");
    assert!(script.gaps.is_empty(), "{:?}", gaps(&script));
    let paths = paths(&script);
    let named = |name: &str| -> ElementId {
        let fits = |one: &&redthread_core::ScriptElement| paths[&one.id].ends_with(name);
        script.elements.iter().find(fits).expect("an element").id
    };
    let sets = |name: &str| -> Vec<String> {
        let id = named(name);
        let one = script.uses.iter().find(|one| one.element == id);
        one.map(|one| one.after.iter().map(set).collect())
            .unwrap_or_default()
    };
    assert_eq!(sets("Set cart reference"), ["~+cartRef"]);
    assert_eq!(sets("POST /api/session"), ["+token"]);
    assert_eq!(sets("POST /api/cart/items"), ["+orderId"]);
    let readers = |variable: &str| {
        let reads =
            |one: &&redthread_script::Use| one.reads.iter().any(|read| read.variable == variable);
        script.uses.iter().filter(reads).count()
    };
    assert_eq!(readers("token"), 5);
    assert_eq!(readers("orderId"), 1);
    assert_eq!(readers("cartRef"), 1);
}

/// Requests in the sample are named without their iteration.
#[test]
fn the_script_that_jmeter_ran() {
    let script = Script::new(&read(samples::DEPENDENCIES_SCRIPT), &[]).expect("followed");
    assert!(script.gaps.is_empty(), "{:?}", gaps(&script));
    let found: BTreeMap<String, String> = uses(&script)
        .into_iter()
        .map(|(name, uses)| (name.split(" #").next().unwrap_or_default().to_owned(), uses))
        .collect();
    let expected = [
        (
            "Get JSON",
            "| host | +regexDefault, +regexEmpty, +regexKeeps?, +jsonDefault, +jsonSecond, \
             +jsonNone, +boundaryDefault, +boundaryEmpty, +boundaryKeeps?, +jmesDefault, +jmesNone",
        ),
        (
            "Get page",
            "| host | +cssDefault, +cssEmpty, +cssKeeps?, +xpathDefault, +xpathNone, \
             +xpath2Default, +xpath2None",
        ),
        ("Log in", "| host | +token"),
        ("Read header", "| host, token |"),
        ("Read own header", "| host |"),
        ("Read body", "| host, token |"),
        ("Read cookie", "| host, token |"),
        ("Read defaults", "| host, token |"),
        ("Shared first", "| host | +shared"),
        ("Shared second", "| host | +shared"),
        ("Kept first", "| host | +kept?"),
        ("Read pre", "~fromPre < token | fromPre, host, ~token |"),
        ("Make fromScript", "| ~token | ~+fromScript < token"),
        ("Each id", "id < ids_1 |  |"),
        ("Get list", "| host | +ids"),
        ("Read first id", "| host, ids_1 |"),
        ("Set choice again", "| host | +choice"),
    ];
    for (name, uses) in expected {
        assert_eq!(found[name], uses, "{name}");
    }
    // Every pair written by hand has a reader that reads it and a source.
    for needs in samples::DEPENDENCIES {
        let reads = &found[needs.to];
        assert!(reads.contains(needs.variable), "{needs:?}: {reads}");
    }
}

#[test]
fn a_script_made_to_be_huge_is_refused() {
    // Each of these headers goes to each of the requests.
    let names: Vec<String> = (0..2_000).map(|one| format!("h{one}")).collect();
    let values: Vec<String> = names.iter().map(|name| format!("${{{name}}}")).collect();
    let pairs: Vec<(&str, &str)> = names
        .iter()
        .zip(&values)
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let mut children = vec![headers(&pairs)];
    children.extend((0..2_000).map(|_| get("A", "/", &[])));
    let error = Script::new(&jmx(&[group("G", &children)]), &[]).expect_err("too large");
    assert_eq!(error, redthread_script::Error::TooLarge);
}
