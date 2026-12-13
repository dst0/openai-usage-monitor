use super::binding_mismatch::BindingMismatch;

#[derive(Debug)]
pub(super) enum DispatchMarkError {
    /// The Desktop account binding failed; the mismatch names which part.
    BindingRefused(BindingMismatch),
    Other(String),
}

impl std::fmt::Display for DispatchMarkError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BindingRefused(mismatch) => write!(
                formatter,
                "Active Desktop account or process changed before recovery dispatch (binding={mismatch})"
            ),
            Self::Other(error) => formatter.write_str(error),
        }
    }
}
