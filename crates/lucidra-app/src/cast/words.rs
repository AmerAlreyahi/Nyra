// SPDX-License-Identifier: GPL-3.0-or-later
//! A subtitle file as the one kind a TV reads, WebVTT. What can't be read for sure (an old file in its country's own
//! letters, subtitles made of pictures) is no guess: the film is made with them in the picture instead.
use std::fmt::Write;
use std::path::Path;

/// No subtitle file is larger.
const LARGEST: u64 = 8 * 1024 * 1024;

/// `file` in WebVTT, each line `delay` seconds later; `None` when it is not a text this reads.
pub fn vtt(file: &Path, delay: f64) -> Option<String> {
    let long = std::fs::metadata(file).ok().filter(|m| m.is_file())?.len();
    if long > LARGEST {
        return None;
    }
    let text = decode(&std::fs::read(file).ok()?)?;
    let end = file.extension()?.to_str()?.to_ascii_lowercase();
    let cues = match end.as_str() {
        "srt" | "vtt" => blocks(&text),
        "ass" | "ssa" => events(&text),
        _ => return None,
    };
    write(cues, delay)
}

fn decode(bytes: &[u8]) -> Option<String> {
    let units = |from: fn([u8; 2]) -> u16| -> Option<String> {
        let units: Vec<u16> = bytes[2..].as_chunks().0.iter().map(|c| from(*c)).collect();
        String::from_utf16(&units).ok()
    };
    let text = match bytes {
        [0xff, 0xfe, ..] => units(u16::from_le_bytes)?,
        [0xfe, 0xff, ..] => units(u16::from_be_bytes)?,
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8(rest.to_vec()).ok()?,
        _ => String::from_utf8(bytes.to_vec()).ok()?,
    };
    Some(text.replace("\r\n", "\n").replace('\r', "\n"))
}

struct Cue {
    from: f64,
    to: f64,
    /// What a WebVTT file says about its place.
    place: String,
    text: String,
}

fn write(mut cues: Vec<Cue>, delay: f64) -> Option<String> {
    if cues.is_empty() {
        return None;
    }
    // (the TV goes through them in order)
    cues.sort_by(|a, b| a.from.total_cmp(&b.from));
    let mut out = String::from("WEBVTT\n");
    for c in cues {
        let (from, to) = ((c.from + delay).max(0.0), c.to + delay);
        if to <= from {
            continue;
        }
        let _ = write!(
            out,
            "\n{} --> {}{}\n{}\n",
            clock(from),
            clock(to),
            c.place,
            c.text
        );
    }
    Some(out)
}

fn clock(at: f64) -> String {
    let ms = (at * 1000.0).round() as u64;
    let (h, m, s) = (ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60);
    format!("{h:02}:{m:02}:{s:02}.{:03}", ms % 1000)
}

/// "1:02:03,5", "02:03.500".
fn time(text: &str) -> Option<f64> {
    let parts: Vec<f64> = (text.trim().split(':'))
        .map(|p| p.replace(',', ".").parse().ok().filter(|n| *n >= 0.0))
        .collect::<Option<_>>()?;
    (2..=3)
        .contains(&parts.len())
        .then(|| parts.iter().fold(0.0, |all, p| all * 60.0 + p))
}

/// SubRip and WebVTT: a line of times, then the words until an empty line.
fn blocks(text: &str) -> Vec<Cue> {
    let mut cues = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let Some((from, rest)) = line.split_once("-->") else {
            continue;
        };
        let rest = rest.trim();
        let (to, place) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let (Some(from), Some(to)) = (time(from), time(to)) else {
            continue;
        };
        let words: Vec<String> = (lines.by_ref())
            .take_while(|l| !l.trim().is_empty())
            .map(clean)
            .collect();
        // (SubRip's own "X1:…" there is about a picture's corners)
        let place = match place.contains(':') && !place.contains("X1") {
            true => format!(" {}", place.trim()),
            false => String::new(),
        };
        cues.push(Cue {
            from,
            to,
            place,
            text: words.join("\n"),
        });
    }
    cues.retain(|c| !c.text.trim().is_empty());
    cues
}

/// SubStation's events; their looks are left behind, their lines are not.
fn events(text: &str) -> Vec<Cue> {
    let mut fields: Vec<String> = Vec::new();
    let mut cues = Vec::new();
    for line in text.lines() {
        if let Some(names) = line.strip_prefix("Format:") {
            fields = names.split(',').map(|n| n.trim().to_lowercase()).collect();
            continue;
        }
        let Some(says) = line.strip_prefix("Dialogue:") else {
            continue;
        };
        let parts: Vec<&str> = says.splitn(fields.len().max(1), ',').collect();
        let field = |name: &str| parts.get(fields.iter().position(|f| f == name)?).copied();
        let (Some(from), Some(to), Some(words)) = (
            field("start").and_then(time),
            field("end").and_then(time),
            field("text"),
        ) else {
            continue;
        };
        let mut plain = String::new();
        let mut inside = false;
        // (a drawing is no words)
        if words.contains("\\p1") {
            continue;
        }
        for c in words.chars() {
            match c {
                '{' => inside = true,
                '}' => inside = false,
                c if !inside => plain.push(c),
                _ => {}
            }
        }
        let plain = plain
            .replace("\\N", "\n")
            .replace("\\n", "\n")
            .replace("\\h", " ");
        let words: Vec<String> = (plain.lines())
            .filter(|l| !l.trim().is_empty())
            .map(clean)
            .collect();
        if !words.is_empty() {
            cues.push(Cue {
                from,
                to,
                place: String::new(),
                text: words.join("\n"),
            });
        }
    }
    cues
}

