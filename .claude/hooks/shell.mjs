// Splits a shell command line into simple commands. Good enough to spot what a command does to
// files; it is a guard against slips, not against someone set on hiding a command.

/** Returns [{ words, redirects, variables }], including those inside `sh -c "..."`. */
export function commands(text) {
  const found = [];
  let words = [];
  let redirects = [];
  let word = null;
  let redirecting = false;

  const endWord = () => {
    if (word === null) return;
    if (redirecting) redirects.push(word);
    else words.push(word);
    redirecting = false;
    word = null;
  };
  const endCommand = () => {
    endWord();
    if (words.length > 0 || redirects.length > 0) found.push(simplify(words, redirects));
    words = [];
    redirects = [];
  };

  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (c === "\\") {
      i++;
      if (text[i] !== "\n") word = (word ?? "") + (text[i] ?? "");
    } else if (c === "'" || c === '"') {
      word ??= "";
      for (i++; i < text.length && text[i] !== c; i++) {
        if (c === '"' && text[i] === "\\") i++;
        word += text[i] ?? "";
      }
    } else if (c === ">") {
      // `2>` and `&>` are redirects too, and their prefix isn't a word.
      if (word !== null && /^\d+$/.test(word)) word = null;
      endWord();
      while (text[i + 1] === ">" || text[i + 1] === "|") i++;
      if (text[i + 1] === "&") i++;
      redirecting = true;
    } else if (/[;&|\n(){}]/.test(c) && !(/[{}]/.test(c) && word !== null)) {
      endCommand();
    } else if (/\s/.test(c)) {
      endWord();
    } else {
      word = (word ?? "") + c;
    }
  }
  endCommand();
  return found.flatMap((command) => [command, ...nested(command)]);
}

function simplify(words, redirects) {
  const rest = [...words];
  const variables = [];
  while (rest.length > 0) {
    if (/^\w+=/.test(rest[0])) variables.push(rest.shift());
    else if (/^(sudo|env|command|exec|time|nohup|then|do|else|!|xargs)$/.test(rest[0]))
      rest.shift();
    else break;
  }
  if (rest.length > 0) rest[0] = rest[0].split("/").at(-1);
  return { words: rest, redirects, variables };
}

function nested({ words }) {
  if (!/^(ba|z|da)?sh$/.test(words[0] ?? ""))
    return words[0] === "eval" ? commands(words.slice(1).join(" ")) : [];
  const flag = words.findIndex((word) => /^-[a-z]*c$/.test(word));
  return flag > 0 && words[flag + 1] ? commands(words[flag + 1]) : [];
}
