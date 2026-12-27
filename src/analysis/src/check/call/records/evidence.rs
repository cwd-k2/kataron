//! A fact is local to one edge of one call. It never changes the
//! caller's mutable storage or supplies a runtime proof certificate.
use super::*;

// Absence is distinct from a present undef. Never denotes an empty set
// of present values, so a branch is dead only if absence is excluded too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FieldState {
    pub(super) absent: bool,
    pub(super) present: Ty,
}

impl FieldState {
    pub(super) fn possible(&self) -> bool {
        self.absent || self.present != Never
    }

    pub(super) fn split(self, test: FieldTest) -> (Self, Self) {
        let (yes, no) = match test {
            FieldTest::Exists => (self.present, Never),
            FieldTest::Defined => {
                let no = if self.present == Never || self.present.definitely_defined() {
                    Never
                } else {
                    Undef
                };
                (self.present.defined(), no)
            }
        };
        (
            Self {
                absent: false,
                present: yes,
            },
            Self {
                absent: self.absent,
                present: no,
            },
        )
    }

    pub(super) fn value(self) -> Ty {
        if self.absent {
            self.present.nullable()
        } else {
            self.present
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Enumerate all subsets of {missing, undef, integer, text}. The
    // independent oracle filters concrete cases before abstraction.
    #[test]
    fn guard_partitions_match_concrete_lookup() {
        let concrete = [None, Some(Undef), Some(Int), Some(Str)];
        let abstract_set = |mask: usize| {
            let mut present = Never;
            for (i, ty) in concrete.iter().enumerate() {
                if mask & (1 << i) != 0
                    && let Some(t) = ty
                {
                    present = present.join(t.clone());
                }
            }
            FieldState {
                absent: mask & 1 != 0,
                present,
            }
        };
        for mask in 0..(1 << concrete.len()) {
            for test in [FieldTest::Defined, FieldTest::Exists] {
                let mut passing = 0;
                for (i, value) in concrete.iter().enumerate() {
                    let pass = match test {
                        FieldTest::Exists => value.is_some(),
                        FieldTest::Defined => !matches!(value, None | Some(Undef)),
                    };
                    if pass {
                        passing |= 1 << i;
                    }
                }
                let (yes, no) = abstract_set(mask).split(test);
                assert_eq!(yes, abstract_set(mask & passing));
                assert_eq!(no, abstract_set(mask & !passing));
                assert_eq!(yes.possible(), mask & passing != 0);
                assert_eq!(no.possible(), mask & !passing != 0);
            }
        }
    }
}
