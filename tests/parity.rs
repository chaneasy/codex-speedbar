//! Synthetic 0.2.1 cases with whole-second duration labels. Times in the fixture are UTC on
//! 2025-01-01; localize them for the machine running the test.
use chrono::{Local, NaiveDate, NaiveTime};
use serde::Deserialize;
use speedbar::{replay, view::View};

#[derive(Deserialize)]
struct Fixtures {
    inputs: Vec<String>,
    expected: Vec<Expected>,
    checks: Vec<(usize, i64, bool, usize)>,
}
#[derive(Deserialize)]
struct Expected {
    fields: Vec<String>,
    description: String,
    live: bool,
    warning: bool,
}

#[test]
fn fields_and_accessibility() {
    let mut fixtures: Fixtures = serde_json::from_str(include_str!("data/parity.json")).unwrap();
    assert_eq!(fixtures.checks.len(), 150);
    for row in &mut fixtures.expected {
        assert_eq!(row.fields.len(), 43);
        for index in [4, 6] {
            let field = &mut row.fields[index];
            let Some(clock) = field.get(..8) else {
                continue;
            };
            if let Ok(t) = NaiveTime::parse_from_str(clock, "%H:%M:%S") {
                let local = NaiveDate::from_ymd_opt(2025, 1, 1)
                    .unwrap()
                    .and_time(t)
                    .and_utc()
                    .with_timezone(&Local)
                    .format("%H:%M:%S")
                    .to_string();
                row.description = row.description.replace(clock, &local);
                field.replace_range(..8, &local);
            }
        }
    }
    for (i, (input, now, zh, output)) in fixtures.checks.into_iter().enumerate() {
        let expected = &fixtures.expected[output];
        let view = View::new(&replay(fixtures.inputs[input].as_bytes(), now), zh);
        for (j, field) in view.fields.iter().enumerate() {
            assert_eq!(field.as_ref(), expected.fields[j], "case {i}, field {j}");
        }
        assert_eq!(view.description(zh), expected.description, "case {i}");
        assert_eq!(view.live, expected.live);
        assert_eq!(view.warning, expected.warning);
    }
}
