//! The quiet console's shared terminal bits: semantic styles that only color a terminal,
//! 80-column wrapping, prompts read from `/dev/tty`, and the one Ctrl-C handler that the
//! interactive commands share.

use std::io::{BufRead, IsTerminal, Write};
use std::sync::{Mutex, Once, OnceLock};

/// ANSI colors are used only on a terminal that has not opted out with `NO_COLOR`
/// and is not a dumb terminal.
fn colors_on(is_tty: bool) -> bool {
    is_tty && std::env::var_os("NO_COLOR").is_none() && std::env::var_os("TERM").is_none_or(|t| t != "dumb")
}

/// The 4-column mark vocabulary: a mark, then one space, then the step or detail.
pub const OK: &str = "ok  ";
pub const WARN: &str = "warn";
pub const FAIL: &str = "FAIL";

/// The four meanings the console uses, plus a heading and an accent for menus and plans.
#[derive(Clone, Copy)]
pub struct Style {
    enabled: bool,
}

impl Style {
    /// Colors only when standard output is a terminal.
    pub fn stdout() -> Style {
        Style { enabled: colors_on(std::io::stdout().is_terminal()) }
    }

    /// Colors only when standard error is a terminal.
    pub fn stderr() -> Style {
        Style { enabled: colors_on(std::io::stderr().is_terminal()) }
    }

    /// Never colors: for text that is piped or captured.
    pub fn plain() -> Style {
        Style { enabled: false }
    }

    fn paint(self, text: &str, code: &str) -> String {
        if self.enabled { format!("\x1b[{code}m{text}\x1b[0m") } else { text.to_string() }
    }

    /// A step that worked.
    pub fn ok(self, text: &str) -> String {
        self.paint(text, "32")
    }

    /// Something to look at, but not a failure.
    pub fn warn(self, text: &str) -> String {
        self.paint(text, "33")
    }

    /// Something is wrong.
    pub fn fail(self, text: &str) -> String {
        self.paint(text, "31")
    }

    /// A menu number, a plan step or another highlight.
    pub fn accent(self, text: &str) -> String {
        self.paint(text, "1;36")
    }
}

/// Wrap `text` at 80 columns. `start_col` is the column the first line begins at and
/// `indent` is printed before every continuation line (a hanging indent).
pub fn wrap(text: &str, start_col: usize, indent: &str) -> String {
    let mut out = String::new();
    let mut col = start_col;
    let mut fresh = true;
    for word in text.split_whitespace() {
        let needed = word.chars().count() + if fresh { 0 } else { 1 };
        if !fresh && col + needed > 80 {
            out.push('\n');
            out.push_str(indent);
            col = indent.chars().count();
            fresh = true;
        }
        if !fresh {
            out.push(' ');
            col += 1;
        }
        out.push_str(word);
        col += word.chars().count();
        fresh = false;
    }
    out
}

/// The width of a one-line prefix such as `veilbridge: ` or `fix: `.
pub fn hanging(prefix: &str) -> String {
    " ".repeat(prefix.chars().count())
}

// ---------------------------------------------------------------------------
// /dev/tty prompts. They write to the terminal, never to stdout or stderr, so
// piped output stays clean; without a controlling terminal they return None and
// the caller takes its non-interactive path.

#[cfg(unix)]
fn open_tty() -> Option<std::fs::File> {
    std::fs::OpenOptions::new().read(true).write(true).open("/dev/tty").ok()
}

#[cfg(not(unix))]
fn open_tty() -> Option<std::fs::File> {
    None
}

/// Whether a controlling terminal is available. It is opened, never read, so no
/// input is consumed.
pub fn tty_available() -> bool {
    open_tty().is_some()
}

/// Whether this command was started from a terminal on standard input. Prompts
/// then go to `/dev/tty`, so a command whose output is redirected still asks the
/// person and keeps the redirected output clean.
pub fn interactive() -> bool {
    std::io::stdin().is_terminal() && tty_available()
}

