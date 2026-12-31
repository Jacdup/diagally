//! DDT2000 command macros: `.cmd` files of requests and adapter commands, in a
//! small language with variables, `name { ... }` macros defined in `.txt`
//! files, labels and jumps, and bit edits of a value read from the ECU. Port of
//! ddt4all's "DDT2000 command macros" plugin (`plugins/cmd_macros_lib/
//! cmd_engine.py`, itself a port of pyren3's `mod_term.py`): the same commands
//! and syntax, quirks included.
//!
//! Requests go to the adapter as written and can change ECUs; the app runs
//! macros only in Write Mode. Reprogramming is refused, as for commands typed
//! by hand.

use std::collections::BTreeMap;
use std::fmt;
use std::thread;
use std::time::{Duration, Instant};

use crate::db::{Addressing, python_float};
use crate::elm::{self, CanBitRate, KLineInit};
use crate::hex;
use crate::session::{Adapter, PROGRAMMING_SESSIONS, TRANSFERS};

/// Variable substitutions in one line before it is taken to loop.
const MAX_VARIABLES_PER_LINE: usize = 100;
/// Nesting of `include` lines.
const MAX_INCLUDE_DEPTH: usize = 8;
/// Lines run before a macro is taken to loop forever (a `goto` without exit).
const MAX_STEPS: usize = 200_000;

/// Where a macro's output goes, and where the user's keys and stop come from.
pub trait Console {
    fn print(&mut self, text: &str);
    /// `cls`.
    fn clear(&mut self) {}
    /// Whether `key` is the key the user last typed and no `if_key` took yet;
    /// takes it if so.
    fn take_key(&mut self, key: &str) -> bool;
    /// The user asked the macro to stop.
    fn stopped(&self) -> bool;
}

