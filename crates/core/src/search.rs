//! Whether a card or a file has all of the words that someone typed, and where.

/// Words that say nothing about what someone looks for.
const LEFT_OUT: [&str; 6] = ["de", "la", "le", "les", "the", "of"];

/// Words that mean the same. They are written as [`fold`] and [`stem`] leave them.
const SAME: [&[&str]; 20] = [
    &["lent", "slow"],
    &["connexion", "connection"],
    &["erreur", "error"],
    &["memoire", "memory"],
    &["reponse", "response"],
    &["requete", "request"],
    &["utilisateur", "user"],
    &["serveur", "server"],
    &["echec", "failure"],
    &["delai", "timeout"],
    &["charge", "load"],
    &["reseau", "network"],
    &["disque", "disk"],
    &["panier", "cart", "basket"],
    &["paiement", "payment"],
    &["attente", "waiting"],
    &["moyenne", "average"],
    &["processeur", "cpu"],
    &["plein", "full"],
    &["seuil", "threshold"],
];

/// How many characters of a text are shown around what was found, and how many of them before it.
const SHOWN: usize = 200;
const BEFORE: usize = 60;

/// What someone looks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    /// Each with those that mean the same.
    words: Vec<Vec<Vec<char>>>,
}

/// Where the words of a card or a file can be.
#[derive(Clone, Copy, Debug, Default)]
pub struct Searched<'a> {
    /// The title or the name.
    pub name: &'a str,
    pub texts: &'a [&'a str],
    /// The names of what it belongs to.
    pub places: &'a [&'a str],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    /// Every word is in the name.
    pub in_name: bool,
    /// The text with the most of the words, around the first one. Empty when they are only in names.
    pub line: Vec<Piece>,
}

/// A part of a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    /// One of the words.
    pub is_word: bool,
}

/// One letter as it is compared, and where it is in the text.
type Letter = (char, usize);

/// The letters below an accent, or those that one letter stands for.
fn plain(letter: char) -> &'static str {
    match letter {
        'à'..='å' | 'ā' | 'ă' | 'ą' => "a",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' | 'đ' => "d",
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĺ' | 'ļ' | 'ľ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
        'ţ' | 'ť' | 'ț' => "t",
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ý' | 'ÿ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        'æ' => "ae",
        'œ' => "oe",
        'ß' => "ss",
        _ => "",
    }
}

/// Without capitals and accents, and with a point in every number that has a comma.
fn fold(text: &str) -> Vec<Letter> {
    let mut letters: Vec<Letter> = Vec::with_capacity(text.len());
    let mut rest = text.char_indices().peekable();
    while let Some((at, letter)) = rest.next() {
        let after_digit = letters
            .last()
            .is_some_and(|(last, _)| last.is_ascii_digit());
        let before_digit = rest.peek().is_some_and(|(_, next)| next.is_ascii_digit());
        if letter == ',' && after_digit && before_digit {
            letters.push(('.', at));
            continue;
        }
        for lower in letter.to_lowercase() {
            // macOS writes an accent in the name of a file as a mark behind its letter.
            if ('\u{300}'..='\u{36f}').contains(&lower) {
                continue;
            }
            match plain(lower) {
                "" => letters.push((lower, at)),
                plain => letters.extend(plain.chars().map(|plain| (plain, at))),
            }
        }
    }
    letters
}

/// Without the end that most plurals have.
fn stem(word: &str) -> &str {
    if word.chars().filter(|one| one.is_alphabetic()).count() < 4 {
        return word;
    }
    word.strip_suffix(['s', 'x']).unwrap_or(word)
}

fn is_number(word: &[char]) -> bool {
    word.iter().any(char::is_ascii_digit)
        && word.iter().all(|one| one.is_ascii_digit() || *one == '.')
}

/// Where a word begins and ends in a text. A number has to stand alone there.
fn places_of(text: &[Letter], word: &[char]) -> Vec<(usize, usize)> {
    let is_digit = |at: Option<usize>| {
        at.and_then(|at| text.get(at))
            .is_some_and(|(letter, _)| letter.is_ascii_digit())
    };
    let alone = is_number(word);
    let starts = text.windows(word.len()).enumerate();
    let found = starts.filter(|(at, letters)| {
        letters.iter().map(|(letter, _)| letter).eq(word)
            && !(alone && (is_digit(at.checked_sub(1)) || is_digit(Some(at + word.len()))))
    });
    found.map(|(at, _)| (at, at + word.len())).collect()
}

