//! What the updater knows between its steps: the status the interface shows
//! and the rules by which a check, a channel change and an installation
//! take turns. Nothing here reaches the network, the disk or a window;
//! `updater` does, and holds this state through `Host`.

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

/// One changelog entry, as changelog/zh-CN.md has it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReleaseEntry {
    pub version: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    /// The entry's Markdown.
    pub notes: String,
    /// The entry in other languages, by locale (`de-DE`: changelog/de-DE.md).
    /// Notes signed before 0.3 have none, those up to 0.4.0 English only.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub translations: BTreeMap<String, String>,
}

/// Lifecycle phase of the background updater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdatePhase {
    Disabled,
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Ready,
    Installing,
    Error,
}

impl UpdatePhase {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Idle => "idle",
            Self::Checking => "checking",
            Self::UpToDate => "upToDate",
            Self::Available => "available",
            Self::Downloading => "downloading",
            Self::Ready => "ready",
            Self::Installing => "installing",
            Self::Error => "error",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateStatus {
    pub state: UpdatePhase,
    pub version: Option<String>,
    /// Signed changelog entries of `version` and the releases before it,
    /// newest first.
    pub releases: Option<Vec<ReleaseEntry>>,
    /// Release date, Unix ms.
    pub date: Option<i64>,
    pub received: u64,
    /// The installer's size once known.
    pub total: Option<u64>,
    /// Why the last check failed, or why updates are disabled.
    pub error: Option<String>,
    /// Last finished check, Unix ms.
    pub checked_at: Option<i64>,
    /// Where the last answer came from: "GitHub" or the proxy's host.
    pub source: Option<String>,
    /// Not an installation (the standalone exe): updates are downloaded by hand.
    pub portable: bool,
}

pub(crate) struct Inner {
    pub(crate) status: UpdateStatus,
}

impl Inner {
    pub(crate) fn new(status: UpdateStatus) -> Self {
        Self { status }
    }
}

/// The updater's state as `Host` holds it.
pub struct Updates(pub(crate) Mutex<Inner>);

/// Why an update was not installed. `cancelled`: the administrator prompt
/// was declined, which is no failure.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InstallError {
    pub cancelled: bool,
    pub message: String,
}

impl InstallError {
    pub(crate) fn failed(message: String) -> Self {
        Self {
            cancelled: false,
            message,
        }
    }
}
