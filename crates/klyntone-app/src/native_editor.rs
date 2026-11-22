//! Native plugin editor windows (VST2 and VST3).
//!
//! Both formats get an X11 parent window owned by Klyntone.  Before mapping we
//! mark it as a dialog and (when possible) as transient for the main window so
//! tiling compositors keep it floating.  VST3 editors use the shared instance
//! from [`crate::plugin_instances`], so the GUI and the audio callback talk to
//! the same plugin state.
//!
//! VST2 editors that need Wine (yabridge) open through
//! [`NativeEditor::open_vst2_async`], which runs `effEditOpen` on a worker
//! thread; `effEditIdle` is serviced with `try_lock` so the UI never waits for
//! the audio thread.  `effEditOpen` still holds the plugin mutex for
//! 200-300 ms, but the audio callback does not wait for it: it uses `try_lock`
//! and masks the missed blocks by repeating the previous block with a short
//! fade (see `project_processor::LockFallback`).
//!
//! The dialog advertises `_NET_WM_ALLOWED_ACTIONS` (including minimize) and
//! honors both EWMH `_NET_WM_STATE_HIDDEN` and ICCCM `WM_CHANGE_STATE`
//! requests by unmapping itself.  It also publishes `_MOTIF_WM_HINTS` asking
//! the WM to draw decorations, but Hyprland ignores those hints on dialogs.
//! Each editor therefore owns a small override-redirect X11 title bar
//! ([`ControlBarWindow`]) with real minimize and close buttons; it tracks the
//! editor geometry on every poll and is destroyed with it.  The egui bar in
//! [`crate::editor_control_bar`] remains as a fallback when X11 is not
//! available.  Reopening the editor from the app restores the same window
//! instead of opening a second one.

use std::ffi::c_void;
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use vst3_host::WindowHandle;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeGCAux, ConfigureWindowAux, ConnectionExt, CreateGCAux, CreateWindowAux,
    EventMask, PropMode, Rectangle, Segment, StackMode, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as WrapperConnectionExt;

use crate::plugin_instances::{SharedPlugin, SharedVst2, SharedVst3};

const EDITOR_IDLE_INTERVAL: Duration = Duration::from_millis(30);
const HYPRLAND_CLASS: &str = "klyntone-plugin-editor";

// EWMH `_NET_WM_STATE` actions.
const NET_WM_STATE_REMOVE: u32 = 0;
const NET_WM_STATE_ADD: u32 = 1;
const NET_WM_STATE_TOGGLE: u32 = 2;

// ICCCM `WM_CHANGE_STATE` modes.
const NORMAL_STATE: u32 = 1;
const ICONIC_STATE: u32 = 3;

// Motif hints (`_MOTIF_WM_HINTS`).
const MWM_HINTS_DECORATIONS: u32 = 1 << 1;
const MWM_DECOR_ALL: u32 = 1 << 0;

// Own title bar: a tiny override-redirect X11 window that follows the editor.
const CONTROL_BAR_WIDTH: u16 = 180;
const CONTROL_BAR_HEIGHT: u16 = 28;
const CONTROL_BAR_BG: u32 = 0x001c_2027;
const CONTROL_BAR_FG: u32 = 0x00e2_e6ec;
const CONTROL_BAR_SEPARATOR: u32 = 0x003b_424c;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ControlBarAction {
    Minimize,
    Close,
}

/// Visible label of each title-bar button.
fn control_bar_label(action: ControlBarAction) -> &'static str {
    match action {
        ControlBarAction::Minimize => "-",
        ControlBarAction::Close => "x",
    }
}

