//! Value-dependent contracts for external APIs. Package and import policy
//! lives in definitions/perl.json. Never execute the target to infer a type.
mod json;
mod options;
use super::*;

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Model {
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

impl Check<'_> {
    pub(super) fn library_call(
        &mut self,
        site: Expr<'_>,
        model: Model,
        args: &[(Expr<'_>, Ty)],
        spread: bool,
    ) -> Ty {
        use Model::*;
        let (min, max) = match model {
            Options => (0, usize::MAX),
            DecodeJson | EncodeJson | PathUnary => (1, 1),
            PathJoin | PathDirectory => (0, usize::MAX),
            PathTest | PathParts => (1, 1),
            NewCodec => (0, 0),
            NewFile => (0, 3),
            Position | EndOfFile | CloseFile => (0, 0),
            Reposition => (2, 2),
            PathTriple => (3, 3),
            PathConstant | PathTemp => (0, 0),
            PathRelative | PathSplit => (1, 2),
        };
        if spread {
            return self.unresolved(site, args, "library call depends on list expansion".into());
        }
        if !(min..=max).contains(&args.len()) {
            self.out.emit(
                site.span(),
                "ArityMismatch",
                format!(
                    "expected {} arguments, got {}",
                    if min == max {
                        min.to_string()
                    } else if max == usize::MAX {
                        format!("at least {min}")
                    } else {
                        format!("{min}..{max}")
                    },
                    args.len()
                ),
            );
            return Unknown;
        }
        match model {
            NewFile | Position | Reposition | EndOfFile | CloseFile => {
                self.observe(site, "file handle", &Effects::label("IO"));
                match model {
                    NewFile => {
                        let Some(class) = site.field("invocant").filter(|v| v.kind() == "bareword")
                        else {
                            return self.unresolved(site, args, "dynamic handle class".into());
                        };
                        self.remember_instance(site, index::Instance::Fixed(class.text().into()));
                        Named(class.text().into()).nullable()
                    }
                    Position => Int,
                    Reposition => {
                        for (arg, t) in args {
                            self.check_arg(*arg, &Num, t, "seek position");
                        }
                        Bool
                    }
                    _ => Bool,
                }
            }
            NewCodec => {
                let class = site.get("invocant");
                if site
                    .field("invocant")
                    .is_none_or(|v| v.kind() != "bareword")
                {
                    return self.unresolved(site, args, "dynamic codec constructor".into());
                }
                self.remember_instance(site, index::Instance::Fixed(class.into()));
                Named(class.into())
            }
            Options => self.options(site, args),
            DecodeJson | EncodeJson => {
                self.observe(site, "JSON codec", &Effects::label("Exn"));
                let (arg, t) = &args[0];
                if matches!(model, EncodeJson) {
                    return Str;
                }
                self.check_arg(*arg, &Str, t, "JSON input");
                self.json_input(*arg)
            }
            _ => {
                if matches!(model, PathTemp | PathRelative) {
                    self.observe(site, "filesystem path", &Effects::label("IO"));
                }
                for (arg, t) in args.iter().take(if matches!(model, PathSplit) {
                    1
                } else {
                    args.len()
                }) {
                    self.check_arg(*arg, &Str.join(Num), t, "path component");
                }
                match model {
                    PathTest => Bool,
                    PathJoin if args.is_empty() => Undef,
                    PathSplit => builtins::contexts(Str, Tuple(vec![Str; 3])),
                    PathParts => builtins::contexts(Int, Str.array()),
                    _ => Str,
                }
            }
        }
    }
}
