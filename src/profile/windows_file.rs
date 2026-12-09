/*
 * XRef — the time windows `profile report --windows` reads: a list, or the lines of a log
 * Copyright (c) 2026 Alexander Panasenko
 * Contact: alex@prod.codes
 * Author: https://prod.codes/about/
 * Project: https://github.com/alex09x/xref
 * SPDX-License-Identifier: MIT OR Apache-2.0
 */

//! A windows file lists one window per line, `FROM TO [LABEL]`, in seconds on the recording's
//! clock; blank lines and lines starting with `#` are skipped. With a log pattern the file is a
//! program's log instead, and each line the pattern matches gives a window.

use super::time_range::{Clock, TimeRange, parse_seconds, scaled};
use super::timeline::MAX_WINDOWS;
use std::io::BufRead;
use std::path::Path;

/// The windows of `path`: its lines, or with `pattern` the log lines the pattern matches.
pub fn read(path: &Path, pattern: Option<&str>) -> Result<Vec<TimeRange>, String> {
    read_up_to(path, pattern, MAX_WINDOWS, false)
}

/// `read`, with at most `limit` windows: a log of every block of a run holds thousands. With
/// `skip_empty`, a log line whose window is empty (a block that took 0 ms) gives none instead of
/// an error.
pub fn read_up_to(
    path: &Path,
    pattern: Option<&str>,
    limit: usize,
    skip_empty: bool,
) -> Result<Vec<TimeRange>, String> {
    let pattern = pattern.map(Pattern::parse).transpose()?;
    let file = std::fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut windows = Vec::new();
    for (index, line) in std::io::BufReader::new(file).split(b'\n').enumerate() {
        let line = line.map_err(|error| format!("{}: {error}", path.display()))?;
        // A log may hold bytes that are not UTF-8; the window's own fields are ASCII.
        let line = String::from_utf8_lossy(&line);
        let number = index + 1;
        let window = pattern
            .as_ref()
            .map_or_else(|| listed(&line), |pattern| pattern.window(&line, number, skip_empty))
            .map_err(|error| format!("{} line {number}: {error}", path.display()))?;
        windows.extend(window);
        if windows.len() > limit {
            return Err(format!("{}: more than {limit} windows; report fewer at once", path.display()));
        }
    }
    if windows.is_empty() {
        let what = if pattern.is_some() { "no line matches the --log-pattern" } else { "no windows in it" };
        return Err(format!("{}: {what}", path.display()));
    }
    Ok(windows)
}

/// Whether the log pattern `pattern` reads a label from each line (`{label}`).
pub fn has_label(pattern: &str) -> Result<bool, String> {
    Ok(Pattern::parse(pattern)?.pieces.iter().any(|piece| matches!(piece, Piece::Label)))
}

/// The window of a line `FROM TO [LABEL]`, or none for a blank line or a comment.
fn listed(line: &str) -> Result<Option<TimeRange>, String> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return Ok(None);
    }
    let (from, rest) = word(line);
    let (to, label) = word(rest);
    if to.is_empty() {
        return Err("a window is FROM TO [LABEL], in seconds on the recording's clock".into());
    }
    let (from_ns, to_ns) = (parse_seconds(from)?, parse_seconds(to)?);
    if to_ns <= from_ns {
        return Err(format!("the window ends at {to} before it starts at {from}"));
    }
    let label = (!label.is_empty()).then(|| label.to_owned());
    Ok(Some(TimeRange { from_ns, to_ns: Some(to_ns), clock: Clock::Recording, label }))
}