impl Search {
    /// `None` when nothing was typed.
    pub fn new(typed: &str) -> Option<Self> {
        let words = typed.split_whitespace().map(|word| {
            let word: String = fold(word).into_iter().map(|(letter, _)| letter).collect();
            word.trim_matches(['"', '\'', '«', '»', '“', '”', ',', ';'])
                .to_owned()
        });
        let words: Vec<String> = words.filter(|word| !word.is_empty()).collect();
        let useful: Vec<&String> = words
            .iter()
            .filter(|word| !LEFT_OUT.contains(&word.as_str()))
            .collect();
        let used = if useful.is_empty() {
            words.iter().collect()
        } else {
            useful
        };
        let forms = used.into_iter().map(|word| {
            let word = stem(word);
            let same = SAME.iter().find(|group| group.contains(&word));
            let all = same.map_or_else(|| vec![word], |group| group.to_vec());
            all.into_iter().map(|form| form.chars().collect()).collect()
        });
        let words: Vec<_> = forms.collect();
        (!words.is_empty()).then_some(Self { words })
    }

    /// `None` when a word is nowhere in it.
    pub fn find(&self, searched: Searched<'_>) -> Option<Match> {
        let name = fold(searched.name);
        let texts: Vec<_> = searched.texts.iter().map(|text| fold(text)).collect();
        let places: Vec<_> = searched.places.iter().map(|place| fold(place)).collect();
        let is_in = |text: &[Letter], forms: &[Vec<char>]| {
            forms.iter().any(|form| !places_of(text, form).is_empty())
        };
        let everywhere = || std::iter::once(&name).chain(&texts).chain(&places);
        let has = |forms: &Vec<Vec<char>>| everywhere().any(|text| is_in(text, forms));
        if !self.words.iter().all(has) {
            return None;
        }
        let shown = searched.texts.iter().zip(&texts);
        let mut best: (usize, Option<(&str, &[Letter])>) = (0, None);
        for (text, letters) in shown {
            let words = self.words.iter();
            let count = words.filter(|forms| is_in(letters, forms)).count();
            if count > best.0 {
                best = (count, Some((text, letters)));
            }
        }
        let line = best.1.map(|(text, letters)| self.line(text, letters));
        Some(Match {
            in_name: self.words.iter().all(|forms| is_in(&name, forms)),
            line: line.unwrap_or_default(),
        })
    }

    /// The text around the first word in it, or nothing.
    fn line(&self, text: &str, letters: &[Letter]) -> Vec<Piece> {
        let forms = self.words.iter().flatten();
        let mut found: Vec<(usize, usize)> = forms
            .flat_map(|form| places_of(letters, form))
            .map(|(from, to)| (letters[from].1, end_of(text, letters, to)))
            .collect();
        found.sort_unstable();
        let Some((first, _)) = found.first() else {
            return Vec::new();
        };
        let (start, end) = around(text, *first);
        let mut pieces = Vec::new();
        let mut add = |text: &str, is_word| {
            if !text.is_empty() {
                let text = text.replace(['\n', '\r', '\t'], " ");
                pieces.push(Piece { text, is_word });
            }
        };
        if start > 0 {
            add("…", false);
        }
        let mut done = start;
        for (from, to) in found {
            let (from, to) = (from.max(done), to.min(end));
            if from < to {
                add(&text[done..from], false);
                add(&text[from..to], true);
                done = to;
            }
        }
        add(&text[done..end], false);
        if end < text.len() {
            add("…", false);
        }
        pieces
    }
}

/// Where the last letter before `to` ends in the text, with the marks behind it.
fn end_of(text: &str, letters: &[Letter], to: usize) -> usize {
    let last = letters[to - 1].1;
    let next = letters[to..].iter().find(|(_, at)| *at > last);
    next.map_or(text.len(), |(_, at)| *at)
}

