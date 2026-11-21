//! Native plugin editor windows (VST2 and VST3).
//!
//! Both formats get an X11 parent window owned by Klyntone.  Before mapping we
//! mark it as a dialog and (when possible) as transient for the main window so
//! tiling compositors keep it floating.  VST3 editors use the shared instance
//! from [`crate::plugin_instances`], so the GUI and the audio callback talk to
//! the same plugin state.

use std::ffi::c_void;
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use vst3_host::WindowHandle;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ConfigureWindowAux, ConnectionExt, CreateWindowAux, EventMask, PropMode, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as WrapperConnectionExt;

use crate::plugin_instances::{SharedPlugin, SharedVst2, SharedVst3};

const EDITOR_IDLE_INTERVAL: Duration = Duration::from_millis(30);
const HYPRLAND_CLASS: &str = "klyntone-plugin-editor";

pub struct NativeEditor {
    kind: EditorKind,
}

enum EditorKind {
    Vst3(Box<Vst3EditorWindow>),
    Vst2(Box<Vst2EditorWindow>),
}

impl NativeEditor {
    /// Opens a VST2 editor on a worker thread.  Some yabridge/Wine plugins
    /// (u-he, for example) show a modal data-file dialog from `effEditOpen`;
    /// doing that on the UI thread would freeze the whole application.
    pub fn open_vst2_async(
        shared: Arc<SharedVst2>,
        title: String,
        parent_x11: Option<u32>,
        cascade: i32,
        request_hyprland_float: bool,
    ) -> Receiver<Result<Self, String>> {
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let result = Vst2EditorWindow::open(
                &shared,
                &title,
                parent_x11,
                cascade,
                request_hyprland_float,
            )
            .map(|window| Self {
                kind: EditorKind::Vst2(Box::new(window)),
            });
            let _ = sender.send(result);
        });
        receiver
    }

    pub fn open(
        plugin: &SharedPlugin,
        title: &str,
        parent_x11: Option<u32>,
        cascade: i32,
        request_hyprland_float: bool,
    ) -> Result<Self, String> {
        let kind = match plugin {
            SharedPlugin::Vst3(shared) => EditorKind::Vst3(Box::new(Vst3EditorWindow::open(
                shared,
                title,
                parent_x11,
                cascade,
                request_hyprland_float,
            )?)),
            SharedPlugin::Vst2(shared) => EditorKind::Vst2(Box::new(Vst2EditorWindow::open(
                shared,
                title,
                parent_x11,
                cascade,
                request_hyprland_float,
            )?)),
            SharedPlugin::Lv2(_) => {
                return Err("LV2 usa el panel genérico de parámetros".to_string());
            }
        };
        Ok(Self { kind })
    }

    pub fn poll(&mut self) {
        match &mut self.kind {
            EditorKind::Vst3(window) => window.poll(),
            EditorKind::Vst2(window) => window.poll(),
        }
    }

    pub fn is_open(&self) -> bool {
        match &self.kind {
            EditorKind::Vst3(window) => !window.close_requested,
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

struct Vst3EditorWindow {
    shared: Arc<SharedVst3>,
    x11: X11ParentWindow,
    close_requested: bool,
}

impl Vst3EditorWindow {
    fn open(
        shared: &Arc<SharedVst3>,
        title: &str,
        parent_x11: Option<u32>,
        cascade: i32,
        request_hyprland_float: bool,
    ) -> Result<Self, String> {
        let (width, height) = {
            let plugin = shared.lock();
            plugin.get_editor_size().unwrap_or((880, 620))
        };
        let x11 = X11ParentWindow::create(
            title,
            width,
            height,
            parent_x11,
            cascade,
            request_hyprland_float,
        )?;
        let result = shared
            .lock()
            .open_editor(WindowHandle::from_x11(x11.window));
        if let Err(error) = result {
            x11.destroy();
            return Err(format!("No se pudo abrir el editor VST3: {error}"));
        }
        Ok(Self {
            shared: Arc::clone(shared),
            x11,
            close_requested: false,
        })
    }

    fn poll(&mut self) {
        if self.x11.poll_close() {
            self.close_requested = true;
            return;
        }
        let Ok(mut plugin) = self.shared.plugin.try_lock() else {
            return;
        };
        // VSTGUI editors (and other IRunLoop users) only paint and process
        // events when the host services their timers/fds.
        plugin.service_run_loop();
        if let Some((width, height)) = plugin.take_editor_resize_request() {
            drop(plugin);
            self.x11.resize(width, height);
        }
    }

    fn close(&mut self) {
        let _ = self.shared.lock().close_editor();
        self.x11.destroy();
    }
}

struct Vst2EditorWindow {
    shared: Arc<SharedVst2>,
    x11: X11ParentWindow,
    close_requested: bool,
    last_idle: Instant,
}

impl Vst2EditorWindow {
    fn open(
        shared: &Arc<SharedVst2>,
        title: &str,
        parent_x11: Option<u32>,
        cascade: i32,
        request_hyprland_float: bool,
    ) -> Result<Self, String> {
        if !shared.has_editor {
            return Err("el plugin VST2 no tiene editor nativo".to_string());
        }
        let x11 =
            X11ParentWindow::create(title, 820, 620, parent_x11, cascade, request_hyprland_float)?;
        {
            let mut plugin = shared.lock();
            plugin
                .open_editor(x11.window as usize as *mut c_void)
                .map_err(|error| {
                    x11.destroy();
                    format!("No se pudo abrir el editor VST2: {error}")
                })?;
            if let Some((width, height)) = plugin.editor_size().filter(|(w, h)| *w > 0 && *h > 0) {
                x11.resize(width, height);
            }
        }
        Ok(Self {
            shared: Arc::clone(shared),
            x11,
            close_requested: false,
            last_idle: Instant::now(),
        })
    }

    fn poll(&mut self) {
        if self.x11.poll_close() {
            self.close_requested = true;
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
        let _ = self.shared.lock().close_editor();
        self.x11.destroy();
    }
}

/// X11 top-level parent window for a plugin editor.
struct X11ParentWindow {
    connection: RustConnection,
    window: u32,
    wm_delete: u32,
}

impl X11ParentWindow {
    #[allow(clippy::too_many_arguments)]
    fn create(
        title: &str,
        width: i32,
        height: i32,
        parent_x11: Option<u32>,
        cascade: i32,
        request_hyprland_float: bool,
    ) -> Result<Self, String> {
        let (connection, screen_number) =
            x11rb::connect(None).map_err(|error| format!("X11: {error}"))?;
        let screen = connection
            .setup()
            .roots
            .get(screen_number)
            .ok_or_else(|| "X11: pantalla no disponible".to_string())?
            .clone();
        let width = width.clamp(320, 3840) as u16;
        let height = height.clamp(240, 2160) as u16;
        let cascade = cascade.clamp(0, 12) * 24;
        let x = ((screen.width_in_pixels as i32 - width as i32) / 2 + cascade)
            .clamp(0, (screen.width_in_pixels as i32 - width as i32).max(0)) as i16;
        let y = ((screen.height_in_pixels as i32 - height as i32) / 2 + cascade)
            .clamp(0, (screen.height_in_pixels as i32 - height as i32).max(0))
            as i16;
        let window = connection
            .generate_id()
            .map_err(|error| format!("X11 id: {error}"))?;

        connection
            .create_window(
                x11rb::COPY_FROM_PARENT as u8,
                window,
                screen.root,
                x,
                y,
                width,
                height,
                0,
                WindowClass::INPUT_OUTPUT,
                x11rb::COPY_FROM_PARENT,
                &CreateWindowAux::new()
                    .background_pixel(screen.white_pixel)
                    .event_mask(EventMask::EXPOSURE | EventMask::STRUCTURE_NOTIFY),
            )
            .map_err(|error| format!("X11 create: {error}"))?;

        let wm_protocols = intern(&connection, b"WM_PROTOCOLS")?;
        let wm_delete = intern(&connection, b"WM_DELETE_WINDOW")?;
        let net_wm_type = intern(&connection, b"_NET_WM_WINDOW_TYPE")?;
        let net_wm_type_dialog = intern(&connection, b"_NET_WM_WINDOW_TYPE_DIALOG")?;
        let net_wm_state = intern(&connection, b"_NET_WM_STATE")?;
        let skip_taskbar = intern(&connection, b"_NET_WM_STATE_SKIP_TASKBAR")?;
        let skip_pager = intern(&connection, b"_NET_WM_STATE_SKIP_PAGER")?;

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
            .change_property32(
                PropMode::REPLACE,
                window,
                net_wm_type,
                AtomEnum::ATOM,
                &[net_wm_type_dialog],
            )
            .map_err(|error| format!("X11 window type: {error}"))?;
        connection
            .change_property32(
                PropMode::REPLACE,
                window,
                net_wm_state,
                AtomEnum::ATOM,
                &[skip_taskbar, skip_pager],
            )
            .map_err(|error| format!("X11 window state: {error}"))?;
        if let Some(parent) = parent_x11 {
            let wm_transient_for = intern(&connection, b"WM_TRANSIENT_FOR")?;
            connection
                .change_property32(
                    PropMode::REPLACE,
                    window,
                    wm_transient_for,
                    AtomEnum::WINDOW,
                    &[parent],
                )
                .map_err(|error| format!("X11 transient: {error}"))?;
        }
        let mut class = Vec::new();
        class.extend_from_slice(HYPRLAND_CLASS.as_bytes());
        class.push(0);
        class.extend_from_slice(b"KlyntonePluginEditor");
        class.push(0);
        connection
            .change_property8(
                PropMode::REPLACE,
                window,
                AtomEnum::WM_CLASS,
                AtomEnum::STRING,
                &class,
            )
            .map_err(|error| format!("X11 class: {error}"))?;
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

        if request_hyprland_float {
            request_hyprland_floating(title.to_string());
        }

        Ok(Self {
            connection,
            window,
            wm_delete,
        })
    }

    fn resize(&self, width: i32, height: i32) {
        if width <= 0 || height <= 0 {
            return;
        }
        let _ = self.connection.configure_window(
            self.window,
            &ConfigureWindowAux::new()
                .width(width as u32)
                .height(height as u32),
        );
        let _ = self.connection.flush();
    }

    fn poll_close(&self) -> bool {
        while let Ok(Some(event)) = self.connection.poll_for_event() {
            if let Event::ClientMessage(message) = event
                && message.data.as_data32()[0] == self.wm_delete
            {
                return true;
            }
        }
        false
    }

    fn destroy(&self) {
        let _ = self.connection.destroy_window(self.window);
        let _ = self.connection.flush();
    }
}

fn intern(connection: &RustConnection, name: &[u8]) -> Result<u32, String> {
    Ok(connection
        .intern_atom(false, name)
        .map_err(|error| format!("X11 atom: {error}"))?
        .reply()
        .map_err(|error| format!("X11 atom: {error}"))?
        .atom)
}

/// Hyprland floats X11 dialogs in most setups, but a runtime fallback removes
/// any doubt: if the compositor still reports the window as tiled, ask it to
/// float this specific window.  Runs off the UI thread and is a no-op outside
/// Hyprland.
fn request_hyprland_floating(title: String) {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
        return;
    }
    std::thread::spawn(move || {
        for _ in 0..10 {
            let output = Command::new("hyprctl").args(["-j", "clients"]).output();
            if let Ok(output) = output
                && let Ok(clients) =
                    serde_json::from_slice::<Vec<serde_json::Value>>(&output.stdout)
                && let Some(client) = clients.iter().find(|client| {
                    matches!(
                        client["class"].as_str(),
                        Some(HYPRLAND_CLASS) | Some("KlyntonePluginEditor")
                    ) && client["title"].as_str() == Some(title.as_str())
                })
            {
                if client["floating"].as_bool() == Some(true) {
                    return;
                }
                if let Some(address) = client["address"].as_str() {
                    let _ = Command::new("hyprctl")
                        .args(["dispatch", "setfloating", &format!("address:{address}")])
                        .status();
                }
                return;
            }
            std::thread::sleep(Duration::from_millis(80));
        }
    });
}
