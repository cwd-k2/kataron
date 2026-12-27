# Typing and grammar

The [language reference](syntax.md) gives executable examples. The following sketch summarizes the binding structure.

```text
alias       = "def" name binders? (":" kind)? "=" expression premises? ";"
typeFn      = "def" name? staticGroup+ (":" "Type")? staticBody
            | "def" name staticGroup+ (":" "Type")? "=" type premises? ";"
staticGroup = binders | "(" (staticParam ("," staticParam)*)? ")"
staticParam = (name | scalar) ":" kind
staticBody  = "{" ("my" scalar "=" type ";")* "return"? type ";"? "}"
packageType = "def" "__PACKAGE__" binders? ":" "Type" (";" | "{" fields? "}" ";"?)
union       = type "|" type ("|" type)*
method      = "method" name binders? effects? "(" parameters ")" result? premises? block
instance    = "impl" binders? target "=" term premises? ";"
group       = "where" binders? "(" propositions ")" block
binders     = "<" binder ("," binder)* ">"
binder      = name ":" kind
premises    = "where" propositions
function    = "sub" name? binders? effects? "(" parameters ")" result? premises? block
parameter   = scalar (":" type)? ("=" default)?
result      = ":" type
callback    = binders? effects? "(" types? ")" "->" type
effects     = "[" effect_expression "]"
record      = "+{" fields? "}"
field       = name "?"? ":" type
application = name ("<" arguments ">" | "(" arguments? ")")+
            | scalar "->" "(" arguments ")"
refinement  = type "{" condition "}"
```

A record type and a Perl hash reference both start with `+{`. Use a colon in a field classification and a fat comma in the corresponding Perl value. Parenthesize a refined result so its predicate cannot be confused with the subroutine body.

## Fresh construction and sharing

A fresh literal is checked element by element against its expected type. An existing mutable reference must preserve the types of its writable slots in both directions. Widening an aliased `ArrayRef<Int>` to `ArrayRef<Num>` would allow the new view to store a fraction in the integer array.

A declaration records a storage bound. Its current value may have a narrower type after a guard. Initializing from an unresolved expression retains the bound and supplies no proof that the value meets it. A later checked assignment can establish that fact. Direct aliases share write origins. Inferred parameter writes propagate through named calls so a writer can invalidate a guard in its caller. See [gradual adoption](tools.md#gradual-adoption).

For ordinary local records, assigning a new field value can change the inferred type. After a conditional rebinding, other references may still see the old value. Kataron keeps both possibilities there. A direct write through a choice of declared references must satisfy each known field contract. See [references after a branch](../reviews/record-reads.md#references-after-a-branch).

## Inference

The index collects declarations before inspecting bodies. Iteration propagates argument requirements, results, possible writes and effect bounds across calls. Unresolved recursive signatures receive an `Unchecked` diagnostic. A result annotation can break a recursive type cycle. For implemented functions, the checker infers omitted effects through recursive calls, starting from the empty set and propagating effects until signatures stabilize. Unknown callees prevent a purity guarantee. A generic call binds variables from its actual inputs and checks the instantiated signature. In a union of package types, each arm binds only the type parameters it uses.

## Perl contexts

A list return can be bound to multiple slots. A tuple reference is a single result. Recognized `wantarray` branches retain separate list and scalar meanings. Void calls discard the result. Unsupported list expansions, dynamic dispatch and opaque code are [reported conservatively](tools.md#coverage).
