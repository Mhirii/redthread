//! Names that say their value is a credential.

/// Splits `X-Api-Key`, `api_key` and `apiKey2` into the same words.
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
    for word in &mut words {
        let length = word
            .trim_end_matches(|letter: char| letter.is_ascii_digit())
            .len();
        word.truncate(length);
    }
    words.retain(|word| !word.is_empty());
    words
}

/// Also found inside a longer word, such as `accesstoken`.
const PARTS: [&str; 16] = [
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
    "geheimnis",
    "zugangsdaten",
];
const WORDS: [&str; 18] = [
    "pass",
    "passw",
    "psw",
    "pswd",
    "pw",
    "mdp",
    "jwt",
    "authorization",
    "cookie",
    "sid",
    "bearer",
    "signature",
    "sig",
    "otp",
    "totp",
    "jeton",
    "cred",
    "creds",
];
/// Only when nothing else is in the name.
const WHOLE: [&str; 7] = [
    "auth",
    "basicauth",
    "xauth",
    "pin",
    "pincode",
    "codepin",
    "mfacode",
];
/// What a `key` opens, against a key that only sorts or finds something.
const KEY_KINDS: [&str; 18] = [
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
    "master",
    "private",
    "secret",
    "session",
    "shared",
    "signing",
    "storage",
    "subscription",
];
/// Words that end in `pass` and have nothing to do with one.
const OTHER_PASSES: [&str; 7] = [
    "bypass",
    "compass",
    "encompass",
    "overpass",
    "surpass",
    "trespass",
    "underpass",
];
/// A pass for these is a ticket.
const TICKETS: [&str; 7] = [
    "boarding", "day", "event", "month", "season", "travel", "week",
];
/// As the last word, they say that the value is about a credential and isn't one: `tokenUrl`.
const ABOUT: [&str; 23] = [
    "algorithm",
    "count",
    "endpoint",
    "expiration",
    "expires",
    "expiry",
    "field",
    "in",
    "label",
    "length",
    "limit",
    "method",
    "name",
    "path",
    "percentage",
    "policy",
    "rate",
    "size",
    "threshold",
    "timeout",
    "ttl",
    "type",
    "url",
];

/// A setting of JMeter or a plugin, or a name inside a text.
pub(super) fn is_secret_setting(name: &str) -> bool {
    let words = words(name);
    let (Some(first), Some(last)) = (words.first(), words.last()) else {
        return false;
    };
    if ABOUT.contains(&last.as_str()) || ["max", "min", "num"].contains(&first.as_str()) {
        return false;
    }
    if let [.., kind, pass] = &words[..]
        && pass == "pass"
        && TICKETS.contains(&kind.as_str())
    {
        return false;
    }
    let joined = words.concat();
    let is = |word: &str| words.iter().any(|one| one == word);
    let short = |word: &String| {
        word.ends_with("pass") && !OTHER_PASSES.contains(&word.as_str())
            || word.starts_with("pwd")
            || word.ends_with("pwd")
    };
    PARTS.iter().any(|part| joined.contains(part))
        || WORDS.iter().any(|word| is(word))
        || WHOLE.contains(&joined.as_str())
        || words.iter().any(short)
        || is("key") && KEY_KINDS.iter().any(|kind| is(kind))
        || words.iter().any(|word| {
            word.strip_suffix("key")
                .is_some_and(|kind| KEY_KINDS.contains(&kind))
        })
}

/// A name given by the person who wrote the script.
pub(super) fn is_secret_name(name: &str) -> bool {
    is_secret_setting(name)
        || ["key", "authentication", "x-session"]
            .iter()
            .any(|secret| name.eq_ignore_ascii_case(secret))
}

#[cfg(test)]
mod tests {
    use super::{is_secret_name, is_secret_setting};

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
            "dbpass",
            "userpwd",
            "DBPwd",
            "pwd1",
            "PASS2",
            "token2",
            "X-Auth",
            "sig",
            "masterKey",
            "sessionKey",
            "Authentication",
            "X-Session",
            "appkey",
            "authkey",
            "x-privatekey",
            "sessionkey",
            "psw",
            "dbCreds",
            "basicAuth",
            "otp",
            "code_pin",
            "Zugangsdaten",
        ] {
            assert!(is_secret_name(name), "{name}");
        }
        for name in [
            "username",
            "productId",
            "keyword",
            "monkey",
            "hotkey",
            "sortKey",
            "compass",
            "bypass",
            "passenger",
            "side",
            "design",
            "author",
            "max_tokens",
            "tokenUrl",
            "token_type",
            "expires_in",
            "passRate",
            "boardingPass",
            "oauth_signature_method",
            "numTokens",
            "pass_percentage",
            "laptop",
            "",
            "123",
        ] {
            assert!(!is_secret_name(name), "{name}");
        }
        assert!(!is_secret_setting("cacheKey"));
        assert!(!is_secret_setting("key"));
        assert!(!is_secret_setting("authentication"));
    }
}
