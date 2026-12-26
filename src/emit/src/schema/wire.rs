// Generated from perl/contract.json by kataron-dev contract. Do not edit.
pub(crate) const ABI: &str = "1-0a9cd6f6c3ea129ecf17640d411b33daac28ba787903822cfeada6c4a2474942";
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
    Record => "record" (fields, row)
    Recursive => "recursive" (slot)
    Refined => "refined" (base, predicate, label)
    Scalar => "scalar" (item)
    Tuple => "tuple" (items)
    TupleRef => "tuple_ref" (items)
    Union => "union" (members)
    Var => "var" (name)
    Variant => "variant" (name, cases, slot)
}
record_field!(optional, value);
runtime_policy! {
    slots [Int, Num, Str, Bool, Undef]
    proof [Int, Num, Str, Bool]
    brands [Int, Str]
    wrapper ["defer_statement", "goto_expression", "substitution_regexp", "try_statement"]
}
