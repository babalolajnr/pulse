pub mod request_tab;
pub mod storage;

use gpui_kit::Global;
use pulse_core::HttpEngine;

pub use request_tab::{BodyMode, ExecutionState, KeyValueRowState, MethodItem, RequestTabState};

/// Application-wide GPUI Global holding the shared async HTTP engine.
pub struct HttpEngineGlobal {
    pub engine: HttpEngine,
}

impl Global for HttpEngineGlobal {}
