use std::collections::{BTreeMap, VecDeque};

use super::*;

/// An adapter answering requests from a table; logs what it is asked.
#[derive(Default)]
struct Fake {
    replies: BTreeMap<String, String>,
    log: Vec<String>,
}

impl Fake {
    fn answers(exchanges: &[(&str, &str)]) -> Self {
        Self {
            replies: exchanges
                .iter()
                .map(|(q, a)| ((*q).into(), (*a).into()))
                .collect(),
            log: Vec::new(),
        }
    }
}

impl Adapter for Fake {
    fn connect_can(
        &mut self,
        _: &str,
        tx: &str,
        rx: &str,
        rate: Option<CanBitRate>,
    ) -> Result<(), elm::Error> {
        self.log.push(format!("can {tx} {rx} {rate:?}"));
        Ok(())
    }

    fn connect_kline(&mut self, address: &str, init: KLineInit) -> Result<(), elm::Error> {
        self.log.push(format!("kline {address} {init:?}"));
        Ok(())
    }

    fn start_session(&mut self, request: &[u8]) -> Result<Vec<u8>, elm::Error> {
        self.log.push(format!("session {}", hex::upper(request)));
        self.request(request).inspect(|_| {
            self.log.pop();
        })
    }

    fn request(&mut self, payload: &[u8]) -> Result<Vec<u8>, elm::Error> {
        let request = hex::upper(payload);
        self.log.push(request.clone());
        match self.replies.get(&request) {
            Some(reply) => Ok(hex::parse(reply).unwrap()),
            None => Err(elm::Error::Adapter("NO DATA".into())),
        }
    }

    fn command(&mut self, line: &str) -> Result<String, elm::Error> {
        self.log.push(format!("command {line}"));
        Ok("OK".into())
    }
}

/// Collects output; hands out typed keys; stops when asked.
#[derive(Default)]
struct Screen {
    lines: Vec<String>,
    keys: VecDeque<String>,
    stop_after: Option<usize>,
}

impl Console for Screen {
    fn print(&mut self, text: &str) {
        self.lines.push(text.to_owned());
    }

    fn take_key(&mut self, key: &str) -> bool {
        if self.keys.front().is_some_and(|k| k == key) {
            self.keys.pop_front();
            return true;
        }
        false
    }

    fn stopped(&self) -> bool {
        self.stop_after
            .is_some_and(|after| self.lines.len() >= after)
    }
}

fn lines(text: &str) -> Vec<String> {
    expand(text, &mut |_| None).unwrap()
}

fn play(adapter: &mut Fake, definitions: &Definitions, text: &str) -> Screen {
    let mut screen = Screen::default();
    run(adapter, definitions, &lines(text), &mut screen).unwrap();
    screen
}

#[test]
fn emissions_reads_work_without_a_definition_but_clearing_stays_blocked() {
    let mut session = crate::session::Session::new(Fake::default());
    session.expert = true;
    let play = |adapter: &mut dyn Adapter, script: &str| {
        run(
            adapter,
            &Definitions::default(),
            &lines(script),
            &mut Screen::default(),
        )
    };
    session.run_utility(
        crate::session::UtilitySource::Macro(&mut |_| None),
        |adapter| {
            play(adapter, "can500\n0100\n03\n0902").unwrap();
            assert!(play(adapter, "04").is_err());
            assert!(play(adapter, "0301").is_err());
            assert!(play(adapter, "$addr = 26\ncan500\n0100").is_err());
        },
    );
    session.run_on_adapter(|a| {
        assert_eq!(
            a.log,
            [
                "can 7E0 7E8 Some(Kbps500)",
                "0100",
                "03",
                "0902",
                "can 745 765 Some(Kbps500)"
            ]
        )
    });
}

#[test]
fn unverified_macros_stop_before_raw_or_diagnostic_writes() {
    let mut session = crate::session::Session::new(Fake::default());
    session.expert = true;
    for script in [
        "_032E0102",
        "STPX D:14FFFFFF",
        "can500\n2E0102",
        "session 2E0102",
        "can500\n04",
    ] {
        let result = session.run_utility(
            crate::session::UtilitySource::Macro(&mut |_| None),
            |adapter| {
                run(
                    adapter,
                    &Definitions::default(),
                    &lines(script),
                    &mut Screen::default(),
                )
            },
        );
        assert!(result.is_err(), "{script}");
    }
    session
        .run_on_adapter(|adapter| assert!(adapter.log.iter().all(|line| line.starts_with("can "))));
}