/// The first word of `text` and what follows it, trimmed.
fn word(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    text.find(char::is_whitespace).map_or((text, ""), |end| (&text[..end], text[end..].trim()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Start,
    End,
    Duration,
}

#[derive(Debug, PartialEq, Eq)]
enum Piece {
    /// Text looked for in the line, after what came before it.
    Text(String),
    /// A number right there, in units of this many nanoseconds.
    Time(Field, u64),
    /// A word right there, up to a space or the next text.
    Label,
}

/// Fields read from log lines: `slow step name={label} end={end} took_ms={duration_ms}`.
#[derive(Debug)]
pub struct Pattern {
    pieces: Vec<Piece>,
}

impl Pattern {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut pieces = Vec::new();
        let mut rest = text;
        while let Some(open) = rest.find('{') {
            if open > 0 {
                pieces.push(Piece::Text(rest[..open].to_owned()));
            }
            let close = rest[open..].find('}').ok_or("a { in the --log-pattern is not closed")? + open;
            pieces.push(placeholder(&rest[open + 1..close])?);
            rest = &rest[close + 1..];
        }
        if !rest.is_empty() {
            pieces.push(Piece::Text(rest.to_owned()));
        }
        let count = |field| pieces.iter().filter(|piece| matches!(piece, Piece::Time(f, _) if *f == field)).count();
        let (start, end, duration) = (count(Field::Start), count(Field::End), count(Field::Duration));
        if start > 1 || end > 1 || duration > 1 || start + end + duration != 2 {
            return Err("the --log-pattern needs two of the fields start, end and duration, each once".into());
        }
        if pieces.windows(2).any(|pair| !matches!(pair[0], Piece::Text(_)) && !matches!(pair[1], Piece::Text(_))) {
            return Err("two fields of the --log-pattern need text between them".into());
        }
        Ok(Self { pieces })
    }

    /// The window line `number` gives, or none when the pattern does not match it.
    fn window(&self, line: &str, number: usize, skip_empty: bool) -> Result<Option<TimeRange>, String> {
        let mut at = 0;
        let mut times: [Option<u64>; 3] = [None; 3];
        let mut labels = Vec::new();
        for (index, piece) in self.pieces.iter().enumerate() {
            let tail = &line[at..];
            match piece {
                Piece::Text(text) => {
                    let Some(found) = tail.find(text.as_str()) else { return Ok(None) };
                    at += found + text.len();
                }
                Piece::Time(field, unit) => {
                    let length = number_length(tail.as_bytes());
                    if length == 0 {
                        return Ok(None);
                    }
                    let digits = &tail[..length];
                    let value = scaled(digits, *unit).ok_or_else(|| format!("{digits:?} is not a time"))?;
                    times[*field as usize] = Some(value);
                    at += length;
                }
                Piece::Label => {
                    let stop = match self.pieces.get(index + 1) {
                        Some(Piece::Text(next)) => next.chars().next().filter(|c| !c.is_whitespace()),
                        _ => None,
                    };
                    let length = tail.find(|c: char| c.is_whitespace() || Some(c) == stop).unwrap_or(tail.len());
                    if length == 0 {
                        return Ok(None);
                    }
                    labels.push(&tail[..length]);
                    at += length;
                }
            }
        }
        let (begin, end) = match times {
            [Some(start), Some(end), None] => (start, end),
            [Some(start), None, Some(duration)] => {
                (start, start.checked_add(duration).ok_or("the window ends too late")?)
            }
            [None, Some(end), Some(duration)] => {
                (end.checked_sub(duration).ok_or("the duration is longer than the time it ends at")?, end)
            }
            _ => return Err("the line gives no window".into()),
        };
        if end <= begin {
            return if skip_empty { Ok(None) } else { Err("the window is empty: it ends before it starts".into()) };
        }
        let label = if labels.is_empty() { format!("line {number}") } else { labels.join(" ") };
        Ok(Some(TimeRange { from_ns: begin, to_ns: Some(end), clock: Clock::Recording, label: Some(label) }))
    }
}

/// The length of the number `text` starts with: digits, and a fraction when a digit follows the
/// point (`12.5`, but `10` of `10..20`).
fn number_length(text: &[u8]) -> usize {
    let digits =
        |from: usize| text.get(from..).map_or(0, |tail| tail.iter().take_while(|b| b.is_ascii_digit()).count());
    let whole = digits(0);
    match digits(whole + 1) {
        fraction if fraction > 0 && text.get(whole) == Some(&b'.') => whole + 1 + fraction,
        _ => whole,
    }
}

/// A field of the pattern: `label`, or `start`, `end` or `duration` with a unit (`_s`, the
/// default, `_ms`, `_us` or `_ns`).
fn placeholder(name: &str) -> Result<Piece, String> {
    if name == "label" {
        return Ok(Piece::Label);
    }
    let (field, unit) = name.split_once('_').unwrap_or((name, "s"));
    let field = match field {
        "start" => Field::Start,
        "end" => Field::End,
        "duration" => Field::Duration,
        _ => return Err(format!("unknown field {{{name}}}: use {{start}}, {{end}}, {{duration}} or {{label}}")),
    };
    let unit = match unit {
        "s" => 1_000_000_000,
        "ms" => 1_000_000,
        "us" => 1000,
        "ns" => 1,
        _ => return Err(format!("unknown unit in {{{name}}}: use _s, _ms, _us or _ns")),
    };
    Ok(Piece::Time(field, unit))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(from_ns: u64, to_ns: u64, label: Option<&str>) -> TimeRange {
        TimeRange { from_ns, to_ns: Some(to_ns), clock: Clock::Recording, label: label.map(str::to_owned) }
    }

    #[test]
    fn a_list_gives_a_window_per_line() {
        assert_eq!(listed("  # slow steps"), Ok(None));
        assert_eq!(listed(""), Ok(None));
        assert_eq!(
            listed("5021.250 5022.875  compaction 12 "),
            Ok(Some(clock(5_021_250_000_000, 5_022_875_000_000, Some("compaction 12"))))
        );
        assert_eq!(listed("1 2"), Ok(Some(clock(1_000_000_000, 2_000_000_000, None))));
        assert!(listed("2 1").is_err_and(|error| error.contains("before it starts")));
        assert!(listed("5").is_err() && listed("5 x").is_err());
    }

    #[test]
    fn a_pattern_reads_a_window_from_a_log_line() -> Result<(), String> {
        let pattern = Pattern::parse("slow step name={label} end_ns={end_ns} took_ms={duration_ms}")?;
        let line = "12:00:01 slow step name=compaction id=12 end_ns=5022875000000 rows=91 took_ms=1625";
        assert_eq!(
            pattern.window(line, 4, false)?,
            Some(clock(5_021_250_000_000, 5_022_875_000_000, Some("compaction")))
        );
        assert_eq!(pattern.window("slow query name=x end_ns=5 took_ms=1", 1, false)?, None);
        // Without a label the window is named by its line.
        let pattern = Pattern::parse(" ms={duration_ms} at={start}")?;
        let window = pattern.window("slow step name=flush total_ms=1 ms=9334 at=12.5", 7, false)?;
        assert_eq!(window, Some(clock(12_500_000_000, 21_834_000_000, Some("line 7"))));
        // A field at the start of a line: the second column of `SECONDS SECONDS TEXT`.
        let pattern = Pattern::parse(" {end} slow step took_ms={duration_ms}")?;
        let window = pattern.window("1790000000.500000 5022.875 slow step took_ms=1625", 1, false)?;
        assert_eq!(window, Some(clock(5_021_250_000_000, 5_022_875_000_000, Some("line 1"))));
        // A label stops at the text after it.
        let pattern = Pattern::parse("step={label},{start_ns}..{end_ns}")?;
        assert_eq!(pattern.window("step=fees,10..20", 1, false)?, Some(clock(10, 20, Some("fees"))));
        assert!(pattern.window("step=fees,20..10", 1, false).is_err_and(|error| error.contains("empty")));
        assert!(pattern.window("step=fees,1.5..2", 1, false).is_err_and(|error| error.contains("not a time")));
        // A log of every block may hold a block that took no time: skipped when asked.
        assert_eq!(pattern.window("step=fees,20..20", 1, true)?, None);
        assert!(has_label("step={label},{start_ns}..{end_ns}")? && !has_label(" ms={duration_ms} at={start}")?);
        Ok(())
    }

    #[test]
    fn a_pattern_needs_two_times_with_text_between_fields() {
        for bad in
            ["end_ns={start_ns}", "{start}{end}", "a={start} b={start}", "a={begin} b={end}", "a={start_m} b={end}"]
        {
            assert!(Pattern::parse(bad).is_err(), "{bad}");
        }
        assert!(Pattern::parse("a={start").is_err());
        assert!(Pattern::parse("a={start} b={end} c={duration}").is_err());
        assert!(Pattern::parse("a={start} b={duration_us} {label}").is_ok());
    }
}
