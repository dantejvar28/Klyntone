//! Native plugin editor windows (VST2 and VST3).
//!
//! VST3 editors use `vst3-host`'s own top-level X11 window, which shares the
//! plugin instance with the audio processor.  VST2 has no equivalent in the
//! wrapper, so this module creates a small X11 parent window with `x11rb` and
//! calls `effEditOpen` on the shared instance.

use std::ffi::c_void;
use std::sync::Arc;
use std::time::{Duration, Instant};

use vst3_host::PluginWindow;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ConfigureWindowAux, ConnectionExt, CreateWindowAux, EventMask, PropMode, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as WrapperConnectionExt;

use crate::plugin_instances::{SharedPlugin, SharedVst2, SharedVst3};

const EDITOR_IDLE_INTERVAL: Duration = Duration::from_millis(30);

pub struct NativeEditor {
    kind: EditorKind,
}

enum EditorKind {
    Vst3(Box<PluginWindow>),
    Vst2(Box<Vst2EditorWindow>),
}

impl NativeEditor {
    pub fn open(plugin: &SharedPlugin) -> Result<Self, String> {
        let kind = match plugin {
            SharedPlugin::Vst3(shared) => EditorKind::Vst3(Box::new(Self::open_vst3(shared)?)),
            SharedPlugin::Vst2(shared) => EditorKind::Vst2(Box::new(Self::open_vst2(shared)?)),
            SharedPlugin::Lv2(_) => {
                return Err("LV2 usa el panel genérico de parámetros".to_string());
            }
        };
        Ok(Self { kind })
    }

    fn open_vst3(shared: &Arc<SharedVst3>) -> Result<PluginWindow, String> {
        let mut window = PluginWindow::new(Arc::clone(&shared.plugin));
        window
            .open()
            .map_err(|error| format!("No se pudo abrir el editor VST3: {error}"))?;
        Ok(window)
    }

    fn open_vst2(shared: &Arc<SharedVst2>) -> Result<Vst2EditorWindow, String> {
        if !shared.has_editor {
            return Err("el plugin VST2 no tiene editor nativo".to_string());
        }
        Vst2EditorWindow::open(shared)
    }

    /// Pump native events.  Call once per UI frame for every open editor.
    pub fn poll(&mut self) {
        match &mut self.kind {
            EditorKind::Vst3(window) => {
                let _ = window.service_platform_events();
            }
            EditorKind::Vst2(window) => window.poll(),
        }
    }

    pub fn is_open(&self) -> bool {
        match &self.kind {
            EditorKind::Vst3(window) => window.is_open(),
            EditorKind::Vst2(window) => !window.close_requested,
        }
    }

    pub fn close(&mut self) {
        match &mut self.kind {
            EditorKind::Vst3(window) => window.close(),
            EditorKind::Vst2(window) => window.close(),
        }
    }
}

impl Drop for NativeEditor {
    fn drop(&mut self) {
        self.close();
    }
}

struct Vst2EditorWindow {
    shared: Arc<SharedVst2>,
    connection: RustConnection,
    window: u32,
    wm_delete: u32,
    close_requested: bool,
    last_idle: Instant,
}

impl Vst2EditorWindow {
    fn open(shared: &Arc<SharedVst2>) -> Result<Self, String> {
        let (connection, screen_number) =
            x11rb::connect(None).map_err(|error| format!("X11: {error}"))?;
        let screen = connection
            .setup()
            .roots
            .get(screen_number)
            .ok_or_else(|| "X11: pantalla no disponible".to_string())?
            .clone();
        let window = connection
            .generate_id()
            .map_err(|error| format!("X11 id: {error}"))?;

        let mut title = shared.lock().info().name.clone();
        if title.is_empty() {
            title = "VST2".to_string();
        }
        title.push_str(" · editor");

        connection
            .create_window(
                x11rb::COPY_FROM_PARENT as u8,
                window,
                screen.root,
                80,
                80,
                800,
                600,
                0,
                WindowClass::INPUT_OUTPUT,
                x11rb::COPY_FROM_PARENT,
                &CreateWindowAux::new()
                    .background_pixel(screen.white_pixel)
                    .event_mask(EventMask::EXPOSURE),
            )
            .map_err(|error| format!("X11 create: {error}"))?;

        let wm_protocols = connection
            .intern_atom(false, b"WM_PROTOCOLS")
            .map_err(|error| format!("X11 atom: {error}"))?
            .reply()
            .map_err(|error| format!("X11 atom: {error}"))?
            .atom;
        let wm_delete = connection
            .intern_atom(false, b"WM_DELETE_WINDOW")
            .map_err(|error| format!("X11 atom: {error}"))?
            .reply()
            .map_err(|error| format!("X11 atom: {error}"))?
            .atom;
        connection
            .change_property32(
                PropMode::REPLACE,
                window,
                wm_protocols,
                AtomEnum::ATOM,
                &[wm_delete],
            )
            .map_err(|error| format!("X11 protocols: {error}"))?;
        connection
            .change_property8(
                PropMode::REPLACE,
                window,
                AtomEnum::WM_NAME,
                AtomEnum::STRING,
                title.as_bytes(),
            )
            .map_err(|error| format!("X11 title: {error}"))?;
        connection
            .map_window(window)
            .map_err(|error| format!("X11 map: {error}"))?;
        connection
            .flush()
            .map_err(|error| format!("X11 flush: {error}"))?;

        {
            let mut plugin = shared.lock();
            plugin
                .open_editor(window as usize as *mut c_void)
                .map_err(|error| format!("No se pudo abrir el editor VST2: {error}"))?;
            if let Some((width, height)) = plugin.editor_size().filter(|(w, h)| *w > 0 && *h > 0) {
                let _ = connection.configure_window(
                    window,
                    &ConfigureWindowAux::new()
                        .width(width.max(1) as u32)
                        .height(height.max(1) as u32),
                );
                let _ = connection.flush();
            }
        }

        Ok(Self {
            shared: Arc::clone(shared),
            connection,
            window,
            wm_delete,
            close_requested: false,
            last_idle: Instant::now(),
        })
    }

    fn poll(&mut self) {
        while let Ok(Some(event)) = self.connection.poll_for_event() {
            if let Event::ClientMessage(message) = event
                && message.data.as_data32()[0] == self.wm_delete
            {
                self.close_requested = true;
            }
        }
        if self.close_requested {
            return;
        }
        if self.last_idle.elapsed() >= EDITOR_IDLE_INTERVAL {
            self.last_idle = Instant::now();
            let mut plugin = self.shared.lock();
            if let Err(error) = plugin.editor_idle() {
                tracing::debug!(%error, "VST2 editor idle failed");
                self.close_requested = true;
            }
        }
    }

    fn close(&mut self) {
        {
            let mut plugin = self.shared.lock();
            let _ = plugin.close_editor();
        }
        let _ = self.connection.destroy_window(self.window);
        let _ = self.connection.flush();
    }
}