/// The part of a text that is shown, from the start of a word on.
fn around(text: &str, first: usize) -> (usize, usize) {
    let before = text[..first].char_indices().rev();
    let start = match before.clone().nth(BEFORE) {
        None => 0,
        Some(_) => {
            let near = before.take(BEFORE).filter(|(_, one)| one.is_whitespace());
            near.last()
                .map_or(first, |(at, space)| at + space.len_utf8())
        }
    };
    let end = text[start..].char_indices().nth(SHOWN);
    (start, end.map_or(text.len(), |(at, _)| start + at))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(typed: &str, name: &str, texts: &[&str]) -> Option<Match> {
        let places = ["Release 2.4"];
        Search::new(typed).unwrap().find(Searched {
            name,
            texts,
            places: &places,
        })
    }

    #[test]
    fn a_word_is_found_where_it_should_be() {
        for (typed, text, found) in [
            ("pool", "All 50 connections of HikariPool", true),
            ("pool", "hikari_pool_active", true),
            ("POOL hikari", "hikari_pool_active", true),
            ("pool heap", "hikari_pool_active", false),
            ("503", "503 Service Unavailable", true),
            ("503", "It took 15032 ms", false),
            ("503", "HTTP503", true),
            ("1,9", "It took 1.9 s", true),
            ("1.9", "It took 1,9 s", true),
            ("1.9", "It took 11.95 s", false),
            ("erreur memoire", "Out of memory error", true),
            ("lents", "Slow at first", true),
            ("réponse", "reponse.csv", true),
            ("réponse", "re\u{301}ponse.csv", true),
            ("reponse", "RÉPONSE", true),
            ("requests", "One request failed", true),
            ("the pool of the login", "Login waits for a pool", true),
            ("the", "Over the limit", true),
            ("cœur", "coeur", true),
            ("\"pool\"", "pool", true),
            ("2.4 pool", "pool", true),
        ] {
            assert_eq!(
                find(typed, "", &[text]).is_some(),
                found,
                "{typed} in {text}"
            );
        }
        assert_eq!(Search::new("  \" "), None);
    }

    #[test]
    fn words_can_be_in_different_places() {
        let columns = ["cpu_usage", "hikari_pool_active"];
        let found = find("pool metrics", "db-metrics.csv", &columns).unwrap();
        assert!(!found.in_name);
        let line: Vec<_> = found
            .line
            .iter()
            .map(|it| (&*it.text, it.is_word))
            .collect();
        assert_eq!(
            line,
            [("hikari_", false), ("pool", true), ("_active", false)]
        );
        assert_eq!(find("pool heap", "db-metrics.csv", &columns), None);

        // The text with both comes before the first one with one of them.
        let texts = ["Login: 200 requests", "Login failed: 503 (12)"];
        let found = find("login 503", "", &texts).unwrap();
        assert_eq!(found.line[1].text, " failed: ");

        let found = find("metric", "db-metrics.csv", &columns).unwrap();
        assert!(found.in_name && found.line.is_empty());
    }

    #[test]
    fn a_long_text_is_cut_around_the_word() {
        let text = format!(
            "{}Le délai\nest dépassé. {}",
            "avant ".repeat(50),
            "après ".repeat(90)
        );
        let found = find("delai", "", &[&text]).unwrap();
        let word = found.line.iter().find(|piece| piece.is_word).unwrap();
        assert_eq!(word.text, "délai");
        let whole: String = found.line.iter().map(|piece| &*piece.text).collect();
        assert!(
            whole.starts_with("…avant ") && whole.ends_with('…'),
            "{whole}"
        );
        assert!(whole.contains("Le délai est dépassé."), "{whole}");
        assert_eq!(whole.chars().count(), SHOWN + 2);

        // Without a space nearby, it starts at the word.
        let text = format!("{}pool", "é".repeat(300));
        let found = find("pool", "", &[&text]).unwrap();
        assert_eq!(found.line[1].text, "pool");
        // Marks behind the last letter belong to it, and one letter can stand for two.
        for (typed, text) in [("cafe", "cafe\u{301} noir"), ("mass", "Maß 1")] {
            let found = find(typed, "", &[text]).unwrap();
            let end = text.split(' ').next().unwrap();
            assert_eq!(found.line[0].text, end);
        }
    }
}