/// Leaves slanted, bold and underlined words so, and makes the rest plain text.
fn clean(line: &str) -> String {
    const KEPT: [&str; 6] = ["<i>", "</i>", "<b>", "</b>", "<u>", "</u>"];
    let mut out = String::new();
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        if c == '<'
            && let Some(end) = rest.find('>')
        {
            let tag = rest[..=end].to_ascii_lowercase();
            let name = tag.trim_start_matches(['<', '/']);
            if name.starts_with(|c: char| c.is_ascii_alphabetic()) {
                if KEPT.contains(&tag.as_str()) {
                    out += &tag;
                }
                rest = &rest[end + 1..];
                continue;
            }
        }
        // (SubRip files carry SubStation's places now and then: "{\an8}")
        if rest.starts_with("{\\")
            && let Some(end) = rest.find('}')
        {
            rest = &rest[end + 1..];
            continue;
        }
        match c {
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '&' if !rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '#') => {
                out += "&amp;";
            }
            c => out.push(c),
        }
        rest = &rest[c.len_utf8()..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(name: &str, bytes: &[u8], delay: f64) -> Option<String> {
        let dir = std::env::temp_dir().join(format!("nyra-words-{}-{name}", std::process::id()));
        std::fs::write(&dir, bytes).unwrap();
        let made = vtt(&dir, delay);
        let _ = std::fs::remove_file(&dir);
        made
    }

    const SRT: &str = "1\r\n00:00:01,500 --> 00:00:03,000\r\n<font color=red>Tea & <I>salt</I></font>\r\n\
                       {\\an8}a < b\r\n\r\n2\r\n0:01:02,5 --> 1:00:00,25\r\nLast\r\n";

    /// AC-CAST-5: a subtitle file beside the film goes to the TV as text, its delay in it.
    #[test]
    fn ac_cast_5_subtitle_files_for_a_tv() {
        let want = "WEBVTT\n\n00:00:01.500 --> 00:00:03.000\nTea &amp; <i>salt</i>\na &lt; b\n\n\
                    00:01:02.500 --> 01:00:00.250\nLast\n";
        assert_eq!(read("a.srt", SRT.as_bytes(), 0.0).unwrap(), want);
        let wide: Vec<u8> = [0xff, 0xfe]
            .into_iter()
            .chain(SRT.encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(read("b.srt", &wide, 0.0).unwrap(), want);
        let early = read("c.srt", SRT.as_bytes(), -2.0).unwrap();
        assert!(early.contains("00:00:00.000 --> 00:00:01.000"), "{early}");
        assert!(!read("d.srt", SRT.as_bytes(), -4.0).unwrap().contains("Tea"));
        let own = "WEBVTT\n\nNOTE hello\n\n00:05.000 --> 00:06.000 line:10%\nمرحبا\n";
        let made = read("e.vtt", own.as_bytes(), 0.0).unwrap();
        assert!(
            made.contains("00:00:05.000 --> 00:00:06.000 line:10%\nمرحبا"),
            "{made}"
        );
    }

    #[test]
    fn ac_cast_5_substation_files_for_a_tv() {
        let ass = "[Events]\nFormat: Layer, Start, End, Style, Text\n\
                   Dialogue: 0,0:00:05.00,0:00:06.00,Main,{\\i1}Yes, and\\Nno\n\
                   Dialogue: 0,0:00:01.00,0:00:02.00,Main,First\n\
                   Dialogue: 0,0:00:01.00,0:00:02.00,Main,{\\p1}m 0 0 l 10 10\n";
        let want = "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nFirst\n\n\
                    00:00:05.000 --> 00:00:06.000\nYes, and\nno\n";
        assert_eq!(read("f.ass", ass.as_bytes(), 0.0).unwrap(), want);
    }

    /// AC-CAST-5: a file this can't read for sure is drawn into the picture by the player that can.
    #[test]
    fn ac_cast_5_no_guessing_at_subtitles() {
        let old = b"1\n00:00:01,000 --> 00:00:02,000\n\xe3\xd1\xcd\xc8\xc7\n";
        assert_eq!(read("g.srt", old, 0.0), None);
        assert_eq!(read("h.sub", SRT.as_bytes(), 0.0), None);
        assert_eq!(read("i.srt", b"", 0.0), None);
        assert_eq!(vtt(Path::new("/nowhere/at/all.srt"), 0.0), None);
    }
}
