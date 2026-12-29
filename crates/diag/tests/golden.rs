//! Checks the port against values produced by ddt4all itself.
//! Regenerate the fixture with `tools/gen_golden.py`.

use diag::db::{DataItem, EcuData, Endian};
use diag::hex;
use serde::Deserialize;

#[derive(Deserialize)]
struct Golden {
    decode: Vec<Case>,
    encode: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    data: EcuData,
    item: DataItem,
    ecu_endian: Endian,
    #[serde(alias = "request")]
    response: String,
    #[serde(default)]
    value: String,
    expected: Option<String>,
}

fn golden() -> Golden {
    serde_json::from_str(include_str!("golden/ecu_data.json")).expect("fixture parses")
}

fn check(cases: &[Case], run: impl Fn(&Case) -> Option<String>) {
    let failures: Vec<String> = cases
        .iter()
        .enumerate()
        .filter_map(|(i, case)| {
            let got = run(case);
            (got != case.expected).then(|| {
                format!(
                    "case {i} ({} {:?}): got {got:?}, ddt4all {:?}",
                    case.response, case.value, case.expected
                )
            })
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} of {} cases differ:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}

fn decode(case: &Case) -> Option<String> {
    let response = hex::parse(&case.response).unwrap();
    case.data.display(&response, &case.item, case.ecu_endian)
}

#[test]
fn decode_matches_ddt4all() {
    check(&golden().decode, decode);
}

#[test]
#[ignore = "manual release benchmark, see tools/benchmark_decode.py"]
fn benchmark_decode() {
    use std::hint::black_box;
    use std::time::Instant;

    const PASSES: usize = 200;
    let mut cases = golden().decode;
    // Skip truncated replies and widths that trigger console warnings in DDT4All.
    cases.retain(|case| {
        case.expected.is_some() && (!case.data.signed || matches!(case.data.bytes_count, 1 | 2))
    });
    assert!(!cases.is_empty());
    check(&cases, decode);
    let batch = || {
        let start = Instant::now();
        for _ in 0..PASSES {
            for case in &cases {
                black_box(decode(case));
            }
        }
        start.elapsed()
    };
    batch(); // warm up
    let mut times = [(); 11].map(|_| batch());
    times.sort_unstable();
    let seconds = times[times.len() / 2].as_secs_f64();
    let count = cases.len() * PASSES;
    println!(
        "diagally: {count} cases in {:.2} ms, {:.0} cases/s",
        seconds * 1000.0,
        count as f64 / seconds
    );
}

#[test]
fn encode_matches_ddt4all() {
    check(&golden().encode, |case| {
        let mut request = hex::parse(&case.response).unwrap();
        let result = case
            .data
            .encode(&case.value, &mut request, &case.item, case.ecu_endian);
        result.ok().map(|()| hex::upper(&request))
    });
}
