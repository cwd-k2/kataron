use kataron_logic::{Clause, Database, Program, Row, replay};

#[test]
fn replay_requires_the_same_substitution_across_premises() {
    let row = |items: [&str; 3]| -> Row { items.into_iter().map(Into::into).collect() };
    let rule = Clause {
        name: "compose".into(),
        head: row(["path", "?x", "?z"]),
        body: vec![row(["edge", "?x", "?y"]), row(["edge", "?y", "?z"])],
    };
    let program = Program::from([(rule.name.clone(), rule)]);
    let inputs = vec![row(["edge", "a", "b"]), row(["edge", "b", "c"])];
    let goal = row(["path", "a", "c"]);
    let mut db = Database::default();
    db.solve(&program, inputs.clone()).unwrap();
    let mut proof = db.proof(&goal).unwrap();
    let inputs = inputs.into_iter().collect();
    replay(&program, &inputs, &proof, &goal).unwrap();
    let premises = &mut proof.last_mut().unwrap().premises;
    premises[1] = premises[0];
    assert!(replay(&program, &inputs, &proof, &goal).is_err());
}