/// Maps a pointer x coordinate inside the title bar to its action.
///
/// The bar is split in two equal halves: left minimizes, right closes.  Clicks
/// outside the window are ignored.
fn control_bar_action_at(x: i16, width: u16) -> Option<ControlBarAction> {
    if x < 0 || x as u32 >= width as u32 {
        return None;
    }
    if (x as u32) < width as u32 / 2 {
        Some(ControlBarAction::Minimize)
    } else {
        Some(ControlBarAction::Close)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowEvent {
    None,
    Close,
    Hide,
    Show,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HiddenChange {
    Hide,
    Show,
    Toggle,
}

/// Actions published through `_NET_WM_ALLOWED_ACTIONS`; both editor window
/// kinds accept resizes from the plugin.
fn allowed_action_names(can_resize: bool) -> &'static [&'static [u8]] {
    const BASE: &[&[u8]] = &[
        b"_NET_WM_ACTION_MOVE",
        b"_NET_WM_ACTION_MINIMIZE",
        b"_NET_WM_ACTION_CLOSE",
    ];
    const RESIZABLE: &[&[u8]] = &[
        b"_NET_WM_ACTION_MOVE",
        b"_NET_WM_ACTION_RESIZE",
        b"_NET_WM_ACTION_MINIMIZE",
        b"_NET_WM_ACTION_CLOSE",
    ];
    if can_resize { RESIZABLE } else { BASE }
}

/// `_MOTIF_WM_HINTS` payload: `flags, functions, decorations, input_mode,
/// status`.  `MWM_DECOR_ALL` requests a border, title bar and the WM's
/// minimize/maximize buttons.
fn motif_wm_hints(decorations: bool) -> [u32; 5] {
    [
        MWM_HINTS_DECORATIONS,
        0,
        if decorations { MWM_DECOR_ALL } else { 0 },
        0,
        0,
    ]
}

fn hidden_change(action: u32) -> Option<HiddenChange> {
    match action {
        NET_WM_STATE_REMOVE => Some(HiddenChange::Show),
        NET_WM_STATE_ADD => Some(HiddenChange::Hide),
        NET_WM_STATE_TOGGLE => Some(HiddenChange::Toggle),
        _ => None,
    }
}

fn hidden_change_for_wm_state(state: u32) -> Option<HiddenChange> {
    match state {
        NORMAL_STATE => Some(HiddenChange::Show),
        ICONIC_STATE => Some(HiddenChange::Hide),
        _ => None,
    }
}

fn hidden_after(current_hidden: bool, change: HiddenChange) -> bool {
    match change {
        HiddenChange::Hide => true,
        HiddenChange::Show => false,
        HiddenChange::Toggle => !current_hidden,
    }
}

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
        let event = match &mut self.kind {
            EditorKind::Vst3(window) => window.poll(),
            EditorKind::Vst2(window) => window.poll(),
        };
        match event {
            WindowEvent::Hide => self.hide(),
            WindowEvent::Show => self.show(),
            WindowEvent::None | WindowEvent::Close => {}
        }
    }

    pub fn is_open(&self) -> bool {
        match &self.kind {
            EditorKind::Vst3(window) => !window.close_requested,
            EditorKind::Vst2(window) => !window.close_requested,
        }
    }

    pub fn is_hidden(&self) -> bool {
        match &self.kind {
            EditorKind::Vst3(window) => window.x11.hidden,
            EditorKind::Vst2(window) => window.x11.hidden,
        }
    }

    /// Restores (maps and raises) an editor minimized from the WM.
    pub fn show(&mut self) {
        match &mut self.kind {
            EditorKind::Vst3(window) => window.x11.show(),
            EditorKind::Vst2(window) => window.x11.show(),
        }
    }

    pub fn hide(&mut self) {
        match &mut self.kind {
            EditorKind::Vst3(window) => window.x11.hide(),
            EditorKind::Vst2(window) => window.x11.hide(),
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

    fn poll(&mut self) -> WindowEvent {
        let event = self.x11.poll_events();
        if event == WindowEvent::Close {
            self.close_requested = true;
            return WindowEvent::None;
        }
        let Ok(mut plugin) = self.shared.plugin.try_lock() else {
            return event;
        };
        // VSTGUI editors (and other IRunLoop users) only paint and process
        // events when the host services their timers/fds.
        plugin.service_run_loop();
        if let Some((width, height)) = plugin.take_editor_resize_request() {
            drop(plugin);
            self.x11.resize(width, height);
        }
        event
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

    fn poll(&mut self) -> WindowEvent {
        let event = self.x11.poll_events();
        if event == WindowEvent::Close {
            self.close_requested = true;
            return WindowEvent::None;
        }
        if self.last_idle.elapsed() < EDITOR_IDLE_INTERVAL {
            return event;
        }
        // Never wait for the audio thread: if the plugin is busy rendering a
        // block, skip this tick and retry on the next poll.  Leaving
        // `last_idle` untouched keeps the editor idle as soon as the callback
        // releases the lock, instead of delaying it by a whole interval.
        let Some(mut plugin) = self.shared.try_lock() else {
            return event;
        };
        self.last_idle = Instant::now();
        if let Err(error) = plugin.editor_idle() {
            tracing::debug!(%error, "VST2 editor idle failed");
            self.close_requested = true;
        }
        event
    }

    fn close(&mut self) {
        let _ = self.shared.lock().close_editor();
        self.x11.destroy();
    }
}

/// Small X11 title bar drawn by Klyntone for one plugin editor.
///
/// Hyprland does not decorate X11 dialogs, so this window provides real
/// minimize/close buttons above the editor.  It is override-redirect: the WM
/// never tiles, reparents or decorates it, and `X11ParentWindow` keeps it
/// stacked above the editor and follows the editor geometry on every poll.
struct ControlBarWindow {
    window: u32,
    gc: u32,
    font: Option<u32>,
}

impl ControlBarWindow {
    fn create(
        connection: &RustConnection,
        root: u32,
        editor: u32,
        x: i16,
        y: i16,
    ) -> Result<Self, String> {
        let window = connection
            .generate_id()
            .map_err(|error| format!("X11 barra id: {error}"))?;
        connection
            .create_window(
                x11rb::COPY_FROM_PARENT as u8,
                window,
                root,
                x,
                y,
                CONTROL_BAR_WIDTH,
                CONTROL_BAR_HEIGHT,
                0,
                WindowClass::INPUT_OUTPUT,
                x11rb::COPY_FROM_PARENT,
                &CreateWindowAux::new()
                    .background_pixel(CONTROL_BAR_BG)
                    .override_redirect(1)
                    .event_mask(
                        EventMask::EXPOSURE | EventMask::BUTTON_PRESS | EventMask::STRUCTURE_NOTIFY,
                    ),
            )
            .map_err(|error| format!("X11 barra create: {error}"))?;

        let wm_transient_for = intern(connection, b"WM_TRANSIENT_FOR")?;
        connection
            .change_property32(
                PropMode::REPLACE,
                window,
                wm_transient_for,
                AtomEnum::WINDOW,
                &[editor],
            )
            .map_err(|error| format!("X11 barra transient: {error}"))?;
        let net_wm_type = intern(connection, b"_NET_WM_WINDOW_TYPE")?;
        let net_wm_type_utility = intern(connection, b"_NET_WM_WINDOW_TYPE_UTILITY")?;
        connection
            .change_property32(
                PropMode::REPLACE,
                window,
                net_wm_type,
                AtomEnum::ATOM,
                &[net_wm_type_utility],
            )
            .map_err(|error| format!("X11 barra tipo: {error}"))?;
        let net_wm_state = intern(connection, b"_NET_WM_STATE")?;
        let skip_taskbar = intern(connection, b"_NET_WM_STATE_SKIP_TASKBAR")?;
        let skip_pager = intern(connection, b"_NET_WM_STATE_SKIP_PAGER")?;
        connection
            .change_property32(
                PropMode::REPLACE,
                window,
                net_wm_state,
                AtomEnum::ATOM,
                &[skip_taskbar, skip_pager],
            )
            .map_err(|error| format!("X11 barra estado: {error}"))?;
        connection
            .change_property8(
                PropMode::REPLACE,
                window,
                AtomEnum::WM_NAME,
                AtomEnum::STRING,
                b"Klyntone - controles del editor",
            )
            .map_err(|error| format!("X11 barra titulo: {error}"))?;

        let font = connection.generate_id().ok().and_then(|font| {
            let cookie = connection.open_font(font, b"fixed").ok()?;
            cookie.check().ok()?;
            Some(font)
        });
        let gc = connection
            .generate_id()
            .map_err(|error| format!("X11 barra gc: {error}"))?;
        let mut gc_aux = CreateGCAux::new()
            .foreground(CONTROL_BAR_FG)
            .background(CONTROL_BAR_BG)
            .line_width(1);
        if let Some(font) = font {
            gc_aux = gc_aux.font(font);
        }
        connection
            .create_gc(gc, window, &gc_aux)
            .map_err(|error| format!("X11 barra gc: {error}"))?;

        let bar = Self { window, gc, font };
        connection
            .map_window(window)
            .map_err(|error| format!("X11 barra map: {error}"))?;
        bar.paint(connection);
        connection
            .flush()
            .map_err(|error| format!("X11 barra flush: {error}"))?;
        Ok(bar)
    }

    /// Repaints the bar background and the "-" / "x" buttons.
    fn paint(&self, connection: &RustConnection) {
        let _ = connection.change_gc(self.gc, &ChangeGCAux::new().foreground(CONTROL_BAR_BG));
        let _ = connection.poly_fill_rectangle(
            self.window,
            self.gc,
            &[Rectangle {
                x: 0,
                y: 0,
                width: CONTROL_BAR_WIDTH,
                height: CONTROL_BAR_HEIGHT,
            }],
        );
        let half = CONTROL_BAR_WIDTH as i16 / 2;
        let _ = connection.change_gc(
            self.gc,
            &ChangeGCAux::new().foreground(CONTROL_BAR_SEPARATOR),
        );
        let _ = connection.poly_fill_rectangle(
            self.window,
            self.gc,
            &[
                Rectangle {
                    x: half,
                    y: 5,
                    width: 1,
                    height: CONTROL_BAR_HEIGHT - 10,
                },
                Rectangle {
                    x: 0,
                    y: CONTROL_BAR_HEIGHT as i16 - 1,
                    width: CONTROL_BAR_WIDTH,
                    height: 1,
                },
            ],
        );
        let _ = connection.change_gc(self.gc, &ChangeGCAux::new().foreground(CONTROL_BAR_FG));
        if let Some(font) = self.font {
            let _ = connection.change_gc(self.gc, &ChangeGCAux::new().font(font));
            let quarter = half / 2;
            let _ = connection.image_text8(
                self.window,
                self.gc,
                quarter - 2,
                18,
                control_bar_label(ControlBarAction::Minimize).as_bytes(),
            );
            let _ = connection.image_text8(
                self.window,
                self.gc,
                half + quarter - 2,
                18,
                control_bar_label(ControlBarAction::Close).as_bytes(),
            );
        } else {
            // Sin fuente del servidor X: dibujar los mismos botones con líneas.
            let quarter = half / 2;
            let _ = connection.poly_fill_rectangle(
                self.window,
                self.gc,
                &[Rectangle {
                    x: quarter - 6,
                    y: 14,
                    width: 12,
                    height: 2,
                }],
            );
            let center = half + quarter;
            let _ = connection.poly_segment(
                self.window,
                self.gc,
                &[
                    Segment {
                        x1: center - 5,
                        y1: 10,
                        x2: center + 5,
                        y2: 20,
                    },
                    Segment {
                        x1: center - 5,
                        y1: 20,
                        x2: center + 5,
                        y2: 10,
                    },
                ],
            );
        }
        let _ = connection.flush();
    }

    /// Places the bar right above the editor and keeps it stacked on top.
    fn update_geometry(
        &self,
        connection: &RustConnection,
        root: u32,
        editor: u32,
        screen_width: u16,
        screen_height: u16,
    ) {
        let Ok(geometry) = connection.get_geometry(editor) else {
            return;
        };
        let Ok(geometry) = geometry.reply() else {
            return;
        };
        if geometry.width == 0 || geometry.height == 0 {
            return;
        }
        let Ok(position) = connection.translate_coordinates(editor, root, 0, 0) else {
            return;
        };
        let Ok(position) = position.reply() else {
            return;
        };
        let x = (position.dst_x as i32)
            .clamp(0, (screen_width as i32 - CONTROL_BAR_WIDTH as i32).max(0));
        let y = (position.dst_y as i32 - CONTROL_BAR_HEIGHT as i32)
            .clamp(0, (screen_height as i32 - CONTROL_BAR_HEIGHT as i32).max(0));
        let _ = connection.configure_window(
            self.window,
            &ConfigureWindowAux::new()
                .x(x)
                .y(y)
                .width(CONTROL_BAR_WIDTH as u32)
                .height(CONTROL_BAR_HEIGHT as u32)
                .stack_mode(StackMode::ABOVE),
        );
        let _ = connection.flush();
    }

    fn show(&self, connection: &RustConnection) {
        let _ = connection.map_window(self.window);
        let _ = connection.configure_window(
            self.window,
            &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
        );
        let _ = connection.flush();
    }

    fn hide(&self, connection: &RustConnection) {
        let _ = connection.unmap_window(self.window);
        let _ = connection.flush();
    }

    fn destroy(&self, connection: &RustConnection) {
        let _ = connection.free_gc(self.gc);
        if let Some(font) = self.font {
            let _ = connection.close_font(font);
        }
        let _ = connection.destroy_window(self.window);
        let _ = connection.flush();
    }
}

/// X11 top-level parent window for a plugin editor.
struct X11ParentWindow {
    connection: RustConnection,
    window: u32,
    root: u32,
    screen_width: u16,
    screen_height: u16,
    control_bar: Option<ControlBarWindow>,
    wm_delete: u32,
    net_wm_state: u32,
    hidden_atom: u32,
    wm_change_state: u32,
    skip_taskbar: u32,
    skip_pager: u32,
    hidden: bool,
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
        let hidden_atom = intern(&connection, b"_NET_WM_STATE_HIDDEN")?;
        let skip_taskbar = intern(&connection, b"_NET_WM_STATE_SKIP_TASKBAR")?;
        let skip_pager = intern(&connection, b"_NET_WM_STATE_SKIP_PAGER")?;
        let net_wm_allowed_actions = intern(&connection, b"_NET_WM_ALLOWED_ACTIONS")?;
        let wm_change_state = intern(&connection, b"WM_CHANGE_STATE")?;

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
        let allowed_actions = allowed_action_names(true)
            .iter()
            .map(|name| intern(&connection, name))
            .collect::<Result<Vec<_>, _>>()?;
        connection
            .change_property32(
                PropMode::REPLACE,
                window,
                net_wm_allowed_actions,
                AtomEnum::ATOM,
                &allowed_actions,
            )
            .map_err(|error| format!("X11 allowed actions: {error}"))?;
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
        let motif_hints = intern(&connection, b"_MOTIF_WM_HINTS")?;
        connection
            .change_property32(
                PropMode::REPLACE,
                window,
                motif_hints,
                motif_hints,
                &motif_wm_hints(true),
            )
            .map_err(|error| format!("X11 motif hints: {error}"))?;
        connection
            .map_window(window)
            .map_err(|error| format!("X11 map: {error}"))?;
        connection
            .flush()
            .map_err(|error| format!("X11 flush: {error}"))?;

        if request_hyprland_float {
            request_hyprland_floating(title.to_string());
        }

        let bar_x = x.clamp(
            0,
            (screen.width_in_pixels as i16 - CONTROL_BAR_WIDTH as i16).max(0),
        );
        let bar_y = (y as i32 - CONTROL_BAR_HEIGHT as i32).max(0) as i16;
        let control_bar =
            match ControlBarWindow::create(&connection, screen.root, window, bar_x, bar_y) {
                Ok(bar) => Some(bar),
                Err(error) => {
                    // The editor works without the bar; the egui fallback remains.
                    tracing::warn!(%error, "no se pudo crear la barra del editor");
                    None
                }
            };

        Ok(Self {
            connection,
            window,
            root: screen.root,
            screen_width: screen.width_in_pixels,
            screen_height: screen.height_in_pixels,
            control_bar,
            wm_delete,
            net_wm_state,
            hidden_atom,
            wm_change_state,
            skip_taskbar,
            skip_pager,
            hidden: false,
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

    fn update_control_bar(&self) {
        if let Some(bar) = &self.control_bar {
            bar.update_geometry(
                &self.connection,
                self.root,
                self.window,
                self.screen_width,
                self.screen_height,
            );
        }
    }

    fn poll_events(&mut self) -> WindowEvent {
        // Follow the editor even when the WM moves it without forwarding a
        // ConfigureNotify we act on.
        self.update_control_bar();
        let bar_window = self.control_bar.as_ref().map(|bar| bar.window);
        let mut target_hidden = self.hidden;
        while let Ok(Some(event)) = self.connection.poll_for_event() {
            match event {
                Event::Expose(expose) if Some(expose.window) == bar_window && expose.count == 0 => {
                    if let Some(bar) = &self.control_bar {
                        bar.paint(&self.connection);
                    }
                }
                Event::ButtonPress(press)
                    if Some(press.event) == bar_window && press.detail == 1 =>
                {
                    match control_bar_action_at(press.event_x, CONTROL_BAR_WIDTH) {
                        Some(ControlBarAction::Minimize) => return WindowEvent::Hide,
                        Some(ControlBarAction::Close) => return WindowEvent::Close,
                        None => {}
                    }
                }
                Event::ClientMessage(message) => {
                    let data = message.data.as_data32();
                    if data[0] == self.wm_delete {
                        return WindowEvent::Close;
                    }
                    if message.type_ == self.net_wm_state {
                        let targets_hidden =
                            data[1] == self.hidden_atom || data[2] == self.hidden_atom;
                        if targets_hidden && let Some(change) = hidden_change(data[0]) {
                            target_hidden = hidden_after(target_hidden, change);
                        }
                    } else if message.type_ == self.wm_change_state
                        && let Some(change) = hidden_change_for_wm_state(data[0])
                    {
                        target_hidden = hidden_after(target_hidden, change);
                    }
                }
                Event::MapNotify(notify) if notify.window == self.window => {
                    target_hidden = false;
                }
                // Covers WMs that iconify by unmapping without a ClientMessage.
                Event::UnmapNotify(notify) if notify.window == self.window => {
                    target_hidden = true;
                }
                _ => {}
            }
        }
        self.update_control_bar();
        if target_hidden == self.hidden {
            WindowEvent::None
        } else if target_hidden {
            WindowEvent::Hide
        } else {
            WindowEvent::Show
        }
    }

    fn set_hidden_state_property(&self, hidden: bool) {
        let mut states = vec![self.skip_taskbar, self.skip_pager];
        if hidden {
            states.push(self.hidden_atom);
        }
        let _ = self.connection.change_property32(
            PropMode::REPLACE,
            self.window,
            self.net_wm_state,
            AtomEnum::ATOM,
            &states,
        );
    }

    fn hide(&mut self) {
        if self.hidden {
            return;
        }
        self.hidden = true;
        self.set_hidden_state_property(true);
        if let Some(bar) = &self.control_bar {
            bar.hide(&self.connection);
        }
        let _ = self.connection.unmap_window(self.window);
        let _ = self.connection.flush();
    }

    fn show(&mut self) {
        if self.hidden {
            self.hidden = false;
            self.set_hidden_state_property(false);
        }
        self.update_control_bar();
        let _ = self.connection.map_window(self.window);
        let _ = self.connection.configure_window(
            self.window,
            &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
        );
        if let Some(bar) = &self.control_bar {
            bar.show(&self.connection);
        }
        let _ = self.connection.flush();
    }

    fn destroy(&self) {
        if let Some(bar) = &self.control_bar {
            bar.destroy(&self.connection);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowed_actions_include_minimize_and_close() {
        for can_resize in [false, true] {
            let actions = allowed_action_names(can_resize);
            assert!(actions.contains(&b"_NET_WM_ACTION_MINIMIZE".as_slice()));
            assert!(actions.contains(&b"_NET_WM_ACTION_CLOSE".as_slice()));
            assert!(actions.contains(&b"_NET_WM_ACTION_MOVE".as_slice()));
            assert_eq!(
                actions.contains(&b"_NET_WM_ACTION_RESIZE".as_slice()),
                can_resize
            );
        }
    }

    #[test]
    fn ewmh_state_action_maps_to_hidden_change() {
        assert_eq!(hidden_change(NET_WM_STATE_REMOVE), Some(HiddenChange::Show));
        assert_eq!(hidden_change(NET_WM_STATE_ADD), Some(HiddenChange::Hide));
        assert_eq!(
            hidden_change(NET_WM_STATE_TOGGLE),
            Some(HiddenChange::Toggle)
        );
        assert_eq!(hidden_change(99), None);
    }

    #[test]
    fn icccm_change_state_maps_to_hidden_change() {
        assert_eq!(
            hidden_change_for_wm_state(ICONIC_STATE),
            Some(HiddenChange::Hide)
        );
        assert_eq!(
            hidden_change_for_wm_state(NORMAL_STATE),
            Some(HiddenChange::Show)
        );
        assert_eq!(hidden_change_for_wm_state(0), None);
    }

    #[test]
    fn control_bar_buttons_have_labels_and_half_width_actions() {
        assert_eq!(control_bar_label(ControlBarAction::Minimize), "-");
        assert_eq!(control_bar_label(ControlBarAction::Close), "x");

        let width = CONTROL_BAR_WIDTH;
        assert_eq!(
            control_bar_action_at(0, width),
            Some(ControlBarAction::Minimize)
        );
        assert_eq!(
            control_bar_action_at(width as i16 / 2 - 1, width),
            Some(ControlBarAction::Minimize)
        );
        // The right half closes, exactly like the WM close button.
        assert_eq!(
            control_bar_action_at(width as i16 / 2, width),
            Some(ControlBarAction::Close)
        );
        assert_eq!(
            control_bar_action_at(width as i16 - 1, width),
            Some(ControlBarAction::Close)
        );
        assert_eq!(control_bar_action_at(-1, width), None);
        assert_eq!(control_bar_action_at(width as i16, width), None);
    }

    #[test]
    fn motif_hints_request_decorations() {
        let hints = motif_wm_hints(true);
        assert_eq!(hints.len(), 5);
        assert_eq!(hints[0], MWM_HINTS_DECORATIONS);
        assert_eq!(hints[2], MWM_DECOR_ALL);
        assert_ne!(hints[2] & MWM_DECOR_ALL, 0);
        assert_eq!(motif_wm_hints(false)[2], 0);
    }

    #[test]
    fn hidden_transition_is_idempotent() {
        assert!(hidden_after(false, HiddenChange::Hide));
        assert!(hidden_after(true, HiddenChange::Hide));
        assert!(!hidden_after(true, HiddenChange::Show));
        assert!(!hidden_after(false, HiddenChange::Show));
        assert!(hidden_after(false, HiddenChange::Toggle));
        assert!(!hidden_after(true, HiddenChange::Toggle));
    }
}
