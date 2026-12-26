#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Model {
    Options,
    DecodeJson,
    EncodeJson,
    NewCodec,
    NewFile,
    Position,
    Reposition,
    EndOfFile,
    CloseFile,
    PathJoin,
    PathDirectory,
    PathTest,
    PathSplit,
    PathParts,
    PathTriple,
    PathConstant,
    PathTemp,
    PathUnary,
    PathRelative,
}

use kataron_types::{Ty, Ty::*, contexts};

/// Closed set of operations the checker needs to interpret. Most new
/// bindings only select a contract, without adding an operation.
pub enum Operation {
    Value(Ty),
    Constructor { nullable: bool },
    Decode,
    Options,
}
pub struct CallSpec {
    pub arity: (usize, usize),
    pub effect: Option<(&'static str, &'static str)>,
    pub input: Option<(Ty, usize, &'static str)>,
    pub operation: Operation,
}

impl Model {
    pub fn contract(self, count: usize) -> CallSpec {
        use Model::*;
        use Operation::{Constructor, Value};
        let all = usize::MAX;
        let file = Some(("file handle", "IO"));
        let codec = Some(("JSON codec", "Exn"));
        let path = Some(("filesystem path", "IO"));
        let component = |n| Some((Str.join(Num), n, "path component"));
        let (arity, effect, input, operation) = match self {
            Options => (
                (0, all),
                Some(("option parsing", "IO")),
                None,
                Operation::Options,
            ),
            DecodeJson => (
                (1, 1),
                codec,
                Some((Str, 1, "JSON input")),
                Operation::Decode,
            ),
            EncodeJson => ((1, 1), codec, None, Value(Str)),
            NewCodec => ((0, 0), None, None, Constructor { nullable: false }),
            NewFile => ((0, 3), file, None, Constructor { nullable: true }),
            Position => ((0, 0), file, None, Value(Int)),
            Reposition => ((2, 2), file, Some((Num, 2, "seek position")), Value(Bool)),
            EndOfFile | CloseFile => ((0, 0), file, None, Value(Bool)),
            PathTest => ((1, 1), None, component(all), Value(Bool)),
            PathJoin => (
                (0, all),
                None,
                component(all),
                Value(if count == 0 { Undef } else { Str }),
            ),
            PathDirectory => ((0, all), None, component(all), Value(Str)),
            PathSplit => (
                (1, 2),
                None,
                component(1),
                Value(contexts(Str, Tuple(vec![Str; 3]))),
            ),
            PathParts => (
                (1, 1),
                None,
                component(1),
                Value(contexts(Int, Str.array())),
            ),
            PathTriple => ((3, 3), None, component(all), Value(Str)),
            PathUnary => ((1, 1), None, component(1), Value(Str)),
            PathConstant => ((0, 0), None, None, Value(Str)),
            PathTemp => ((0, 0), path, None, Value(Str)),
            PathRelative => ((1, 2), path, component(all), Value(Str)),
        };
        CallSpec {
            arity,
            effect,
            input,
            operation,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signatures_and_operations_are_selected_together() {
        let seek = Model::Reposition.contract(2);
        assert_eq!(seek.arity, (2, 2));
        assert!(matches!(seek.input, Some((Num, 2, _))));
        assert!(matches!(seek.effect, Some((_, "IO"))));
        assert!(matches!(seek.operation, Operation::Value(Bool)));
        let decode = Model::DecodeJson.contract(1);
        assert!(matches!(decode.operation, Operation::Decode));
        assert_eq!(decode.arity, (1, 1));
        assert!(matches!(decode.effect, Some((_, "Exn"))));
        assert!(matches!(
            Model::PathJoin.contract(0).operation,
            Operation::Value(Undef)
        ));
        assert!(matches!(
            Model::PathJoin.contract(1).operation,
            Operation::Value(Str)
        ));
    }
}
