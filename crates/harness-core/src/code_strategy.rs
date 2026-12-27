// Concrete actions remain subject to the normal permission and workspace gates.
use crate::{ToolCall, ToolStatus, Workspace, code_completion, workspace::Check};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Strategy {
    obstacle: Option<Obstacle>,
    environment: String,
    // Only hashes. A denial cannot become permission by changing a timeout.
    refused: Vec<String>,
}
#[derive(Copy, Clone, Serialize, Deserialize, Debug, PartialEq)]
enum Obstacle {
    WrongCheckout,
    MissingRunner,
    Denied,
    Unknown,
    Stale,
    NoTests,
    Failure,
}

impl Strategy {
    pub fn clear_guidance(&mut self) {
        self.obstacle = None;
        self.environment.clear();
    }

    pub fn has_refusals(&self) -> bool { !self.refused.is_empty() }
    pub fn refused(&self, call: &ToolCall) -> bool {
        serde_json::from_str::<Check>(&call.arguments)
            .is_ok_and(|c| self.refused.contains(&c.receipt_hash()))
    }
    pub fn tool(&self) -> Option<&'static str> {
        match self.obstacle? {
            Obstacle::MissingRunner => Some("check_project_commands"),
            Obstacle::Failure | Obstacle::WrongCheckout | Obstacle::NoTests => Some("read_file"),
            _ => None,
        }
    }

    pub fn observe(
        &mut self,
        w: &Workspace,
        call: &ToolCall,
        status: ToolStatus,
        text: &str,
        stable: bool,
    ) {
        let Ok(check) = serde_json::from_str::<Check>(&call.arguments) else {
            return;
        };
        let test = code_completion::is_verification_command(call);
        if matches!(
            status,
            ToolStatus::PermissionDenied | ToolStatus::OutcomeUnknown
        ) && !self.refused(call)
            && self.refused.len() < 32
        {
            self.refused.push(check.receipt_hash());
        }
        if !test && status == ToolStatus::Succeeded {
            return;
        }
        self.environment = code_completion::environment(call).into();
        self.obstacle = match status {
            ToolStatus::PermissionDenied => Some(Obstacle::Denied),
            ToolStatus::OutcomeUnknown => Some(Obstacle::Unknown),
            _ if text.contains("Command not found on PATH") => Some(Obstacle::MissingRunner),
            _ if test && !code_completion::matching_context(w, call) => {
                Some(Obstacle::WrongCheckout)
            }
            ToolStatus::Succeeded if !stable => Some(Obstacle::Stale),
            ToolStatus::Succeeded if !code_completion::successful_verification(call, text) => {
                Some(Obstacle::NoTests)
            }
            ToolStatus::Succeeded => None,
            _ => Some(Obstacle::Failure),
        };
    }

    pub fn guidance(&self) -> String {
        self.guidance_for(false)
    }

    pub fn guidance_for(&self, inspection: bool) -> String {
        let Some(reason) = self.obstacle else {
            return String::new();
        };
        let next = match reason {
            Obstacle::Denied => {
                "Respect the refusal. Do not repeat or bypass it. Continue independent allowed criteria, then identify the blocked one."
            }
            Obstacle::Unknown => {
                "Reconcile the uncertain result using a read-only operation. Do not replay the action."
            }
            Obstacle::WrongCheckout => {
                "Discard this result. Check the selected checkout and bind mount. A container must mount the active root directly at its working directory. Never change a user-specified target silently."
            }
            Obstacle::MissingRunner | Obstacle::Failure if inspection => {
                "Report the observed obstacle. Do not retry unchanged checks, install tools or substitute a runner. Finish independent requested work."
            }
            Obstacle::MissingRunner => {
                "Inspect available executables with check_project_commands. Do not install or substitute an unrequested runner."
            }
            Obstacle::Stale => {
                "Inputs changed. Recheck the affected criteria against the current snapshot."
            }
            Obstacle::NoTests => {
                "Inspect test selection, skips and prerequisites. A green exit with no matching tests is insufficient."
            }
            Obstacle::Failure => {
                "Read the failing assertion or missing dependency. Change a relevant prerequisite before retrying. If blocked, finish independent work."
            }
        };
        format!(
            "\nPrevious {} command ({reason:?}). {next}",
            self.environment
        )
    }
}