/// The one terminal reader for the session. A fresh reader per prompt would lose
/// whatever the person typed ahead.
#[cfg(unix)]
fn tty_reader() -> Option<&'static Mutex<std::io::BufReader<std::fs::File>>> {
    static READER: OnceLock<Mutex<std::io::BufReader<std::fs::File>>> = OnceLock::new();
    if READER.get().is_none() {
        let _ = READER.set(Mutex::new(std::io::BufReader::new(open_tty()?)));
    }
    READER.get()
}

#[cfg(not(unix))]
fn tty_reader() -> Option<&'static Mutex<std::io::BufReader<std::fs::File>>> {
    None
}

/// Write to the terminal (never to stdout or stderr).
fn write_tty(text: &str) -> Option<()> {
    let mut tty = open_tty()?;
    write!(tty, "{text}").ok()?;
    tty.flush().ok()
}

/// Read one line from the shared terminal reader exactly as typed: only the line
/// terminator is removed, so leading and trailing whitespace and a pasted value
/// survive. None on EOF (Ctrl-D) or a read error.
fn read_raw_line() -> Option<String> {
    let reader = tty_reader()?;
    let mut reader = reader.lock().unwrap_or_else(|e| e.into_inner());
    let mut answer = String::new();
    match reader.read_line(&mut answer) {
        Ok(0) | Err(_) => None,
        Ok(_) => {
            if answer.ends_with('\n') {
                answer.pop();
                if answer.ends_with('\r') {
                    answer.pop();
                }
            }
            Some(answer)
        }
    }
}

/// Read one prompt line, trimmed: for menu choices and names.
fn read_line() -> Option<String> {
    read_raw_line().map(|l| l.trim().to_string())
}

/// Write plain text to the terminal, if there is one.
pub fn say(text: &str) {
    let _ = write_tty(text);
}

/// Read one visible line from the terminal, or None when there is none.
pub fn line(prompt: &str) -> Option<String> {
    write_tty(prompt)?;
    read_line()
}

/// What a typed answer means: an empty line takes the default, `y`/`yes` and
/// `n`/`no` are read, anything else is not an answer (None).
pub fn yes_no(answer: &str, default_yes: bool) -> Option<bool> {
    match answer.trim().to_ascii_lowercase().as_str() {
        "" => Some(default_yes),
        "y" | "yes" => Some(true),
        "n" | "no" => Some(false),
        _ => None,
    }
}

/// A yes/no question on the terminal; empty input takes `default_yes`, EOF means no
/// answer (the caller then leaves things unchanged).
pub fn confirm(prompt: &str, default_yes: bool) -> Option<bool> {
    let hint = if default_yes { "[Y/n]" } else { "[y/N]" };
    loop {
        let answer = line(&format!("{prompt}{hint} "))?;
        if let Some(meaning) = yes_no(&answer, default_yes) {
            return Some(meaning);
        }
    }
}

/// The agents to work on, from a numbered list with the ones found on PATH marked.
/// Empty input means the detected ones, `all` every one, `none` none; numbers and
/// agent ids or aliases are accepted. Invalid input asks again.
pub fn select_agents(agents: &[&str], detected: &[bool]) -> Option<Vec<String>> {
    let found = |i: usize| detected.get(i).copied().unwrap_or(false);
    let default: Vec<String> = agents.iter().enumerate().filter(|(i, _)| found(*i)).map(|(_, a)| (*a).to_string()).collect();
    let shown = if default.is_empty() {
        "none".to_string()
    } else {
        agents.iter().enumerate().filter(|(i, _)| found(*i)).map(|(i, _)| (i + 1).to_string()).collect::<Vec<_>>().join(",")
    };
    loop {
        let mut text = String::from("Agents on this machine ([x] = found):\n");
        for (i, agent) in agents.iter().enumerate() {
            text.push_str(&format!("  {}. [{}] {agent}\n", i + 1, if detected.get(i).copied().unwrap_or(false) { "x" } else { " " }));
        }
        text.push_str(&format!("Agents to set up [{shown}]: "));
        write_tty(&text)?;
        let answer = read_line()?;
        let mut picked = Vec::new();
        let mut ok = true;
        match answer.to_ascii_lowercase().as_str() {
            "" => return Some(default.clone()),
            "all" => return Some(agents.iter().map(|a| (*a).to_string()).collect()),
            "none" => return Some(Vec::new()),
            names => {
                for part in names.split([',', ' ']).filter(|p| !p.is_empty()) {
                    match part.parse::<usize>() {
                        Ok(n) if (1..=agents.len()).contains(&n) => picked.push(agents[n - 1].to_string()),
                        _ => match crate::agents::resolve(part) {
                            Some(spec) => picked.push(spec.id.to_string()),
                            None => {
                                ok = false;
                                break;
                            }
                        },
                    }
                }
            }
        }
        if ok {
            let mut seen = std::collections::BTreeSet::new();
            picked.retain(|a| seen.insert(a.clone()));
            return Some(picked);
        }
        write_tty(&format!("Choose 1-{}, agent names, `all` or `none`.\n", agents.len()))?;
    }
}