#[test]
fn connects_by_address_and_sends_requests() {
    let mut adapter = Fake::answers(&[("10C0", "50C0"), ("3B2400", "7B24")]);
    let screen = play(
        &mut adapter,
        &Definitions::default(),
        "# BCM TPMS off\n$addr = 26\n\ncan500  # init can macro\n\nsession 10C0\n3B 24 00\n",
    );
    assert_eq!(
        adapter.log,
        ["can 745 765 Some(Kbps500)", "session 10C0", "3B2400"]
    );
    assert!(
        screen.lines.contains(&"7B 24".to_owned()),
        "{:?}",
        screen.lines
    );
    assert_eq!(screen.lines.last().unwrap(), "# end of command file");
}

#[test]
fn connects_k_line_ecus() {
    let mut adapter = Fake::default();
    play(
        &mut adapter,
        &Definitions::default(),
        "$addr = 7A\nfast\nslow\n",
    );
    assert_eq!(adapter.log, ["kline 7A Fast", "kline 7A Slow"]);
}

#[test]
fn substitutes_variables_and_plays_macros() {
    let mut definitions = Definitions::default();
    definitions
        .add(
            "$id = F1A0\n# comment\nread_id {\n  22$id\n  $prompt = READ\n}\nouter { read_id\n read_id }\n",
            "init.txt",
        )
        .unwrap();
    assert_eq!(definitions.macros["read_id"], ["22$id", "$prompt = READ"]);
    let mut adapter = Fake::answers(&[("22F1A0", "62F1A001")]);
    let screen = play(&mut adapter, &definitions, "read_id\nvar\n");
    assert_eq!(adapter.log, ["22F1A0"]);
    assert!(screen.lines.contains(&"#(subst)22F1A0".to_owned()));
    assert!(screen.lines.iter().any(|l| l.contains("$prompt = READ")));
    assert!(
        screen
            .lines
            .iter()
            .any(|l| l.contains("$lastResponse = 62 F1 A0 01"))
    );
}

#[test]
fn selecting_a_macro_matches_calling_it_from_a_command_file() {
    let mut definitions = Definitions::default();
    definitions
        .add(
            "sample {\n_ati\ngoto done\n_atrv\n:done\nsample\n}",
            "sample.txt",
        )
        .unwrap();
    let mut from_file = Fake::default();
    let expected = play(&mut from_file, &definitions, "sample\n");
    let mut direct = Fake::default();
    let mut screen = Screen::default();
    let call = definitions.invocation("sample").unwrap();
    execute(&mut direct, &definitions, call, &mut screen).unwrap();
    assert_eq!(direct.log, ["command ati", "command atrv"]);
    assert_eq!(direct.log, from_file.log);
    assert_eq!(screen.lines, expected.lines);
    assert!(
        screen
            .lines
            .iter()
            .any(|s| s.contains("recursion prohibited"))
    );
    assert!(definitions.invocation("_ati").is_none());
}

#[test]
fn selected_macro_names_take_precedence_over_builtin_commands() {
    for name in ["can_readings", "can500", "help"] {
        let mut definitions = Definitions::default();
        definitions
            .add(&format!("{name} {{\n_ati\n}}"), "test.txt")
            .unwrap();
        let call = definitions.invocation(name).unwrap();
        let mut adapter = Fake::default();
        execute(&mut adapter, &definitions, call, &mut Screen::default()).unwrap();
        assert_eq!(adapter.log, ["command ati"], "{name}");
    }
}

#[test]
fn refuses_recursion_and_unknown_variables() {
    let mut definitions = Definitions::default();
    definitions.add("loop {\n loop\n}\n", "x.txt").unwrap();
    let mut adapter = Fake::default();
    let screen = play(&mut adapter, &definitions, "loop\n22$nothing\n");
    assert!(
        screen
            .lines
            .contains(&"Error: recursion prohibited: loop".to_owned())
    );
    assert!(
        screen
            .lines
            .contains(&"Error: unknown variable $nothing".to_owned())
    );
    assert!(adapter.log.is_empty());
}

#[test]
fn edits_bits_read_from_the_ecu() {
    // Byte 4 of the reply is CC: the low nibble becomes 5.
    let mut adapter = Fake::answers(&[("2101", "6101AABBCC"), ("3B01AABBC5", "7B01")]);
    play(
        &mut adapter,
        &Definitions::default(),
        "set_bits 01 5 5 0F 05\nxor_bits 01 5 3 FF 01\n",
    );
    assert_eq!(adapter.log, ["2101", "3B01AABBC5", "2101", "3B01ABBBCC"]);
}

