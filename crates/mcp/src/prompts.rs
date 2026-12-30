//! The skills of the plugin, for agents that know no skills. They are the same files, without what
//! only the plugin has.

use rmcp::model::{GetPromptResult, Prompt, PromptArgument, PromptMessage, Role};

macro_rules! skills {
    ($($name:literal),+ $(,)?) => {
        [$(($name, include_str!(concat!("../../../skills/skills/", $name, "/SKILL.md")))),+]
    };
}

/// By name, as they are in `skills/`.
const SKILLS: [(&str, &str); 11] = skills![
    "redthread",
    "analyze-test",
    "answer-requests",
    "check-script",
    "compare-campaign",
    "fill-script-gaps",
    "find-in-code",
    "investigate-run",
    "run-test",
    "watch-folder",
    "write-report",
];
/// What each of the others builds on.
const BASE: &str = "redthread";
/// Where a skill takes what the person typed.
const TYPED: &str = "$ARGUMENTS";
/// The argument of each prompt.
const ABOUT: &str = "about";

/// What only the plugin has, and what an agent without it does instead.
const INSTEAD: [(&str, &str); 14] = [
    (
        "Ask with `AskUserQuestion` when you have it: these permissions end with the next message. \
         Otherwise ask in the chat.",
        "Ask in the chat, and go on after the answer.",
    ),
    (
        "`/plugin configure redthread@redthread` changes both, and Claude Code has to start again \
         after it.",
        "Check the address and the token in the settings of your MCP connection, and start again.",
    ),
    (
        ", and run `git` plainly, one command at a time: then nobody has to approve them.",
        ".",
    ),
    (
        "1. Run `sh \"${CLAUDE_PLUGIN_ROOT}/scripts/watch.sh\" \"<folder>\"` with a timeout of \
         600000. It waits for something new that has stopped growing, and prints its path. What was \
         there when it ran for the first time doesn't count. After 9 minutes with nothing new it \
         says so: run it again at once, and write nothing.",
        "1. Note what is in the folder at the start: that doesn't count. Then look again every 30 \
         seconds, with one command that waits, until there is something new whose size stays the \
         same between two looks. With nothing new, go on looking, and write nothing.",
    ),
    (
        "The script knows that one, so it doesn't come back as new.",
        "That one isn't new.",
    ),
    (
        "- The script remembers what it gave you, in `.redthread-seen` in the folder. Something \
         that failed doesn't come again:",
        "- Remember what you have taken. Something that failed isn't taken again:",
    ),
    (
        " Run commands plainly, one at a time: no variables, no loops, no `cd`. Then nobody has to \
         approve them.",
        "",
    ),
    (
        "**Files go through two scripts of this plugin,** never through a tool call. They have the \
         token already. Don't write the script from the answer into a file: these do the same.",
        "**Files go through the script in the answer of the tool,** never through a tool call. It \
         needs the token in the variable `REDTHREAD_TOKEN`, which the connection doesn't set. When \
         it is missing, ask the person before the first file to set it where you run commands. \
         Never look for the token, and never show it.",
    ),
    (
        " Leave out the script in the answer: this one does the same.",
        "",
    ),
    (
        "Use `AskUserQuestion` when you have it: the work then goes on by itself after the answer, \
         with nothing to approve. Otherwise ask in the chat, and load `redthread:analyze-test` \
         again after the answer, before anything else: its permissions end with each message.",
        "Ask in the chat, and go on after the answer.",
    ),
    (
        "the agent `redthread:sceptic`",
        "a second agent with the part \"disprove\", or do what that part says yourself",
    ),
    ("the sceptic", "that check"),
    (" Load the skill redthread before it.", ""),
    (TYPED, "what the person named"),
];
/// What the plugin has as an agent of its own.
const DISPROVE: (&str, &str) = (
    "disprove",
    include_str!("../../../skills/agents/sceptic.md"),
);
const OWN_SCRIPT: &str = "`sh \"${CLAUDE_PLUGIN_ROOT}";

struct Skill {
    name: &'static str,
    description: &'static str,
    body: &'static str,
}

/// A skill starts with lines about itself, between two lines of dashes.
fn skill((name, file): (&'static str, &'static str)) -> Skill {
    let (about, body) = file
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n"))
        .unwrap_or(("", file));
    let description = about
        .lines()
        .find_map(|line| line.strip_prefix("description: "))
        .unwrap_or_default();
    Skill {
        name,
        description,
        body: body.trim(),
    }
}

fn skills() -> impl Iterator<Item = Skill> {
    SKILLS.into_iter().map(skill)
}

/// Also what a command of the plugin's own scripts is replaced with.
fn without_plugin(text: &str) -> String {
    let mut text = INSTEAD
        .iter()
        .fold(text.to_owned(), |text, (own, instead)| {
            text.replace(own, instead)
        });
    while let Some(start) = text.find(OWN_SCRIPT) {
        let length = text[start + 1..].find('`').map(|end| end + 2);
        let end = length.map_or(text.len(), |length| start + length);
        text.replace_range(start..end, "the script in its answer");
    }
    text
}

pub(crate) fn list() -> Vec<Prompt> {
    let about = PromptArgument::new(ABOUT)
        .with_description("What it is about: files, a run, a campaign or a card, with the ID")
        .with_required(false);
    skills()
        .map(|skill| {
            let description = without_plugin(skill.description);
            Prompt::new(skill.name, Some(description), Some(vec![about.clone()]))
        })
        .collect()
}

/// The skill with those that it tells an agent to load, because an agent can't load a prompt.
pub(crate) fn get(name: &str, about: Option<&str>) -> Option<GetPromptResult> {
    let asked = skills().find(|skill| skill.name == name)?;
    // One that is needed can need others in turn.
    let mut others: Vec<Skill> = Vec::new();
    if asked.name != BASE {
        others.extend(skills().filter(|skill| skill.name == BASE));
        let mut texts = vec![asked.body];
        while let Some(text) = texts.pop() {
            for skill in skills() {
                let is_there = others.iter().any(|one| one.name == skill.name);
                if skill.name != asked.name
                    && !is_there
                    && text.contains(&format!("`{}`", skill.name))
                {
                    texts.push(skill.body);
                    others.push(skill);
                }
            }
        }
    }
    let mut parts = vec![format!(
        "Do what the part \"{}\" says. Where it says to load a skill, read the part with that name.",
        asked.name
    )];
    if let Some(about) = about.map(str::trim).filter(|about| !about.is_empty()) {
        parts.push(format!("It is about: {about}"));
    }
    let doubts = |skill: &Skill| skill.body.contains("sceptic");
    if doubts(&asked) || others.iter().any(doubts) {
        others.push(skill(DISPROVE));
    }
    for skill in std::iter::once(&asked).chain(&others) {
        // The list of all skills is of no use to an agent that has only these.
        let body = match skill.body.split_once("\n## The other skills") {
            Some((body, _)) if skill.name == BASE => body.trim_end(),
            _ => skill.body,
        };
        parts.push(format!(
            "---\n\nPart \"{}\"\n\n{}",
            skill.name,
            without_plugin(body)
        ));
    }
    let message = PromptMessage::new_text(Role::User, parts.join("\n\n"));
    Some(GetPromptResult::new(vec![message]).with_description(without_plugin(asked.description)))
}