/// The data behind a prompt whose answer must not be echoed.
#[cfg(unix)]
struct Hidden {
    fd: i32,
    original: libc::termios,
}

#[cfg(unix)]
static HIDDEN: Mutex<Option<(i32, libc::termios)>> = Mutex::new(None);

#[cfg(unix)]
impl Hidden {
    // The terminal's own settings are the only thing touched, and they are put back.
    #[allow(unsafe_code)]
    fn enter(fd: i32) -> Option<Hidden> {
        let mut term: libc::termios = unsafe { std::mem::zeroed() };
        if unsafe { libc::tcgetattr(fd, &mut term) } != 0 {
            return None;
        }
        let original = term;
        term.c_lflag &= !libc::ECHO;
        // Publish before changing: if Ctrl-C lands between the two, the handler
        // still knows what to restore.
        if let Ok(mut saved) = HIDDEN.lock() {
            *saved = Some((fd, original));
        } else {
            return None;
        }
        if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &term) } != 0 {
            if let Ok(mut saved) = HIDDEN.lock() {
                *saved = None;
            }
            return None;
        }
        Some(Hidden { fd, original })
    }
}

#[cfg(unix)]
impl Drop for Hidden {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        if let Ok(mut saved) = HIDDEN.lock() {
            *saved = None;
        }
        unsafe { libc::tcsetattr(self.fd, libc::TCSANOW, &self.original) };
    }
}

/// Read a value from the terminal without echoing it, until Ctrl-D: the same shape
/// the stdin path of `secret add` accepts. Interior whitespace and newlines are
/// kept; only the line terminators are normalized away. None when echo cannot be
/// turned off (better than echoing a secret) or there is no terminal.
#[cfg(unix)]
pub fn hidden(prompt: &str) -> Option<String> {
    use std::os::fd::AsRawFd;
    let tty = open_tty()?;
    // Echo off before the prompt: nothing typed for it can ever be echoed.
    let guard = Hidden::enter(tty.as_raw_fd())?;
    write_tty(prompt)?;
    let mut value = String::new();
    let mut first = true;
    while let Some(line) = read_raw_line() {
        if !first {
            value.push('\n');
        }
        value.push_str(&line);
        first = false;
    }
    drop(guard);
    write_tty("\n");
    Some(value)
}

#[cfg(not(unix))]
pub fn hidden(_prompt: &str) -> Option<String> {
    None
}

/// Put the terminal's echo back if Ctrl-C arrives in the middle of a hidden prompt.
#[allow(unsafe_code)]
fn restore_echo() {
    #[cfg(unix)]
    if let Ok(mut saved) = HIDDEN.lock()
        && let Some((fd, original)) = saved.take()
    {
        unsafe { libc::tcsetattr(fd, libc::TCSANOW, &original) };
        eprintln!();
    }
}

// ---------------------------------------------------------------------------
// The one Ctrl-C handler for the process, and the changes it reports.

static CHANGES: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
static HANDLER: Once = Once::new();

fn changes() -> &'static Mutex<Vec<String>> {
    CHANGES.get_or_init(|| Mutex::new(Vec::new()))
}

