//! Compare the entire set of derived rows, including unexpected extra
//! answers, with independent finite models. No test-only relation API.
use super::*;
use serde_json::json;

fn rows(rules: &Rules, relation: &str) -> BTreeSet<Row> {
    rules.base.rows(relation).map(<[Term]>::to_vec).collect()
}

fn bit(x: u8) -> Term {
    Term::from(if x & 1 == 0 { "0" } else { "1" })
}

fn word(x: u8) -> Term {
    let pair = |x| Term::List(vec![bit(x >> 1), bit(x)]);
    Term::List(vec![pair(x >> 2), pair(x)])
}

#[test]
fn nand_circuit_matches_every_four_bit_sum_and_carry() {
    let mut theory: serde_json::Value =
        serde_json::from_str(include_str!("../../../../example/proofs/adder.json")).unwrap();
    let mut expected = BTreeSet::new();
    for a in 0..16 {
        for b in 0..16 {
            for carry in 0..2 {
                let sum = a + b + carry;
                expected.insert(vec![word(a), word(b), bit(carry), word(sum), bit(sum >> 4)]);
            }
        }
    }
    assert_eq!(expected.len(), 512);
    let goals: Vec<Row> = expected
        .iter()
        .map(|row| {
            let mut goal = vec![Term::from("add4")];
            goal.extend(row.iter().cloned());
            goal
        })
        .collect();
    theory["goals"] = json!(goals);
    let rules = Rules::parse([theory.to_string().as_bytes()]).unwrap();
    assert_eq!(rows(&rules, "add4"), expected);
    let certs = rules.proofs().unwrap();
    assert_eq!(certs.len(), 512);
    let wire = serde_json::to_vec(&certs).unwrap();
    rules
        .verify(&serde_json::from_slice::<Vec<Proof>>(&wire).unwrap())
        .unwrap();

    // Incorrectly feed the original carry into the high half.
    let stage = theory["rules"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|r| r["name"] == "four bits")
        .unwrap();
    stage["body"][1][3] = json!("?cin");
    let broken = theory.to_string();
    let changed = Rules::compile([broken.as_bytes()]).unwrap();
    assert!(changed.verify(&certs).is_err());
    assert!(changed.saturate().err().unwrap().contains("unproved goal"));
}

fn bank(x: u8) -> Term {
    Term::from(if x & 1 == 0 { "L" } else { "R" })
}
fn state(x: u8) -> Row {
    (0..4).map(|i| bank(x >> i)).collect()
}
fn safe(x: u8) -> bool {
    let with_goat = |bit| (x >> bit) & 1u8 == (x >> 2) & 1u8;
    with_goat(0) || (!with_goat(1) && !with_goat(3))
}

#[test]
fn river_crossing_is_safe_and_seven_is_minimal() {
    let rules =
        Rules::parse([include_bytes!("../../../../example/proofs/river.json").as_slice()]).unwrap();
    let states: Vec<_> = (0..16).filter(|&s| safe(s)).collect();
    assert_eq!(states.len(), 10);
    assert_eq!(
        rows(&rules, "safe"),
        states.iter().copied().map(state).collect()
    );
    // Bit zero is the farmer. Enumerate possible passengers on that bank,
    // then flip their bits and discard unsafe destinations.
    let mut edges = BTreeSet::new();
    for &s in &states {
        for passenger in 0..4 {
            if (s >> passenger) & 1 != s & 1 {
                continue;
            }
            let dest = s ^ (1 | (1 << passenger));
            if safe(dest) {
                edges.insert((s, dest));
            }
        }
    }
    assert_eq!(edges.len(), 20);
    assert_eq!(
        rows(&rules, "move"),
        edges
            .iter()
            .map(|&(a, b)| vec![Term::List(state(a)), Term::List(state(b))])
            .collect()
    );
    let mut frontier = BTreeSet::from([0u8]);
    let mut expected = BTreeSet::new();
    for n in 0..=7 {
        assert_eq!(frontier.contains(&15), n == 7);
        for &s in &frontier {
            expected.insert(vec![Term::Atom(n.to_string()), Term::List(state(s))]);
        }
        frontier = edges
            .iter()
            .filter_map(|(a, b)| frontier.contains(a).then_some(*b))
            .collect();
    }
    assert_eq!(rows(&rules, "at"), expected);
    let certs = rules.proofs().unwrap();
    let proof = &certs[0];
    assert_eq!(
        proof
            .steps
            .iter()
            .filter(|s| s.rule.as_deref() == Some("cross"))
            .count(),
        7
    );
    // Each used transition is essential, even where the DAG reuses a fact.
    for (i, step) in proof.steps.iter().enumerate() {
        for j in 0..step.premises.len() {
            let mut forged = certs.clone();
            let original = step.premises[j];
            forged[0].steps[i].premises[j] = (original + 1) % i;
            assert!(rules.verify(&forged).is_err(), "step {i}, premise {j}");
        }
    }
}
