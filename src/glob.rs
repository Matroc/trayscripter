//! Glob patterns for overrides and `.swiftbarignore`.
//!
//! The vocabulary is the one the patterns in the wild use: `*` (any sequence,
//! including `/`), `?` (one character), `[...]` and `[!...]` classes, `{a,b}`
//! alternation, `\` escaping the next character, and `**/` for "zero or more
//! directories". `**` must be a whole path component, as it is elsewhere.
//!
//! It replaces a dependency that brought a regular-expression engine for this;
//! the matcher below is a backtracking walk with a failed-state memo, which is
//! ample for patterns and paths of this size.

/// One piece of a compiled pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Atom {
    /// A literal character.
    Lit(char),
    /// `?`: one character, separator or not.
    One,
    /// `*`: any sequence, separator or not.
    Star,
    /// `**` at the end of the pattern: any sequence.
    AnyTail,
    /// `**/`: zero or more complete directories, each with its separator.
    StarDirs,
    /// `[...]`, with `[...]`'s `!`/`^` negation.
    Class {
        ranges: Vec<(char, char)>,
        negated: bool,
    },
}

/// A compiled pattern. Alternation produces one alternative per branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Glob {
    alternatives: Vec<Vec<Atom>>,
}

impl Glob {
    /// Compile `pattern`, or answer why it is not one.
    pub fn new(pattern: &str) -> Result<Self, String> {
        let expanded = expand_braces(pattern)?;
        let mut alternatives = Vec::with_capacity(expanded.len());
        for branch in expanded {
            alternatives.push(parse(&branch)?);
        }
        Ok(Self { alternatives })
    }

    /// Whether `path` matches, with `\` read as a separator (a Windows path and
    /// a pattern written with either separator mean the same thing).
    pub fn is_match(&self, path: &std::path::Path) -> bool {
        self.is_match_str(&path.to_string_lossy().replace('\\', "/"))
    }

    /// Whether the string matches.
    pub fn is_match_str(&self, path: &str) -> bool {
        let path = path.replace('\\', "/");
        self.alternatives.iter().any(|atoms| {
            let mut failed = std::collections::HashSet::new();
            matches_from(atoms, 0, &path, 0, &mut failed)
        })
    }
}

/// `{a,b,c}` expands to its branches, outermost first; a `{` with no `}` is an
/// error, which is what makes a typo visible instead of silently matching
/// nothing.
fn expand_braces(pattern: &str) -> Result<Vec<String>, String> {
    let Some(open) = find_unescaped(pattern, '{') else {
        if find_unescaped(pattern, '}').is_some() {
            return Err("unmatched }".to_string());
        }
        return Ok(vec![pattern.to_string()]);
    };
    let Some(close) = matching_brace(pattern, open) else {
        return Err("unmatched {".to_string());
    };
    let body = &pattern[open + 1..close];
    let head = &pattern[..open];
    let tail = &pattern[close + 1..];
    let mut out = Vec::new();
    for branch in split_branches(body) {
        let joined = format!("{head}{branch}{tail}");
        out.extend(expand_braces(&joined)?);
    }
    Ok(out)
}

fn find_unescaped(pattern: &str, needle: char) -> Option<usize> {
    let mut escaped = false;
    for (index, c) in pattern.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' => escaped = true,
            _ if c == needle => return Some(index),
            _ => {}
        }
    }
    None
}