#[test]
fn jumps_and_exits_on_bit_tests() {
    let mut adapter = Fake::answers(&[("221201", "6212010640"), ("2E1201FF", "6E1201")]);
    let text =
        "goto_if 1201 5 4 FF 06 found\n2E1201FF\n:found\nexit_if_not 1201 5 5 FF 41\n2E1201FF\n";
    let screen = play(&mut adapter, &Definitions::default(), text);
    // Byte 4 matched, so the first write was skipped; byte 5 didn't, so the macro ended.
    assert_eq!(adapter.log, ["221201", "221201"]);
    assert!(screen.lines.contains(&"Match. goto: found".to_owned()));
    assert!(screen.lines.contains(&"Not match. Exit".to_owned()));
}

#[test]
fn reads_scaled_values() {
    let mut adapter = Fake::answers(&[("221201", "6212010019")]);
    let screen = play(
        &mut adapter,
        &Definitions::default(),
        "value 1201 5 4 FFFF 25 0 2\nvar\n",
    );
    assert!(
        screen
            .lines
            .iter()
            .any(|l| l.contains("$scaledValue = 312.5")),
        "{:?}",
        screen.lines
    );
    assert!(screen.lines.iter().any(|l| l.ends_with("$hexValue = 19")));
}

#[test]
fn follows_typed_keys() {
    let mut adapter = Fake::answers(&[("3B0200", "7B02")]);
    let mut screen = Screen {
        keys: VecDeque::from(["1".to_owned()]),
        ..Screen::default()
    };
    let text = ":menu\nif_key 0 key0\nif_key 1 key1\ngoto menu\n:key0\nexit\n:key1\n3B0200\nend\n";
    run(
        &mut adapter,
        &Definitions::default(),
        &lines(text),
        &mut screen,
    )
    .unwrap();
    assert_eq!(adapter.log, ["3B0200"]);
}

#[test]
fn stops_when_asked_even_while_waiting() {
    let mut adapter = Fake::default();
    let mut screen = Screen {
        stop_after: Some(3),
        ..Screen::default()
    };
    let started = Instant::now();
    run(
        &mut adapter,
        &Definitions::default(),
        &lines(":top\nwait 30\ngoto top\n"),
        &mut screen,
    )
    .unwrap();
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(screen.lines.last().unwrap(), "# stopped");
}

#[test]
fn refuses_reprogramming() {
    let mut adapter = Fake::default();
    let mut screen = Screen::default();
    for request in ["1002", "10 85", "3400"] {
        let result = run(
            &mut adapter,
            &Definitions::default(),
            &lines(request),
            &mut screen,
        );
        assert!(matches!(result, Err(Error::Refused(_))), "{request}");
    }
    assert!(adapter.log.is_empty());
}

#[test]
fn sends_adapter_lines_as_typed() {
    let mut adapter = Fake::default();
    play(
        &mut adapter,
        &Definitions::default(),
        "at sh 69F\n$hexValue = 0123\n_$hexValue\n",
    );
    assert_eq!(adapter.log, ["command at sh 69F", "command 0123"]);
}

#[test]
fn includes_files_textually() {
    let files = BTreeMap::from([
        ("a.cmd", "1001\ninclude b.cmd # the rest\n"),
        ("b.cmd", ":again\n1003\n"),
        ("loop.cmd", "include loop.cmd\n"),
    ]);
    let mut read = |name: &str| files.get(name).map(|text| (*text).to_owned());
    let lines = expand("include a.cmd\ngoto again\n", &mut read);
    assert_eq!(lines.unwrap(), ["1001", ":again", "1003", "goto again"]);
    assert!(matches!(
        expand("include loop.cmd", &mut read),
        Err(Error::Syntax(_))
    ));
    assert!(matches!(
        expand("include missing.cmd", &mut read),
        Err(Error::Syntax(_))
    ));
}

#[test]
fn reads_variables_like_ddt4all() {
    assert_eq!(last_variable("at sh $txa"), Some("$txa"));
    assert_eq!(last_variable("$addr = 26"), None);
    assert_eq!(last_variable("x$a $b"), Some("$b"));
    assert_eq!(
        definition("$addr = 26"),
        Some(("$addr".into(), "26".into()))
    );
    assert_eq!(definition("$a=b=c"), Some(("$a".into(), "b".into())));
    assert_eq!(definition("22F1A0"), None);
    assert_eq!(python_str(312.5), "312.5");
    assert_eq!(python_str(50.0), "50.0");
}
