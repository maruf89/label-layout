//! layout-core: UI-independent 2D rectangle packing for label sheets.
//!
//! All units are millimetres (f64). Coordinates are top-left origin, y grows
//! downward, which matches the preview. The PDF exporter converts to PDF space.

pub mod cuts;
pub mod maxrects;
pub mod model;
pub mod optimizer;
pub mod shelf;
pub mod template;
pub mod validate;

pub use model::*;
pub use optimizer::{analyze, optimize, optimize_with_pins, Analysis};
pub use validate::{validate, Violation};
pub use template::{recommend, TemplateOption, TemplateReport, TemplateRequest};
