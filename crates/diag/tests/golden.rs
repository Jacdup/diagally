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

#[test]
fn decode_matches_ddt4all() {
    check(&golden().decode, |case| {
        let response = hex::parse(&case.response).unwrap();
        case.data.display(&response, &case.item, case.ecu_endian)
    });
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
