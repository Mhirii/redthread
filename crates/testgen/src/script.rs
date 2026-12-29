//! The one description of the test script. The JMX writer and the simulator both read it.

use jiff::SignedDuration;

use crate::Twist;

pub(crate) const HOST: &str = "shop.example.test";
pub(crate) const NOT_FOUND: &str = "NOT_FOUND";
pub(crate) const TOKEN: &str = "token";
pub(crate) const AUTHORIZATION: &str = "Bearer ${token}";

/// Constant part of the think time. Also the user defined variable `thinkTime`.
pub(crate) const THINK_BASE: SignedDuration = SignedDuration::from_secs(2);
/// Random part of the think time.
pub(crate) const THINK_RANGE: SignedDuration = SignedDuration::from_secs(2);

pub(crate) const SHOPPERS: &str = "TG_01 - Shoppers";
pub(crate) const STOCK_FEED: &str = "TG_02 - Stock feed";
pub(crate) const CHECKOUT: &str = "T04_Checkout - Kasse (NEU) - v2 FINAL / do not use the \
     old one - add to cart, address, payment & confirm";

pub(crate) const USERS: u64 = 40;
pub(crate) const PRODUCTS: u64 = 50;
pub(crate) const WAREHOUSES: [&str; 4] = ["north", "south", "east", "west"];

pub(crate) struct DataSet {
    pub name: &'static str,
    pub variables: &'static str,
}

pub(crate) const DATA_SETS: [DataSet; 3] = [
    DataSet {
        name: "users",
        variables: "username,password",
    },
    DataSet {
        name: "products",
        variables: "productId",
    },
    DataSet {
        name: "warehouses",
        variables: "warehouse",
    },
];

pub(crate) struct ThreadGroup {
    pub name: &'static str,
    pub threads: u32,
    /// From the start of the test to the first thread.
    pub delay: SignedDuration,
    pub ramp_up: SignedDuration,
    /// From the end of the delay.
    pub duration: SignedDuration,
    /// A failed request ends the iteration. Otherwise the thread goes on.
    pub next_loop: bool,
    pub steps: Vec<Step>,
}

pub(crate) enum Step {
    Sampler(Sampler),
    Transaction {
        name: &'static str,
        /// "Generate parent sample": the controller's row comes first, and its requests after it.
        parent_sample: bool,
        samplers: Vec<Sampler>,
    },
}

pub(crate) struct Sampler {
    pub name: &'static str,
    pub enabled: bool,
    pub kind: Kind,
}

pub(crate) enum Kind {
    Groovy {
        script: &'static str,
        sets: &'static str,
    },
    Http(Http),
}

pub(crate) struct Http {
    pub method: &'static str,
    pub path: &'static str,
    /// Sends the token in a Header Manager of its own.
    pub auth: bool,
    /// Answers without a token too.
    pub open: bool,
    pub body: Option<&'static str>,
    pub extract: Option<Extract>,
    pub median: SignedDuration,
    pub response_bytes: u32,
}

pub(crate) enum Extract {
    Json {
        variable: &'static str,
        path: &'static str,
    },
    Regex {
        variable: &'static str,
        regex: &'static str,
        /// Without a default value, the variable keeps its old one when nothing is found.
        keeps_old: bool,
    },
    /// A script that doesn't write the name of the variable where it sets it.
    Hidden {
        variable: &'static str,
        script: &'static str,
    },
}

impl Extract {
    pub(crate) fn variable(&self) -> &'static str {
        match self {
            Self::Json { variable, .. }
            | Self::Regex { variable, .. }
            | Self::Hidden { variable, .. } => variable,
        }
    }
}

fn get(path: &'static str, median_ms: i64, response_bytes: u32) -> Http {
    Http {
        method: "GET",
        path,
        auth: false,
        open: false,
        body: None,
        extract: None,
        median: SignedDuration::from_millis(median_ms),
        response_bytes,
    }
}

fn post(path: &'static str, body: &'static str, median_ms: i64, response_bytes: u32) -> Http {
    Http {
        method: "POST",
        body: Some(body),
        ..get(path, median_ms, response_bytes)
    }
}

fn with_token(http: Http) -> Http {
    Http { auth: true, ..http }
}

fn sampler(name: &'static str, http: Http) -> Sampler {
    Sampler {
        name,
        enabled: true,
        kind: Kind::Http(http),
    }
}

fn transaction(name: &'static str, parent_sample: bool, samplers: Vec<Sampler>) -> Step {
    Step::Transaction {
        name,
        parent_sample,
        samplers,
    }
}

pub(crate) fn thread_groups(twist: Twist) -> Vec<ThreadGroup> {
    vec![shoppers(twist), stock_feed()]
}

/// One more group of shoppers every 400 s, until all stop together.
pub(crate) fn steps() -> Vec<ThreadGroup> {
    [
        SHOPPERS,
        "TG_02 - More shoppers",
        "TG_03 - Even more shoppers",
    ]
    .into_iter()
    .zip([0, 400, 800].map(SignedDuration::from_secs))
    .map(|(name, delay)| {
        let group = shoppers(Twist::default());
        ThreadGroup {
            name,
            threads: 20,
            delay,
            duration: group.duration - delay,
            ..group
        }
    })
    .collect()
}

