/// Where the live sign-in belongs in the registry: the saved account of its
/// selected workspace, if any, and the other workspaces of the same sign-in.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SignInBinding {
    pub selected: Option<usize>,
    pub siblings: Vec<usize>,
}
