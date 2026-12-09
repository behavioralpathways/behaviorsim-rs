//! Processing subsystems for entity state changes.
//!
//! This module contains processors that operate on entity state, including:
//! - Event processing (internal: interpret/apply/process)
//! - Developmental processing (internal: plasticity, sensitive periods, turning points)
//!
//! # Key Types
//!
//! - [`InterpretedEvent`] - Interpreted event with computed deltas
//!
//! # Internal Functions (crate visibility)
//!
//! The following functions are internal to the crate and used by the Simulation API:
//! - Event processing: `interpret_event`
//! - Developmental: `apply_developmental_effects`
//!
//! The following functions are internal to their modules and used only in tests:
//! - Event: `apply_interpreted_event`, `process_event`

mod developmental;
mod event;

pub(crate) use developmental::apply_developmental_effects;
pub(crate) use event::compute_trust_modulation_factor;
pub(crate) use event::process_event_to_relationships;
pub(crate) use event::{interpret_event, interpret_event_with_traits};
pub use event::InterpretedEvent;
// apply_interpreted_event and process_event are internal to the event module and its tests