/// Every step that takes the token takes it from a script that hides its name.
pub(crate) fn hide_token(groups: &mut [ThreadGroup]) {
    let steps = groups.iter_mut().flat_map(|group| &mut group.steps);
    let samplers = steps.flat_map(|step| match step {
        Step::Sampler(one) => std::slice::from_mut(one),
        Step::Transaction { samplers, .. } => samplers.as_mut_slice(),
    });
    for sampler in samplers {
        if let Kind::Http(http) = &mut sampler.kind
            && let Some(extract) = &mut http.extract
            && extract.variable() == TOKEN
        {
            *extract = Extract::Hidden {
                variable: TOKEN,
                script: HIDDEN,
            };
        }
    }
}

const HIDDEN: &str = "// keeps every field of the answer: the token, and what comes later\n\
                      def fields = [\"token\"]\n\
                      def answer = prev.isSuccessful() ? \
                      new groovy.json.JsonSlurper().parse(prev.getResponseData()) : [:]\n\
                      fields.each { vars.put(it, answer[it] ?: \"NOT_FOUND\") }";

fn shoppers(twist: Twist) -> ThreadGroup {
    let cart_reference = Sampler {
        name: "Set cart reference",
        enabled: true,
        kind: Kind::Groovy {
            script: "// one cart per thread & iteration\n\
                     vars.put(\"cartRef\", \"CART-\" + ctx.getThreadNum() + \"-\" + vars.getIteration())",
            sets: "cartRef",
        },
    };
    let old_login = Sampler {
        enabled: false,
        ..sampler(
            "POST /login (old, do not use)",
            post("/login", "user=${username}&pw=${password}", 90, 640),
        )
    };
    let session = Http {
        extract: Some(if twist.keeps_token {
            Extract::Regex {
                variable: TOKEN,
                regex: r#""token"\s*:\s*"([^"]+)""#,
                keeps_old: true,
            }
        } else {
            Extract::Json {
                variable: TOKEN,
                path: "$.token",
            }
        }),
        ..post(
            "/api/session",
            r#"{"username":"${username}","password":"${password}"}"#,
            180,
            512,
        )
    };
    let add_to_cart = Http {
        extract: Some(Extract::Regex {
            variable: "orderId",
            regex: r#""orderId"\s*:\s*"([^"]+)""#,
            keeps_old: false,
        }),
        ..with_token(post(
            "/api/cart/items",
            r#"{"productId":"${productId}","cartRef":"${cartRef}"}"#,
            150,
            430,
        ))
    };

    let account = Http {
        open: twist.open_account,
        ..with_token(get("/api/me", 30, 760))
    };

    ThreadGroup {
        name: SHOPPERS,
        threads: 30,
        delay: SignedDuration::ZERO,
        ramp_up: SignedDuration::from_secs(120),
        duration: SignedDuration::from_mins(20),
        next_loop: twist.next_loop,
        steps: vec![
            Step::Sampler(cart_reference),
            Step::Sampler(old_login),
            transaction(
                "T01_Login",
                false,
                vec![
                    sampler("GET /login", get("/login", 40, 3_180)),
                    sampler("POST /api/session", session),
                ],
            ),
            transaction(
                "T02_Browse catalogue",
                false,
                vec![
                    sampler("GET /api/items", get("/api/items", 60, 18_240)),
                    sampler(
                        "Get product ${productId}",
                        get("/api/items/${productId}", 45, 2_210),
                    ),
                ],
            ),
            transaction(
                "T03_My account",
                true,
                vec![
                    sampler("GET /api/me", account),
                    sampler(
                        "GET /api/orders?status=open&page=1",
                        with_token(get("/api/orders?status=open&page=1", 120, 4_470)),
                    ),
                ],
            ),
            transaction(
                CHECKOUT,
                false,
                vec![
                    sampler("GET /api/items", with_token(get("/api/items", 60, 18_240))),
                    sampler("POST /api/cart/items", add_to_cart),
                    sampler(
                        "POST /api/orders/${orderId}/confirm",
                        with_token(post(
                            "/api/orders/${orderId}/confirm",
                            r#"{"payment":"invoice"}"#,
                            250,
                            690,
                        )),
                    ),
                ],
            ),
        ],
    }
}

fn stock_feed() -> ThreadGroup {
    ThreadGroup {
        name: STOCK_FEED,
        threads: 5,
        delay: SignedDuration::ZERO,
        ramp_up: SignedDuration::from_secs(20),
        duration: SignedDuration::from_mins(20),
        next_loop: false,
        steps: vec![Step::Sampler(sampler(
            "GET /api/stock/${warehouse}",
            get("/api/stock/${warehouse}", 20, 340),
        ))],
    }
}
