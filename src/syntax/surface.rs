use super::{Contracts, contract, parser};
#[derive(Clone)]
pub(super) struct Surface {
    pub text: String,
    pub contracts: Contracts,
}

pub(super) fn parse(src: &str) -> Option<(tree_sitter::Tree, Surface)> {
    let (text, contracts) = contract::lower(src)?;
    let tree = parser().parse(&text, None)?;
    Some((tree, Surface { text, contracts }))
}
