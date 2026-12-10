use crate::{Host, Permission};
use serde::Serialize;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolStatus {
    Succeeded,
    Failed,
    Unavailable,
    PermissionDenied,
    Canceled,
    RetryableError,
    OutcomeUnknown,
}

#[derive(Debug)]
pub(crate) struct ToolFailure {
    pub(crate) status: ToolStatus,
    pub(crate) detail: String,
    pub(crate) approval_declined: bool,
}

impl ToolFailure {
    pub(crate) fn new(status: ToolStatus, detail: impl Into<String>) -> Self {
        Self {
            status,
            detail: detail.into(),
            approval_declined: false,
        }
    }

    pub(crate) fn canceled() -> Self {
        Self::new(ToolStatus::Canceled, "The operation was canceled.")
    }
}

impl From<String> for ToolFailure {
    fn from(detail: String) -> Self {
        Self::new(ToolStatus::Failed, detail)
    }
}

impl From<&str> for ToolFailure {
    fn from(detail: &str) -> Self {
        Self::new(ToolStatus::Failed, detail)
    }
}

pub(crate) fn report(outcome: Result<String, ToolFailure>) -> (ToolStatus, String) {
    let failure = match outcome {
        Ok(text) => return (ToolStatus::Succeeded, text),
        Err(failure) => failure,
    };
    let context = match failure.status {
        ToolStatus::Succeeded | ToolStatus::Failed => "",
        ToolStatus::Unavailable => "Unavailable. ",
        ToolStatus::PermissionDenied => {
            "Permission denied. Respect the decision and use an alternative only if it preserves the same access boundary. "
        }
        ToolStatus::Canceled => "Canceled. ",
        ToolStatus::RetryableError => "Retryable read error. ",
        ToolStatus::OutcomeUnknown => {
            "Outcome unknown. The operation may already have taken effect. Verify its state before attempting it again. "
        }
    };
    (
        failure.status,
        format!("Tool error: {context}{}", failure.detail),
    )
}

pub(crate) async fn request_approval(
    host: &impl Host,
    cancel: &CancellationToken,
    permission: Permission,
) -> Result<(), ToolFailure> {
    tokio::select! {
        biased;
        _ = cancel.cancelled() => Err(ToolFailure::canceled()),
        allowed = host.approve(permission) => if allowed {
            Ok(())
        } else {
            Err(ToolFailure {
                approval_declined: true,
                ..ToolFailure::new(ToolStatus::PermissionDenied, "Approval was declined.")
            })
        },
    }
}
