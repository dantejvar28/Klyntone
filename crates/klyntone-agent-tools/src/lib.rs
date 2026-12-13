//! Agent-callable tools and JSON Schema registry for Klyntone.
//!
//! This crate decouples musical, mixing, DSP, and offline-rendering operations
//! from both the `egui` UI and specific LLM/MCP transports. Every mutation goes
//! through [`klyntone_core::ProjectHistory`] so edits automatically integrate
//! with grouped undo/redo transactions.

pub mod analyzer;
pub mod context;
pub mod error;
pub mod helpers;
pub mod registry;
pub mod tools;

pub use analyzer::{
    AudioAnalysisReport, AudioComparisonReport, BandDeltasDb, BandEnergy, DominantPeak,
    SamplePeakDbfs, SpectrumBands, analyze_samples, analyze_wav, compare_reports, compare_wavs,
    load_wav_samples,
};
pub use context::{LoopRange, SelectionContext, ToolContext};
pub use error::{ToolError, ToolResult};
pub use registry::{FnTool, ToolDefinition, ToolHandler, ToolRegistry};
