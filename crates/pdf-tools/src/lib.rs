//! pdf-tools: read label PDFs (physical size, rotation, boxes) and compose
//! them onto sheets *without rasterising*: every source page becomes a Form
//! XObject that is drawn at its exact physical size.

pub mod compose;
mod layers;
pub mod geometry;
pub mod testutil;

pub use compose::{compose, verify_export, ComposeInput, ComposeLabel, ExportReport, MarkIn, PlacementIn};
pub use geometry::{inspect_file, inspect_file_with, PageGeometry, PdfInfo};
pub use layers::{role, LayerInfo, ALWAYS_SHOWN, CAPTION_SUFFIX, DEFAULT_VARIABLES, NEVER_SHOWN};

pub const MM_PER_PT: f64 = 25.4 / 72.0;
pub const PT_PER_MM: f64 = 72.0 / 25.4;

#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    #[error("Could not read the PDF: {0}")]
    Read(String),
    #[error("This PDF is password protected and cannot be opened.")]
    Encrypted,
    #[error("The PDF has no pages.")]
    NoPages,
    #[error("Invalid PDF structure: {0}")]
    Invalid(String),
    #[error("Could not write the PDF: {0}")]
    Write(String),
    #[error("Export verification failed: {0}")]
    Verification(String),
}

impl From<lopdf::Error> for PdfError {
    fn from(e: lopdf::Error) -> Self { PdfError::Read(e.to_string()) }
}
