// Generated from perl/contract.json by kataron-dev contract. Do not edit.
pub(crate) const ABI: &str = "1-1f2ca00d5c10d0bfd46437924c113f99662735e05d59bed2b6c3aff388850e47";
wire_types! {
    Any => "Any" ()
    Int => "Int" ()
    Num => "Num" ()
    Str => "Str" ()
    Bool => "Bool" ()
    Undef => "Undef" ()
    Never => "Never" ()
    Void => "Void" ()
    Code => "CODE" (args, result)
    Apply => "apply" (constructor, args)
    Array => "array" (item)
    Hash => "hash" (item)
    Intersection => "intersection" (members)
    Named => "named" (name)
    Object => "object" (name, layout, slot)
    Record => "record" (fields, row)
    Recursive => "recursive" (slot)
    Refined => "refined" (base, predicate, label)
    Scalar => "scalar" (item)
    Tuple => "tuple" (items)
    TupleRef => "tuple_ref" (items)
    Union => "union" (members)
    Var => "var" (name)
}
record_field!(optional, value);
runtime_policy! {
    slots [Int, Num, Str, Bool, Undef]
    proof [Int, Num, Str, Bool]
    brands [Int, Str]
    wrapper ["defer_statement", "goto_expression", "substitution_regexp", "try_statement"]
}
