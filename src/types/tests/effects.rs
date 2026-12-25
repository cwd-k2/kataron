use kataron_types::{Bindings, Effects, Ty};

#[test]
fn unresolved_effect_difference_is_not_pure() {
    let io = Effects::label("IO");
    let remaining = Effects::variable("e".into()).product(io.clone(), false);
    assert!(remaining.has_products());
    assert!(!remaining.is_empty());
    let mut bindings = Bindings::new();
    assert_eq!(remaining.subst(&bindings), None);
    bindings.insert("!e".into(), Ty::EffectSet(io.clone()));
    assert_eq!(remaining.subst(&bindings), Some(Effects::default()));
    let mut both = io;
    both.extend(&Effects::label("State"));
    bindings.insert("!e".into(), Ty::EffectSet(both));
    assert_eq!(remaining.subst(&bindings), Some(Effects::label("State")));
}
