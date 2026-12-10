//! Windows counterpart of `native_editor`.
//!
//! The Win32 embedded editor host is future work (P3).  Until then this module
//! keeps the same public API used by `app.rs`, but every open fails with a
//! clear error so the shared UI falls back to the generic parameter panel.

#![allow(dead_code)]

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

use crate::plugin_instances::{SharedPlugin, SharedVst2};

const NOT_AVAILABLE: &str = "editor nativo no disponible en este target";

pub struct NativeEditor {
    _private: (),
}

impl NativeEditor {
    /// Kept signature-compatible with the Linux host.  The failure is
    /// delivered through the channel, exactly like a real open error.
    pub fn open_vst2_async(
        _shared: Arc<SharedVst2>,
        _title: String,
        _parent_x11: Option<u32>,
        _cascade: i32,
        _request_hyprland_float: bool,
    ) -> Receiver<Result<Self, String>> {
        let (sender, receiver) = mpsc::channel();
        let _ = sender.send(Err(NOT_AVAILABLE.to_string()));
        receiver
    }

    pub fn open(
        _plugin: &SharedPlugin,
        _title: &str,
        _parent_x11: Option<u32>,
        _cascade: i32,
        _request_hyprland_float: bool,
    ) -> Result<Self, String> {
        Err(NOT_AVAILABLE.to_string())
    }

    pub fn poll(&mut self) {}

    pub fn is_open(&self) -> bool {
        false
    }

    pub fn is_hidden(&self) -> bool {
        false
    }

    pub fn show(&mut self) {}

    pub fn hide(&mut self) {}

    pub fn close(&mut self) {}
}

impl Drop for NativeEditor {
    fn drop(&mut self) {
        self.close();
    }
}
