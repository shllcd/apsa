pub mod diagnostic;
pub mod highlight;
pub mod server;

pub use diagnostic::{Diagnostic, diagnostics};
pub use highlight::{Highlight, HighlightKind, highlight};
