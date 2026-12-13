// SPDX-License-Identifier: GPL-3.0-or-later
//! Reading a settings file that TOML rejects only because a key or a table is written twice
//! (review B7: one repeated key in `[appearance]` used to reset every setting). The last value
//! wins, as in most config formats; the caller still reports the file as corrupt so the first
//! save keeps a `.corrupt` copy of it.

/// `text` with every key that repeats inside one table kept only at its last place, and a table
/// header that repeats dropped (its keys join the first table). A line-level pass: it knows
/// `[table]` headers and `key = value` lines, and leaves everything else (comments, the lines of a
/// multi-line value) alone.
// ponytail: line-based, not a parser; a key quoted with `=` inside, or a dotted key, is not
// understood and stays as written (the strict parse then fails again: still Corrupt).
pub(crate) fn last_wins(text: &str) -> String {
    // group 0 is what comes before the first header; then one group per distinct header, in
    // first-seen order, each: its header, then its lines
    let mut names: Vec<&str> = vec![""];
    let mut groups: Vec<Vec<&str>> = vec![Vec::new()];
    let mut at: std::collections::HashMap<(usize, &str), usize> = std::collections::HashMap::new();
    let mut now = 0usize;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') && !t.starts_with("[[") {
            let name = t.split('#').next().unwrap_or(t).trim();
            now = match names.iter().position(|n| *n == name) {
                Some(j) => j,
                None => {
                    names.push(name);
                    groups.push(vec![line]);
                    names.len() - 1
                }
            };
            continue;
        }
        if let Some((key, _)) = t.split_once('=') {
            let key = key.trim();
            if !key.is_empty()
                && !key.contains(['#', '"', '\'', ' ', '.'])
                && let Some(old) = at.insert((now, key), groups[now].len())
            {
                groups[now][old] = "";
            }
        }
        groups[now].push(line);
    }
    groups.concat().join("\n")
}
