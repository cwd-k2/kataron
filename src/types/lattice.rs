//! Closed meets simplify by inclusion. Keep unresolved meets symbolic so
//! application can normalize them again after substitution.
use super::*;
impl Ty {
    pub(crate) fn meet(self, rhs: Self) -> Self {
        if self == rhs || rhs == Any || self == Never {
            return self;
        }
        if self == Any || rhs == Never {
            return rhs;
        }
        if self == Unknown || rhs == Unknown {
            return Unknown;
        }
        if rhs.accepts(&self) == Verdict::Ok {
            return self;
        }
        if self.accepts(&rhs) == Verdict::Ok {
            return rhs;
        }
        match (self, rhs) {
            (Union(xs), b) | (b, Union(xs)) if xs.len() <= 32 => xs
                .into_iter()
                .map(|x| x.meet(b.clone()))
                .fold(Never, Self::join),
            (Record(xs), Record(ys))
                if xs.iter().any(|(k, (a, optional))| {
                    *optional && ys.get(k).is_some_and(|(b, other)| *other && a != b)
                }) =>
            {
                // A missing key satisfies both optional fields. Never infer
                // disjointness solely from the types of a field that may be absent.
                let mut both = vec![Record(xs), Record(ys)];
                both.sort_by_cached_key(Ty::notation);
                Intersection(both)
            }
            (Record(mut xs), Record(ys)) => {
                for (k, (v, opt)) in ys {
                    if let Some((old, o)) = xs.get(&k) {
                        // Shared mutable slots are invariant.
                        if old != &v {
                            return Never;
                        }
                        xs.insert(k, (v, *o && opt));
                    } else {
                        xs.insert(k, (v, opt));
                    }
                }
                Record(xs)
            }
            (Constraint(a, p), Constraint(b, q)) if a == b => Constraint(a, format!("{p} && {q}")),
            (Int | Num | Bool | Str | Undef, Int | Num | Bool | Str | Undef) => Never,
            (a, b) => {
                let mut set = vec![];
                for item in [a, b] {
                    if let Intersection(ts) = item {
                        set.extend(ts)
                    } else {
                        set.push(item)
                    }
                }
                set.sort_by_cached_key(Ty::notation);
                set.dedup();
                Intersection(set)
            }
        }
    }
}
