//! How the CLI reports a command-line or runtime error.

use std::process::ExitCode;

use clap::{ColorChoice, CommandFactory};

use crate::cli::Cli;
use crate::ui;

/// `veilbridge: <what happened>.` and a `fix:` line, wrapped to 80 columns with
/// hanging indents. Never prints a secret value: the messages come from the daemon
/// and name kinds, files and variables only.
pub(crate) fn print_runtime_error(e: &anyhow::Error) {
    let what = format!("{e:#}");
    let what = what.trim().trim_end_matches('.');
    let message = format!("veilbridge: {what}.");
    eprintln!("{}", ui::wrap(&message, 0, &ui::hanging("veilbridge: ")));
    let fix = format!("fix: {}", runtime_fix(what));
    eprintln!("{}", ui::wrap(&fix, 0, &ui::hanging("fix: ")));
}

pub(crate) fn report_clap_error(e: clap::Error) -> ExitCode {
    use clap::error::ErrorKind;
    if matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion) {
        let _ = e.print();
        return ExitCode::SUCCESS;
    }
    if e.kind() == ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand {
        // No arguments at all: the full help, and the usual 2 for "nothing was run".
        let mut cmd = Cli::command().color(ColorChoice::Never);
        print!("{}", cmd.render_help());
        return ExitCode::from(2);
    }
    let rendered = e.to_string();
    let mut lines = rendered.lines();
    let first = lines.next().unwrap_or("").trim();
    let what = first.strip_prefix("error: ").unwrap_or(first).trim_end_matches('.');
    let what = if what.ends_with(':') { what.to_string() } else { format!("{what}.") };
    eprintln!("veilbridge: {what}");
    // Clap's own detail lines (the missing arguments, Usage, ...) verbatim; the
    // trailing "For more information" line is replaced by our fix line.
    let details: Vec<&str> = rendered.lines().skip(1).filter(|l| !l.trim_start().starts_with("For more information")).collect();
    let start = details.iter().position(|l| !l.trim().is_empty()).unwrap_or(details.len());
    let end = details.iter().rposition(|l| !l.trim().is_empty()).map(|i| i + 1).unwrap_or(start);
    if start < end {
        eprintln!("{}", details[start..end].join("\n"));
    }
    eprintln!("fix: {}", clap_fix(&rendered, what.as_str()));
    ExitCode::from(2)
}

/// The closest command to fix a mistyped one, or the command path for a missing
/// argument, from what clap printed.
fn clap_fix(rendered: &str, what: &str) -> String {
    if what.starts_with("unrecognized subcommand") {
        let typed = quoted(what).first().cloned().unwrap_or_default();
        let candidates: Vec<String> = rendered
            .lines()
            .filter(|l| l.trim_start().starts_with("tip:"))
            .flat_map(quoted)
            .collect();
        if let Some(best) = closest(&typed, &candidates) {
            return format!("veilbridge {best}");
        }
        return "veilbridge --help".into();
    }
    let path = usage_command_path(rendered);
    if path.is_empty() { "veilbridge --help".into() } else { format!("veilbridge {path} --help") }
}

/// Every `'quoted'` word in a line.
fn quoted(line: &str) -> Vec<String> {
    line.split('\'').skip(1).step_by(2).map(str::to_string).collect()
}

/// The command path in clap's `Usage: veilbridge <path> [OPTIONS] ...` line.
fn usage_command_path(rendered: &str) -> String {
    let Some(usage) = rendered.lines().find_map(|l| l.trim().strip_prefix("Usage:")) else { return String::new() };
    let mut words = usage.split_whitespace();
    if words.next() != Some("veilbridge") {
        return String::new();
    }
    words.take_while(|w| !w.starts_with('-') && !w.starts_with('<') && !w.starts_with('[')).collect::<Vec<_>>().join(" ")
}

/// The candidate closest to `typed`, or None when none is close enough: a prefix
/// match (from 3 letters) or a Levenshtein distance of at most 2. A tie means no
/// clear winner, so the caller falls back to the help.
fn closest(typed: &str, candidates: &[String]) -> Option<String> {
    let score = |candidate: &str| {
        let distance = edit_distance(typed, candidate);
        if typed.chars().count() >= 3 && candidate.starts_with(typed) { 0 } else { distance }
    };
    let scored: Vec<(usize, &String)> = candidates.iter().map(|c| (score(c), c)).filter(|(s, _)| *s <= 2).collect();
    let best = scored.iter().map(|(s, _)| *s).min()?;
    let mut winners = scored.iter().filter(|(s, _)| *s == best);
    let (_, first) = winners.next()?;
    if winners.next().is_some() { None } else { Some((*first).clone()) }
}

/// Levenshtein distance, one row at a time.
fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let current = row[j + 1];
            row[j + 1] = (row[j + 1] + 1).min(row[j] + 1).min(previous + usize::from(ca != *cb));
            previous = current;
        }
    }
    row[b.len()]
}

/// A `run`/`shell` flag that no longer exists: the same `veilbridge:`/`fix:` shape as
/// every other error, and the usage exit code.
pub(crate) fn report_removed_flag(flag: &str, fix: &str) -> ExitCode {
    eprintln!("veilbridge: {flag} was removed.");
    eprintln!("fix: {fix}");
    ExitCode::from(2)
}

fn runtime_fix(what: &str) -> &'static str {
    if what.contains("daemon is not running") || what.contains("daemon did not start") { "veilbridge serve daemon" }
    else if what.contains("boot service") { "veilbridge service install" }
    else if what.contains("no published binary") || what.contains("update failed") { "veilbridge update --check" }
    else { "veilbridge --help" }
}