/// Remember one change for the summary Ctrl-C prints, such as "started the daemon".
pub fn record_change(change: impl Into<String>) {
    changes().lock().unwrap_or_else(|e| e.into_inner()).push(change.into());
}

/// The changes recorded so far in this process.
pub fn changes_made() -> Vec<String> {
    changes().lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Leave from the signal thread. `_exit` skips libc's atexit work, which can wait on
/// a lock the interrupted main thread still holds.
#[cfg(unix)]
#[allow(unsafe_code)]
fn exit_interrupted() -> ! {
    unsafe { libc::_exit(130) }
}

#[cfg(not(unix))]
fn exit_interrupted() -> ! {
    std::process::exit(130)
}

/// Install the interrupt handler. Every interactive command calls this; only the
/// first call installs it, so setup, the menu and doctor can run one after another.
pub fn install_interrupt_handler() {
    HANDLER.call_once(|| {
        let _ = ctrlc::set_handler(|| {
            restore_echo();
            eprintln!("interrupted");
            for change in changes_made() {
                eprintln!("  {change}");
            }
            exit_interrupted()
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapping_keeps_every_line_within_80_columns_and_the_hanging_indent() {
        let text = "word ".repeat(40);
        let wrapped = wrap(text.trim(), 28, &" ".repeat(28));
        for line in wrapped.lines() {
            assert!(line.chars().count() <= 80, "{line:?}");
        }
        assert!(wrapped.lines().skip(1).all(|l| l.starts_with(&" ".repeat(28))), "{wrapped}");
        assert_eq!(wrap("short", 0, "  "), "short");
    }

    #[test]
    fn wrapping_handles_empty_text_a_long_word_and_an_exact_fit() {
        assert_eq!(wrap("", 0, "  "), "");
        // A word longer than the width still prints, alone on its continuation line.
        let long = "b".repeat(90);
        let wrapped = wrap(&format!("a {long}"), 0, "  ");
        let lines: Vec<&str> = wrapped.lines().collect();
        assert_eq!(lines, ["a", &format!("  {long}")]);
        // Exactly 80 columns fits; one more character wraps.
        let eighty = format!("{} {}", "a".repeat(40), "b".repeat(39));
        assert_eq!(eighty.chars().count(), 80);
        assert_eq!(wrap(&eighty, 0, ""), eighty);
        assert!(wrap(&format!("{eighty} c"), 0, "").contains('\n'));
    }

    #[test]
    fn hanging_is_the_prefix_width_in_spaces() {
        assert_eq!(hanging("fix: "), "     ");
        assert_eq!(hanging(""), "");
        assert_eq!(hanging("é: "), "   ", "wide characters still count as one column");
    }

    #[test]
    fn a_typed_answer_means_yes_no_or_nothing() {
        assert_eq!(yes_no("", true), Some(true));
        assert_eq!(yes_no("", false), Some(false));
        assert_eq!(yes_no(" Y ", true), Some(true));
        assert_eq!(yes_no("yes", false), Some(true));
        assert_eq!(yes_no("n", true), Some(false));
        assert_eq!(yes_no("No", true), Some(false));
        assert_eq!(yes_no("maybe", true), None);
        assert_eq!(yes_no("yep", false), None);
        assert_eq!(yes_no("0", true), None);
        assert_eq!(yes_no("  ", false), Some(false), "a blank answer takes the default");
    }

    #[test]
    fn styles_only_color_when_enabled() {
        let plain = Style::plain();
        assert_eq!(plain.ok("ok"), "ok");
        assert_eq!(plain.fail("FAIL"), "FAIL");
        let colored = Style { enabled: true };
        assert_eq!(colored.ok("ok"), "\x1b[32mok\x1b[0m");
        assert_eq!(colored.accent("1."), "\x1b[1;36m1.\x1b[0m");
    }

    #[test]
    fn the_stderr_style_is_usable_and_recorded_changes_are_listed() {
        // No terminal in the test process: the style is plain, but every method works.
        assert_eq!(Style::stderr().warn("warn"), "warn");
        record_change("started the daemon");
        assert!(changes_made().contains(&"started the daemon".to_string()));
    }
}
