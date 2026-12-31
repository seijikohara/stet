//! The state of the window without its views.

pub mod analysis;
pub mod change;
pub mod kept;
pub mod saving;
pub mod session;
mod spelling;
pub mod tab;
pub mod tree;
pub mod workspace;

pub use analysis::{Analysis, Note, NoteKind};
pub use kept::Kept;
pub use saving::after_save;
pub use tab::{Pending, SaveState, Tab, TabEvent};
pub use workspace::{Workspace, WorkspaceEvent};
