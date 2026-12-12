use std::fmt;

/// Why a connection to Codex Desktop's same-user IPC router failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum IpcConnectFailure {
    /// Nothing listens on the router socket: its directory or socket file is
    /// missing, or the socket refuses connections. A router can still appear
    /// while Desktop is starting.
    NoListener(String),
    /// Nothing listens on the router socket although Desktop has run past its
    /// startup grace (`DesktopIpcRouterGate`), so this Desktop build has no
    /// router. Waiting cannot help, and owner-routed recovery is unavailable.
    RouterAbsent(String),
    /// Any other failure: unsafe ownership or mode, a changed socket, a
    /// foreign peer, a failed handshake, or the end of the startup wait.
    Other(String),
}

impl fmt::Display for IpcConnectFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoListener(detail) | Self::RouterAbsent(detail) | Self::Other(detail) => {
                formatter.write_str(detail)
            }
        }
    }
}