#[derive(Debug)]
pub enum Error {
    /// A macro file that doesn't parse, or an include that can't be read.
    Syntax(String),
    /// A request diagally never sends.
    Refused(&'static str),
    /// More than `MAX_STEPS` lines run.
    Endless,
    /// The adapter's connection failed.
    Adapter(elm::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(what) => f.write_str(what),
            Self::Refused(what) => write!(f, "{what} is not supported"),
            Self::Endless => write!(f, "the macro ran {MAX_STEPS} lines: an endless loop?"),
            Self::Adapter(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

/// Macros and variables defined in `.txt` files, such as DDT2000's `init.txt`.
#[derive(Debug, Clone, Default)]
pub struct Definitions {
    pub macros: BTreeMap<String, Vec<String>>,
    pub variables: BTreeMap<String, String>,
}

/// Explicit catalogue selections bypass command parsing, even for names like `can500`.
pub enum Invocation<'a> {
    Named(&'a str),
    Commands(&'a [String]),
}

impl Definitions {
    pub fn invocation(&self, name: &str) -> Option<Invocation<'_>> {
        self.macros
            .get_key_value(name)
            .map(|(key, _)| Invocation::Named(key))
    }

    /// Adds the macros and variables of the `.txt` file `name` holding `text`
    /// (ddt4all `parse_text`).
    pub fn add(&mut self, text: &str, name: &str) -> Result<(), Error> {
        let (mut current, mut lines) = (String::new(), Vec::new());
        for (number, raw) in text.lines().enumerate() {
            let line = raw.split('#').next().unwrap_or_default().trim();
            if line.is_empty() {
                continue;
            }
            if let Some((head, rest)) = line.split_once('{') {
                if !current.is_empty() {
                    return Err(Error::Syntax(format!(
                        "{name}:{}: empty macro name",
                        number + 1
                    )));
                }
                current = head.trim().replace([' ', '\t'], "_");
                lines = Vec::new();
                if !rest.is_empty() {
                    lines.push(rest.to_owned());
                }
                continue;
            }
            if let Some((last, _)) = line.split_once('}') {
                if current.is_empty() {
                    return Err(Error::Syntax(format!(
                        "{name}:{}: unexpected end of macro",
                        number + 1
                    )));
                }
                if !last.trim().is_empty() {
                    lines.push(last.trim().to_owned());
                }
                self.macros
                    .insert(std::mem::take(&mut current), std::mem::take(&mut lines));
                continue;
            }
            match definition(line) {
                Some((variable, value)) if current.is_empty() => {
                    self.variables.insert(variable, value);
                }
                _ => lines.push(line.to_owned()),
            }
        }
        Ok(())
    }
}

/// The lines of a `.cmd` file, its `include <file>` lines replaced by the
/// included files' lines, read with `read`. The inclusion is textual: labels
/// and jumps work across files.
pub fn expand(
    text: &str,
    read: &mut impl FnMut(&str) -> Option<String>,
) -> Result<Vec<String>, Error> {
    expand_from(text, read, &mut Vec::new())
}

fn expand_from(
    text: &str,
    read: &mut impl FnMut(&str) -> Option<String>,
    stack: &mut Vec<String>,
) -> Result<Vec<String>, Error> {
    let mut lines = Vec::new();
    for line in text.lines() {
        let Some(target) = include_target(line) else {
            lines.push(line.trim_end().to_owned());
            continue;
        };
        if stack.len() >= MAX_INCLUDE_DEPTH {
            return Err(Error::Syntax(format!(
                "includes are nested too deeply at {target}"
            )));
        }
        if stack.iter().any(|t| t == target) {
            return Err(Error::Syntax(format!("include loop: {target}")));
        }
        let included = read(target)
            .ok_or_else(|| Error::Syntax(format!("included file not found: {target}")))?;
        stack.push(target.to_owned());
        lines.extend(expand_from(&included, read, stack)?);
        stack.pop();
    }
    Ok(lines)
}

/// The file an `include` line names (a comment may follow it).
fn include_target(line: &str) -> Option<&str> {
    let text = line.split('#').next().unwrap_or_default().trim();
    let (word, rest) = text.split_once(char::is_whitespace)?;
    word.eq_ignore_ascii_case("include")
        .then(|| rest.split_whitespace().next())
        .flatten()
}

/// Plays the lines of a `.cmd` file (ddt4all `play_lines`): shows each line,
/// then runs it. Ends after the last line, at `exit`, or when the console asks.
pub fn run<A: Adapter + ?Sized>(
    adapter: &mut A,
    definitions: &Definitions,
    lines: &[String],
    console: &mut impl Console,
) -> Result<(), Error> {
    execute(adapter, definitions, Invocation::Commands(lines), console)
}

/// Run a catalogue selection or a command file with the same initial state.
pub fn execute<A: Adapter + ?Sized>(
    adapter: &mut A,
    definitions: &Definitions,
    invocation: Invocation<'_>,
    console: &mut impl Console,
) -> Result<(), Error> {
    let mut variables: BTreeMap<String, String> = [
        ("$addr", "7A"),
        ("$txa", "7E0"),
        ("$rxa", "7E8"),
        ("$prompt", "ELM"),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value.to_owned()))
    .collect();
    variables.extend(definitions.variables.clone());
    let mut machine = Machine {
        adapter,
        console,
        macros: &definitions.macros,
        variables,
        delay: 0.0,
        stack: Vec::new(),
        steps: 0,
    };
    let result = match invocation {
        Invocation::Commands(lines) => machine.play_lines(lines),
        Invocation::Named(name) => machine.play_selected(name),
    };
    match result {
        Ok(()) | Err(Stop::Exit) => Ok(()),
        Err(Stop::Error(e)) => Err(e),
    }
}

/// Why a macro stops before its last line.
enum Stop {
    /// `exit`, a failed `exit_if`, or the user: a normal end.
    Exit,
    Error(Error),
}

impl From<Error> for Stop {
    fn from(e: Error) -> Self {
        Self::Error(e)
    }
}

/// What a line leads to: the label to jump to, if any.
type Flow = Result<Option<String>, Stop>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum BitCommand {
    SetBits,
    XorBits,
    ExitIf,
    ExitIfNot,
    GotoIf,
    GotoIfNot,
    Value,
}

struct Machine<'a, A: ?Sized, C> {
    adapter: &'a mut A,
    console: &'a mut C,
    macros: &'a BTreeMap<String, Vec<String>>,
    variables: BTreeMap<String, String>,
    /// Seconds to wait after each request (`delay`).
    delay: f64,
    /// Macros being played, to refuse recursion.
    stack: Vec<String>,
    steps: usize,
}

impl<A: Adapter + ?Sized, C: Console> Machine<'_, A, C> {
    fn print(&mut self, text: &str) {
        self.console.print(text);
    }

    fn tick(&mut self) -> Result<(), Stop> {
        self.steps += 1;
        if self.steps > MAX_STEPS {
            return Err(Error::Endless.into());
        }
        if self.console.stopped() {
            self.print("# stopped");
            return Err(Stop::Exit);
        }
        Ok(())
    }

    fn play_selected(&mut self, name: &str) -> Result<(), Stop> {
        self.tick()?;
        self.print(&format!("> {name}"));
        self.play_macro(name)?;
        self.tick()?;
        self.print("# end of command file");
        Ok(())
    }

    fn play_lines(&mut self, lines: &[String]) -> Result<(), Stop> {
        let mut next = 0;
        loop {
            self.tick()?;
            let Some(line) = lines.get(next) else {
                self.print("# end of command file");
                return Ok(());
            };
            next += 1;
            let line = line.trim();
            self.print(&format!("> {line}"));
            if let Some(label) = self.line(line)? {
                match lines
                    .iter()
                    .position(|l| l.strip_prefix(':').is_some_and(|l| l.trim() == label))
                {
                    Some(at) => next = at,
                    None => {
                        self.print(&format!("Error: unknown label '{label}'"));
                        return Ok(());
                    }
                }
            }
        }
    }

    /// Plays a macro; a jump inside it goes nowhere, as in ddt4all.
    fn play_macro(&mut self, name: &str) -> Result<(), Stop> {
        let Some(lines) = self.macros.get(name) else {
            self.print(&format!("Error: unknown macro name: {name}"));
            return Ok(());
        };
        if self.stack.iter().any(|m| m == name) {
            self.print(&format!("Error: recursion prohibited: {name}"));
            return Ok(());
        }
        self.stack.push(name.to_owned());
        for line in lines {
            self.tick()?;
            if self.macros.contains_key(line) {
                self.play_macro(line)?;
            } else {
                self.line(line)?;
            }
        }
        self.stack.pop();
        Ok(())
    }

    /// Runs one line (ddt4all `proc_line`).
    fn line(&mut self, line: &str) -> Flow {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.starts_with(':') {
            self.print(line);
            return Ok(None);
        }
        match line {
            "" => return Ok(None),
            "q" | "quit" | "e" | "exit" | "end" => return Err(Stop::Exit),
            "h" | "help" | "?" => {
                let help = self.help();
                self.print(&help);
                return Ok(None);
            }
            "var" => {
                self.print("###### Variables #####");
                let lines: Vec<String> = self
                    .variables
                    .iter()
                    .map(|(name, value)| format!("# {name:>20} = {value}"))
                    .collect();
                for line in lines {
                    self.print(&line);
                }
                return Ok(None);
            }
            "cls" => {
                self.console.clear();
                return Ok(None);
            }
            _ => {}
        }
        if line
            .get(..3)
            .is_some_and(|start| ["ini", "can", "slo", "fas"].contains(&start))
        {
            self.init(line)?;
            return Ok(None);
        }
        if self.macros.contains_key(line) {
            self.play_macro(line)?;
            return Ok(None);
        }

        let mut line = line.to_owned();
        if last_variable(&line).is_some() {
            for attempt in 0..MAX_VARIABLES_PER_LINE {
                let name = last_variable(&line).expect("checked").to_owned();
                let Some(value) = self.variables.get(&name) else {
                    self.print(&format!("Error: unknown variable {name}"));
                    return Ok(None);
                };
                line = line.replace(&name, value);
                if last_variable(&line).is_none() {
                    break;
                }
                if attempt == MAX_VARIABLES_PER_LINE - 1 {
                    self.print("Error: too many variables in one line");
                    return Ok(None);
                }
            }
            self.print(&format!("#(subst){line}"));
        }

        if let Some((name, value)) = definition(&line) {
            if name == "$addr"
                && let Some((tx, rx)) = can_ids(&value)
            {
                self.variables.insert("$txa".into(), tx);
                self.variables.insert("$rxa".into(), rx);
            }
            self.variables.insert(name, value);
            return Ok(None);
        }

        let parts: Vec<&str> = line.split_whitespace().collect();
        let first = parts.first().copied().unwrap_or_default();
        if matches!(first, "wait" | "sleep")
            && let Some(Ok(seconds)) = parts.get(1).map(|s| s.parse::<f64>())
        {
            self.wait(seconds)?;
            return Ok(None);
        }
        // A session start is sent as such, so the adapter keeps it alive.
        let (session, line) = match (first, parts.get(1)) {
            ("ses" | "session", Some(request)) => (true, (*request).to_owned()),
            _ => (false, line.clone()),
        };
        if first == "delay" {
            if let Some(Ok(seconds)) = parts.get(1).map(|s| s.parse::<f64>()) {
                self.delay = seconds;
            }
            return Ok(None);
        }

        let lower = line.to_lowercase();
        let bit_commands = [
            ("set_bits", BitCommand::SetBits),
            ("xor_bits", BitCommand::XorBits),
            ("exit_if_not", BitCommand::ExitIfNot),
            ("exit_if", BitCommand::ExitIf),
            ("goto_if_not", BitCommand::GotoIfNot),
            ("goto_if", BitCommand::GotoIf),
        ];
        for (name, command) in bit_commands {
            if let Some(arguments) = lower.strip_prefix(name) {
                return self.bits(arguments, command);
            }
        }
        if lower.starts_with("if_key") {
            return Ok(match parts.as_slice() {
                [_, key, label] if self.console.take_key(key) => Some((*label).to_owned()),
                _ => None,
            });
        }
        if let Some(arguments) = lower.strip_prefix("value") {
            self.bits(arguments, BitCommand::Value)?;
            return Ok(None);
        }
        if matches!(first, "go" | "goto") {
            self.print(&line);
            return Ok(parts.get(1).map(|label| (*label).to_owned()));
        }
        if matches!(first, "var" | "variable") {
            self.print(&line);
            return Ok(None);
        }

        let reply = match line.strip_prefix('_') {
            Some(raw) => self.command(raw)?,
            None => self.term(&line, session)?,
        };
        self.print(&reply);
        if self.delay > 0.0 {
            self.print(&format!("# delay: {}", self.delay));
            self.wait(self.delay)?;
        }
        Ok(None)
    }

    /// Sends a request, or an AT or ST line to the adapter, and keeps the reply
    /// as `$lastResponse` (ddt4all `term_cmd`).
    fn term(&mut self, text: &str, session: bool) -> Result<String, Stop> {
        let upper = text.to_ascii_uppercase();
        let reply = if upper.starts_with("AT") || upper.starts_with("ST") {
            self.command(text)?
        } else {
            match hex::parse(text).filter(|bytes| !bytes.is_empty()) {
                None => "HEX ERROR".to_owned(),
                Some(request) => {
                    match request[..] {
                        [0x10, kind, ..] if PROGRAMMING_SESSIONS.contains(&kind) => {
                            return Err(Error::Refused("reprogramming").into());
                        }
                        [service, ..] if TRANSFERS.contains(&service) => {
                            return Err(Error::Refused("reprogramming").into());
                        }
                        _ => {}
                    }
                    let reply = if session {
                        self.adapter.start_session(&request)
                    } else {
                        self.adapter.request(&request)
                    };
                    match reply {
                        Ok(reply) => spaced(&reply),
                        Err(e)
                            if e.requires_reconnect()
                                || matches!(
                                    e,
                                    elm::Error::UnverifiedTarget | elm::Error::BackupStopped
                                ) =>
                        {
                            return Err(Error::Adapter(e).into());
                        }
                        Err(e) => e.to_string(),
                    }
                }
            }
        };
        self.variables.insert("$lastResponse".into(), reply.clone());
        Ok(reply)
    }

    /// A line for the adapter itself; its reply, or why there is none.
    fn command(&mut self, line: &str) -> Result<String, Stop> {
        match self.adapter.command(line) {
            Ok(reply) => Ok(reply),
            Err(e) if e.requires_reconnect() || matches!(e, elm::Error::UnverifiedTarget) => {
                Err(Error::Adapter(e).into())
            }
            Err(e) => Ok(e.to_string()),
        }
    }

    /// `can500`, `slow` and the like: connects to `$addr` (ddt4all
    /// `run_init_function`).
    fn init(&mut self, name: &str) -> Result<(), Stop> {
        let connected = match name {
            "init_can_250" | "can250" | "init_can_500" | "can500" => {
                let rate = if name.contains("250") {
                    CanBitRate::Kbps250
                } else {
                    CanBitRate::Kbps500
                };
                let (address, tx, rx) = (
                    self.variables["$addr"].clone(),
                    self.variables["$txa"].clone(),
                    self.variables["$rxa"].clone(),
                );
                self.adapter.connect_can(&address, &tx, &rx, Some(rate))
            }
            "init_iso_slow" | "slow" | "init_iso_fast" | "fast" => {
                let init = if name.contains("slow") {
                    KLineInit::Slow
                } else {
                    KLineInit::Fast
                };
                let address = self.variables["$addr"].clone();
                self.adapter.connect_kline(&address, init)
            }
            // ddt4all resets the adapter here; can500, slow and the like set it up.
            "init_can" | "init_iso" => Ok(()),
            _ => {
                self.print(&format!("Unrecognized init command: {name}"));
                Ok(())
            }
        };
        connected.map_err(|e| Error::Adapter(e).into())
    }

    /// Waits, unless the user asks the macro to stop.
    fn wait(&mut self, seconds: f64) -> Result<(), Stop> {
        let until = Instant::now() + Duration::from_secs_f64(seconds.max(0.0));
        while let Some(left) = until
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
        {
            if self.console.stopped() {
                self.print("# stopped");
                return Err(Stop::Exit);
            }
            thread::sleep(left.min(Duration::from_millis(50)));
        }
        Ok(())
    }

    /// `set_bits`, `xor_bits`, `exit_if`, `exit_if_not`, `goto_if`, `goto_if_not`
    /// and `value` (ddt4all `bit_cmd`): reads identifier `lid` (21 for 2 digits,
    /// 22 for 4), then compares, edits and writes back, or scales the bits of
    /// `mask` from byte `offset` (counted from 1) of the `length`-byte reply.
    fn bits(&mut self, arguments: &str, command: BitCommand) -> Flow {
        use BitCommand::*;
        let mut par: Vec<String> = arguments.trim().split(' ').map(str::to_owned).collect();
        let wanted = match command {
            SetBits | XorBits | ExitIf | ExitIfNot => 5,
            GotoIf | GotoIfNot => 6,
            Value => {
                if par.len() == 4 {
                    par.extend(["1", "0", "1"].map(String::from));
                }
                7
            }
        };
        let usage = "ERROR: usage: <command> <lid> <rsp_len> <offset> <hex mask> \
                     <hex value> [<label>], or for value: <lid> <rsp_len> <offset> \
                     <hex mask> [<step> <offset> <divider>]";
        let parsed = (par.len() == wanted)
            .then(|| {
                Some((
                    par[1].trim().parse::<usize>().ok()?,
                    par[2].trim().parse::<usize>().ok()?,
                ))
            })
            .flatten();
        let Some((length, offset)) =
            parsed.filter(|&(length, offset)| (1..=length + 1).contains(&offset))
        else {
            self.print(usage);
            return Ok(None);
        };
        let offset = offset - 1;
        let (lid, mask) = (par[0].trim().to_owned(), par[3].trim().to_owned());
        let value = if command == Value {
            "0".repeat(mask.len())
        } else {
            par[4].trim().to_owned()
        };
        if !matches!(lid.len(), 2 | 4) || (command != Value && mask.len() != value.len()) {
            self.print(usage);
            return Ok(None);
        }
        let exits = matches!(command, ExitIf | ExitIfNot);

        let read = format!("{}{lid}", if lid.len() == 2 { "21" } else { "22" });
        let reply: String = self.term(&read, false)?.replace(' ', "").to_uppercase();
        let mut reply: String = reply.chars().take(length * 2).collect();
        if command != Value {
            self.print(&format!("read  value: {reply}"));
        }
        let problem = if reply.len() != length * 2 {
            Some("ERROR: Length is unexpected")
        } else if !reply.chars().all(|c| c.is_ascii_hexdigit()) {
            Some("ERROR: Wrong symbol in response")
        } else if !reply.starts_with(&format!("6{}", &read[1..]).to_uppercase()) {
            Some("ERROR: Not positive response")
        } else {
            None
        };
        if let Some(problem) = problem {
            self.print(problem);
            return if exits { Err(Stop::Exit) } else { Ok(None) };
        }

        let byte = |text: &str, at: usize| {
            text.get(at * 2..at * 2 + 2)
                .and_then(|b| u8::from_str_radix(b, 16).ok())
        };
        let (mut differences, mut number) = (0, 0u128);
        for i in 0..mask.len() / 2 {
            let (Some(current), Some(bits), Some(set)) =
                (byte(&reply, offset + i), byte(&mask, i), byte(&value, i))
            else {
                self.print(usage);
                return Ok(None);
            };
            let new = match command {
                XorBits => current ^ (set & bits),
                SetBits => (current & !bits) | set,
                _ => {
                    number = number.wrapping_mul(256) + u128::from(current & bits);
                    if current & bits != set & bits {
                        differences += 1;
                    }
                    continue;
                }
            };
            reply.replace_range(
                (offset + i) * 2..(offset + i) * 2 + 2,
                &format!("{new:02X}"),
            );
        }

        let label = par
            .get(5)
            .map(|label| label.trim().to_owned())
            .unwrap_or_default();
        let matched = differences == 0;
        match command {
            ExitIf | ExitIfNot => {
                let exit = matched == (command == ExitIf);
                let verdict = if matched { "Match" } else { "Not match" };
                self.print(&format!(
                    "{verdict}. {}",
                    if exit { "Exit" } else { "Continue" }
                ));
                if exit {
                    return Err(Stop::Exit);
                }
                Ok(None)
            }
            GotoIf | GotoIfNot => {
                let jump = matched == (command == GotoIf);
                let verdict = if matched { "Match" } else { "Not match" };
                if jump {
                    self.print(&format!("{verdict}. goto: {label}"));
                    return Ok(Some(label));
                }
                self.print(&format!("{verdict}. Continue"));
                Ok(None)
            }
            Value => {
                let number_of = |text: &str| text.trim().parse::<f64>().ok();
                let (Some(step), Some(shift), Some(divider)) =
                    (number_of(&par[4]), number_of(&par[5]), number_of(&par[6]))
                else {
                    self.print(usage);
                    return Ok(None);
                };
                let scaled = (number as f64 * step + shift) / divider;
                let (raw, hex) = (number.to_string(), format!("{number:X}"));
                self.variables.insert("$rawValue".into(), raw.clone());
                self.variables
                    .insert("$scaledValue".into(), python_str(scaled));
                self.variables.insert("$hexValue".into(), hex.clone());
                self.print(&format!(
                    "# LID({lid}) $rawValue = {raw}  $scaledValue = {}  $hexValue = {hex}",
                    python_str(scaled)
                ));
                Ok(None)
            }
            SetBits | XorBits => {
                let write = match reply.get(..2) {
                    Some("61") => format!("3B{}", &reply[2..]),
                    Some("62") => format!("2E{}", &reply[2..]),
                    _ => {
                        self.print(&format!("ERROR: unexpected positive response: {reply}"));
                        return Ok(None);
                    }
                };
                self.print(&format!("write value: {write}"));
                let written = self.term(&write, false)?;
                self.print(&written);
                Ok(None)
            }
        }
    }

    fn help(&self) -> String {
        let mut help = String::from(
            "[h]elp                 - this help\n\
             [q]uit, [e]xit, end    - exit from terminal\n\
             wait|sleep x           - wait x seconds\n\
             include <file>         - play another .cmd here\n\nVariables:\n",
        );
        for (name, value) in &self.variables {
            help.push_str(&format!("  {name} = {value}\n"));
        }
        help.push_str("\nMacros:\n");
        for name in self.macros.keys() {
            help.push_str(&format!("  {name}\n"));
        }
        help
    }
}

/// The variable a line uses last: ddt4all's `.+(\$\S+)`, a `$` after the
/// first character, with the characters up to the next space.
fn last_variable(line: &str) -> Option<&str> {
    line.char_indices().rev().find_map(|(at, c)| {
        if c != '$' || at == 0 {
            return None;
        }
        let name = line[at..].split(char::is_whitespace).next()?;
        (name.len() > 1).then_some(name)
    })
}

/// A variable definition anywhere in `line`, as ddt4all reads `\$\S+\s*=\s*\S+`:
/// the match without spaces, split at `=`.
fn definition(line: &str) -> Option<(String, String)> {
    line.match_indices('$').find_map(|(at, _)| {
        let rest = &line[at..];
        let equals = rest.find('=')?;
        let name = rest[..equals].trim_end();
        if name.len() < 2 || name.contains(char::is_whitespace) {
            return None;
        }
        let after = rest[equals + 1..].trim_start();
        let value_end = after.find(char::is_whitespace).unwrap_or(after.len());
        if value_end == 0 {
            return None;
        }
        let matched: String = format!("{name}={}", &after[..value_end]);
        let mut parts = matched.split('=');
        Some((
            parts.next()?.to_owned(),
            parts.next().unwrap_or_default().to_owned(),
        ))
    })
}

/// The CAN IDs of diagnostic address `address`, 11-bit first.
fn can_ids(address: &str) -> Option<(String, String)> {
    let addressing = Addressing::builtin();
    let address = address.to_ascii_uppercase();
    addressing
        .can_ids(&address, false)
        .or_else(|| addressing.can_ids(&address, true))
        .map(|(tx, rx)| (tx.to_owned(), rx.to_owned()))
}

/// Bytes as ddt4all's adapter replies show them: "62 F1 A0 08".
fn spaced(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `x` as Python's `str(float)` writes it: "50.0", "0.5", "1.5e-07".
fn python_str(x: f64) -> String {
    if x.is_finite() && x.fract() == 0.0 && x.abs() < 1e16 {
        format!("{x:.1}")
    } else {
        python_float(x)
    }
}

#[cfg(test)]
mod tests;
