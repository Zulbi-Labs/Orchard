//! That there is no task does not say that it is a Lead, so whoever means the Lead has to say so.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunFor {
    /// One phase of a task.
    Task { project: String, task: String },
    /// A project's Lead.
    Lead { project: String },
    /// It belongs to no project. See decision 017.
    Thread,
    /// One flag of an approved design. It reads the logs before a step and says what is in them. See
    /// decision 020.
    Logs { rollout: String },
    /// A read-only opinion about the current review. The worker is never a phase of the task.
    ReviewRequest { task: String },
}

impl RunFor {
    pub fn project(&self) -> Option<&str> {
        match self {
            Self::Task { project, .. } | Self::Lead { project } => Some(project),
            Self::Thread | Self::Logs { .. } | Self::ReviewRequest { .. } => None,
        }
    }

    pub fn task(&self) -> Option<&str> {
        match self {
            Self::Task { task, .. } => Some(task),
            Self::Lead { .. } | Self::Thread | Self::Logs { .. } | Self::ReviewRequest { .. } => {
                None
            }
        }
    }
}