fn matching_brace(pattern: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut escaped = false;
    for (index, c) in pattern
        .char_indices()
        .skip_while(|(index, _)| *index < open)
    {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn split_branches(body: &str) -> Vec<String> {
    let mut branches = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    let mut escaped = false;
    for c in body.chars() {
        if escaped {
            current.push('\\');
            current.push(c);
            escaped = false;
            continue;
        }
        match c {
            '\\' => escaped = true,
            '{' => {
                depth += 1;
                current.push(c);
            }
            '}' => {
                depth -= 1;
                current.push(c);
            }
            ',' if depth == 0 => {
                branches.push(std::mem::take(&mut current));
            }
            _ => current.push(c),
        }
    }
    if escaped {
        current.push('\\');
    }
    branches.push(current);
    branches
}

/// One brace-free pattern as atoms.
fn parse(pattern: &str) -> Result<Vec<Atom>, String> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut atoms = Vec::with_capacity(chars.len());
    let mut index = 0usize;
    // A `**` is only a whole component: `a**b` is a typo, not a pattern.
    let component_start = |index: usize| index == 0 || chars[index - 1] == '/';
    while index < chars.len() {
        match chars[index] {
            '\\' => {
                let Some(next) = chars.get(index + 1) else {
                    return Err("a pattern cannot end with \\".to_string());
                };
                atoms.push(Atom::Lit(*next));
                index += 2;
            }
            '*' => {
                let stars = chars[index..].iter().take_while(|c| **c == '*').count();
                if stars >= 2 {
                    if !component_start(index) {
                        return Err("** must form a whole path component, as in a/**/b".to_string());
                    }
                    if chars.get(index + stars) == Some(&'/') {
                        atoms.push(Atom::StarDirs);
                        index += stars + 1;
                    } else if index + stars == chars.len() {
                        atoms.push(Atom::AnyTail);
                        index += stars;
                    } else {
                        return Err("** must form a whole path component, as in a/**/b".to_string());
                    }
                } else {
                    atoms.push(Atom::Star);
                    index += 1;
                }
            }
            '?' => {
                atoms.push(Atom::One);
                index += 1;
            }
            '[' => {
                let (atom, next) = parse_class(&chars, index)?;
                atoms.push(atom);
                index = next;
            }
            ']' => {
                // A `]` outside a class is literal, as it is elsewhere.
                atoms.push(Atom::Lit(']'));
                index += 1;
            }
            c => {
                atoms.push(Atom::Lit(c));
                index += 1;
            }
        }
    }
    Ok(atoms)
}

fn parse_class(chars: &[char], open: usize) -> Result<(Atom, usize), String> {
    let mut index = open + 1;
    let mut negated = false;
    if matches!(chars.get(index), Some('!') | Some('^')) {
        negated = true;
        index += 1;
    }
    let mut ranges: Vec<(char, char)> = Vec::new();
    let mut first = true;
    loop {
        let Some(&c) = chars.get(index) else {
            return Err("unterminated [".to_string());
        };
        if c == ']' && !first {
            return Ok((Atom::Class { ranges, negated }, index + 1));
        }
        first = false;
        // A range needs a following `-x` that is not the closing bracket.
        if chars.get(index + 1) == Some(&'-') && chars.get(index + 2).is_some_and(|d| *d != ']') {
            let low = c;
            let high = chars[index + 2];
            if high < low {
                return Err(format!("empty range {low}-{high} in a [class]"));
            }
            ranges.push((low, high));
            index += 3;
            continue;
        }
        ranges.push((c, c));
        index += 1;
    }
}

fn matches_from(
    atoms: &[Atom],
    at: usize,
    path: &str,
    pos: usize,
    failed: &mut std::collections::HashSet<(usize, usize)>,
) -> bool {
    if at == atoms.len() {
        return pos == path.len();
    }
    // Only failures are remembered: a state that succeeded must answer "yes"
    // again when another path reaches it.
    if failed.contains(&(at, pos)) {
        return false;
    }
    let rest = &path[pos..];
    let ok = match &atoms[at] {
        Atom::Lit(c) => {
            rest.starts_with(*c) && matches_from(atoms, at + 1, path, pos + c.len_utf8(), failed)
        }
        Atom::One => rest
            .chars()
            .next()
            .is_some_and(|c| matches_from(atoms, at + 1, path, pos + c.len_utf8(), failed)),
        Atom::Star | Atom::AnyTail => (pos..=path.len())
            .filter(|p| path.is_char_boundary(*p))
            .any(|p| matches_from(atoms, at + 1, path, p, failed)),
        Atom::StarDirs => {
            // Zero directories, or one more, then the rest.
            matches_from(atoms, at + 1, path, pos, failed)
                || rest
                    .match_indices('/')
                    .any(|(offset, _)| matches_from(atoms, at + 1, path, pos + offset + 1, failed))
        }
        Atom::Class { ranges, negated } => rest.chars().next().is_some_and(|c| {
            let inside = ranges.iter().any(|(low, high)| *low <= c && c <= *high);
            inside != *negated && matches_from(atoms, at + 1, path, pos + c.len_utf8(), failed)
        }),
    };
    if !ok {
        let _ = failed.insert((at, pos));
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::Glob;

    fn m(pattern: &str, path: &str) -> bool {
        Glob::new(pattern).expect(pattern).is_match_str(path)
    }

    /// `**/` covers zero directories too: this is the form override patterns
    /// use, and the relative name of a root file has no separator.
    #[test]
    fn a_recursive_prefix_covers_zero_directories() {
        assert!(m("**/*.off.sh", "x.off.sh"));
        assert!(m("**/*.off.sh", "a/b/x.off.sh"));
        assert!(m("**/*.off.sh", "/plugins/x.off.sh"));
        assert!(!m("**/*.off.sh", "x.sh"));
        assert!(!m("**/*.off.sh", "a/x.off.sh.bak"));
    }

    /// A single `*` crosses separators, which is what the patterns in the
    /// fixture tree rely on.
    #[test]
    fn a_star_crosses_separators() {
        assert!(m("plugins/*", "plugins/a/b.sh"));
        assert!(m("*", "a/b"));
        assert!(m("a*b", "a/x/y/b"));
    }

    #[test]
    fn classes_questions_and_braces() {
        assert!(m("file[0-9].sh", "file7.sh"));
        assert!(!m("file[0-9].sh", "fileX.sh"));
        assert!(m("file[!0-9].sh", "fileX.sh"));
        assert!(m("file?.sh", "file7.sh"));
        assert!(!m("file?.sh", "file77.sh"));
        assert!(m("{a,b}.sh", "a.sh"));
        assert!(m("{a,b}.sh", "b.sh"));
        assert!(!m("{a,b}.sh", "c.sh"));
        assert!(m("x{1,2}y[z]", "x2yz"));
    }

    #[test]
    fn an_escaped_character_is_literal() {
        assert!(m("a\\*b", "a*b"));
        assert!(!m("a\\*b", "axb"));
    }

    #[test]
    fn windows_separators_read_as_separators() {
        assert!(m("**/x.sh", "C:\\plugins\\x.sh"));
    }

    /// A typo is reported, because a pattern that silently matches nothing
    /// hides files the author meant to override.
    #[test]
    fn malformed_patterns_are_refused() {
        assert!(Glob::new("[abc").is_err());
        assert!(Glob::new("{a,b").is_err());
        assert!(Glob::new("a**b").is_err());
        assert!(Glob::new("a\\").is_err());
        assert!(Glob::new("[z-a]").is_err());
    }

    #[test]
    fn an_empty_pattern_matches_only_the_empty_string() {
        assert!(m("", ""));
        assert!(!m("", "a"));
    }
}
