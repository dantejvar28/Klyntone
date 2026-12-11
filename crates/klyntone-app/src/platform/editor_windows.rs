//! Windows host for native plugin editor windows (P3).
//!
//! Each editor gets a top-level `WS_OVERLAPPEDWINDOW` owned by Klyntone.  The
//! decorations are the native ones, so minimize/maximize/close work without a
//! custom title bar.  `WM_CLOSE` and `WM_DESTROY` only set a flag: the editor is
//! closed from [`NativeEditor::poll`], on the same UI thread that created it.
//!
//! Win32 windows have thread affinity, so the whole lifecycle (create, attach,
//! pump, destroy) runs on the UI thread.  `open_vst2_async` keeps its signature
//! and channel contract but performs the open inline: yabridge does not exist
//! on this target, so the only caller of the async path (a Wine plugin behind
//! yabridge) can never be selected here.
//!
//! VST3 editors attach through [`vst3_host`] on the shared instance, so the GUI
//! and the audio callback talk to the same plugin state.  `service_run_loop` is
//! still called every poll so the host keeps working if a plugin registers
//! timers.  VST2 editors get `effEditOpen(hwnd)` on the shared instance and
//! `effEditIdle` at 30 ms, always through `try_lock` so the UI never waits for
//! the audio thread.

use std::ffi::c_void;
use std::ptr;
use std::sync::Arc;
use std::sync::Once;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use vst3_host::plugin::WindowHandle;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{COLOR_WINDOW, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GWLP_USERDATA, GetClientRect, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, HMENU,
    HWND_TOP, IDC_ARROW, IsIconic, IsWindow, IsWindowVisible, LoadCursorW, MSG, PM_REMOVE,
    PeekMessageW, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, SW_RESTORE, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WM_CLOSE, WM_DESTROY, WM_NCDESTROY, WM_SIZE,
    WNDCLASSW, WS_OVERLAPPEDWINDOW,
};
use windows::core::PCWSTR;

use crate::plugin_instances::{SharedPlugin, SharedVst2, SharedVst3};

/// Cadence of `effEditIdle` for VST2 editors, matching the X11 host.
const EDITOR_IDLE_INTERVAL: Duration = Duration::from_millis(30);
/// Ignore plugin-initiated resizes right after the host resized the window, so
/// a view that answers a resize with a stale size does not undo it.
const PLUGIN_RESIZE_SETTLE: Duration = Duration::from_millis(750);
/// VST2 editors report their size after `effEditOpen`; this is the fallback.
const VST2_DEFAULT_SIZE: (i32, i32) = (820, 620);
/// VST3 editors normally report a size; this is only a fallback.
const VST3_DEFAULT_SIZE: (i32, i32) = (880, 620);
/// Upper bounds for one `pump` pass; see [`Win32Window::pump`].
const PUMP_MAX_MESSAGES: u32 = 32;
const PUMP_BUDGET: Duration = Duration::from_millis(4);
const WINDOW_CLASS: &str = "KlyntonePluginEditorWindow";

fn valid_size((width, height): (i32, i32)) -> bool {
    width > 0 && height > 0
}

/// Scales a logical size reported by a plugin to physical pixels.
fn scale_for_dpi((width, height): (i32, i32), dpi: u32) -> (i32, i32) {
    let factor = dpi.max(1) as f64 / 96.0;
    (
        ((width as f64) * factor).round() as i32,
        ((height as f64) * factor).round() as i32,
    )
}

/// NUL-terminated UTF-16 copy of `text` for the `*W` APIs.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// State shared with the window procedure.
///
/// The window procedure runs synchronously on the UI thread, so the only
/// cross-call state it needs is a couple of atomics; the box is owned by
/// [`Win32Window`] and freed after `DestroyWindow`.
struct WindowState {
    close_requested: AtomicBool,
    size_pending: AtomicBool,
    width: AtomicI32,
    height: AtomicI32,
}

impl WindowState {
    fn new() -> Self {
        Self {
            close_requested: AtomicBool::new(false),
            size_pending: AtomicBool::new(false),
            width: AtomicI32::new(0),
            height: AtomicI32::new(0),
        }
    }
}

unsafe fn window_state(hwnd: HWND) -> Option<&'static WindowState> {
    let pointer = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const WindowState;
    unsafe { pointer.as_ref() }
}

unsafe extern "system" fn editor_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state = unsafe { window_state(hwnd) };
    match message {
        // Keep the window alive until `poll` detaches the plugin and destroys
        // it; the plugin must still see a valid parent while closing.
        WM_CLOSE => {
            if let Some(state) = state {
                state.close_requested.store(true, Ordering::Relaxed);
            }
            return LRESULT(0);
        }
        // Never `PostQuitMessage`: this thread also runs eframe's event loop.
        WM_DESTROY => {
            if let Some(state) = state {
                state.close_requested.store(true, Ordering::Relaxed);
            }
            return LRESULT(0);
        }
        WM_SIZE => {
            if let Some(state) = state {
                let width = (lparam.0 as u32 & 0xffff) as i32;
                let height = ((lparam.0 as u32 >> 16) & 0xffff) as i32;
                if valid_size((width, height)) {
                    state.width.store(width, Ordering::Relaxed);
                    state.height.store(height, Ordering::Relaxed);
                    state.size_pending.store(true, Ordering::Relaxed);
                }
            }
        }
        WM_NCDESTROY => {
            // The box is freed by `Win32Window::destroy` after `DestroyWindow`
            // returns; stop pointing at it before that.
            unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) };
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// Registers the editor window class once per process.
fn register_window_class() -> Result<HINSTANCE, String> {
    static REGISTER: Once = Once::new();
    let module = unsafe { GetModuleHandleW(PCWSTR::null()) }
        .map_err(|error| format!("Win32 GetModuleHandleW: {error}"))?;
    let instance = HINSTANCE(module.0);
    REGISTER.call_once(move || {
        let class_name = wide(WINDOW_CLASS);
        let class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(editor_window_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: Default::default(),
            hCursor: unsafe { LoadCursorW(HINSTANCE::default(), IDC_ARROW) }.unwrap_or_default(),
            // `COLOR_WINDOW + 1` selects the system window background.
            hbrBackground: HBRUSH((COLOR_WINDOW.0 as isize + 1) as *mut c_void),
            lpszMenuName: PCWSTR::null(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
        };
        // A second registration of the same class fails harmlessly; the class
        // from the first editor is still valid for later windows.
        unsafe { RegisterClassW(&class) };
    });
    Ok(instance)
}

/// Top-level Win32 parent window for one plugin editor.
struct Win32Window {
    hwnd: HWND,
    state: *mut WindowState,
    /// Size last sent to (or accepted by) the plugin view.  Used to avoid
    /// echoing host resizes back to the plugin on every poll.
    last_forwarded: Option<(i32, i32)>,
}

impl Win32Window {
    fn create(title: &str, width: i32, height: i32, cascade: i32) -> Result<Self, String> {
        let instance = register_window_class()?;
        let class_name = wide(WINDOW_CLASS);
        let title = wide(title);
        let width = width.clamp(320, 3840);
        let height = height.clamp(240, 2160);
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class_name.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                width,
                height,
                HWND::default(),
                HMENU::default(),
                instance,
                None,
            )
        }
        .map_err(|error| format!("Win32 CreateWindowExW: {error}"))?;

        let state = Box::into_raw(Box::new(WindowState::new()));
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize) };
        let mut window = Self {
            hwnd,
            state,
            last_forwarded: None,
        };
        // The plugin size can be logical; `GetDpiForWindow` gives the scale the
        // window will actually be shown at.
        let dpi = window.dpi();
        window.set_client_size(scale_for_dpi((width, height), dpi));
        window.center(cascade);
        Ok(window)
    }

    /// Raw `HWND` for `effEditOpen` / `IPlugView::attached`.
    fn raw_handle(&self) -> *mut c_void {
        self.hwnd.0
    }

    fn dpi(&self) -> u32 {
        if self.hwnd.is_invalid() {
            return 96;
        }
        match unsafe { GetDpiForWindow(self.hwnd) } {
            0 => 96,
            dpi => dpi,
        }
    }

    fn is_open(&self) -> bool {
        !self.hwnd.is_invalid() && unsafe { IsWindow(self.hwnd) }.as_bool()
    }

    fn close_requested(&self) -> bool {
        if self.state.is_null() {
            return false;
        }
        unsafe { (&*self.state).close_requested.load(Ordering::Relaxed) }
    }

    /// Size the last `WM_SIZE` reported, unless it is our own echo.
    fn take_size_change(&mut self) -> Option<(i32, i32)> {
        if self.state.is_null() || !self.is_open() {
            return None;
        }
        let state = unsafe { &*self.state };
        if !state.size_pending.swap(false, Ordering::Relaxed) {
            return None;
        }
        let size = (
            state.width.load(Ordering::Relaxed),
            state.height.load(Ordering::Relaxed),
        );
        if !valid_size(size) || self.last_forwarded == Some(size) {
            return None;
        }
        Some(size)
    }

    fn client_size(&self) -> Option<(i32, i32)> {
        if !self.is_open() {
            return None;
        }
        let mut rect = RECT::default();
        unsafe { GetClientRect(self.hwnd, &mut rect) }.ok()?;
        let size = (rect.right - rect.left, rect.bottom - rect.top);
        valid_size(size).then_some(size)
    }

    fn mark_forwarded(&mut self, size: (i32, i32)) {
        self.last_forwarded = Some(size);
    }

    /// Resizes the client area to `size` (physical pixels), keeping the frame.
    fn set_client_size(&mut self, size: (i32, i32)) {
        let (width, height) = size;
        if !valid_size(size) || self.hwnd.is_invalid() {
            return;
        }
        let dpi = self.dpi();
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        let (outer_width, outer_height) = match unsafe {
            AdjustWindowRectExForDpi(
                &mut rect,
                WS_OVERLAPPEDWINDOW,
                false,
                WINDOW_EX_STYLE(0),
                dpi,
            )
        } {
            Ok(()) => (rect.right - rect.left, rect.bottom - rect.top),
            Err(_) => (width, height),
        };
        let _ = unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOP,
                0,
                0,
                outer_width,
                outer_height,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        self.last_forwarded = Some(size);
    }

    fn center(&self, cascade: i32) {
        let mut outer = RECT::default();
        if unsafe { GetWindowRect(self.hwnd, &mut outer) }.is_err() {
            return;
        }
        let width = outer.right - outer.left;
        let height = outer.bottom - outer.top;
        let screen_width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let screen_height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        let offset = cascade.clamp(0, 12) * 24;
        let x = ((screen_width - width) / 2 + offset).max(0);
        let y = ((screen_height - height) / 2 + offset).max(0);
        let _ = unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOP,
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
    }

    /// Bounded message pump for this window only.
    ///
    /// Filtering by `hwnd` keeps eframe's own thread messages untouched.
    /// Messages for the plugin's child windows are still dispatched by the
    /// eframe/winit loop that owns this thread.
    ///
    /// The pass is capped by [`PUMP_MAX_MESSAGES`] and [`PUMP_BUDGET`].  A
    /// plugin editor that repaints continuously (egui/baseview animations
    /// invalidate the window from inside `WM_PAINT`/`WM_TIMER`) would otherwise
    /// keep the queue non-empty forever: this loop runs inside the host's
    /// `ui()`, so the whole UI stopped responding until the window was hidden
    /// or occluded (observed as `AppHangTransient`, cured by Alt+Tab).
    /// Whatever is left is dispatched by the winit loop or the next poll.
    fn pump(&mut self) {
        if self.hwnd.is_invalid() {
            return;
        }
        let deadline = Instant::now() + PUMP_BUDGET;
        let mut message = MSG::default();
        let mut handled = 0;
        while handled < PUMP_MAX_MESSAGES && Instant::now() < deadline {
            if !unsafe { PeekMessageW(&mut message, self.hwnd, 0, 0, PM_REMOVE) }.as_bool() {
                break;
            }
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            handled += 1;
        }
    }

    fn is_hidden(&self) -> bool {
        if !self.is_open() {
            return false;
        }
        // Minimized windows are still "visible" to `IsWindowVisible`; the app
        // uses `is_hidden`/`show` to restore, so treat both as hidden.
        !unsafe { IsWindowVisible(self.hwnd) }.as_bool() || unsafe { IsIconic(self.hwnd) }.as_bool()
    }

    fn show(&self) {
        if self.is_open() {
            // `SW_RESTORE` also un-minimizes.
            let _ = unsafe { ShowWindow(self.hwnd, SW_RESTORE) };
            let _ = unsafe { SetForegroundWindow(self.hwnd) };
        }
    }

    fn hide(&self) {
        if self.is_open() {
            let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        }
    }

    fn destroy(&mut self) {
        if !self.hwnd.is_invalid() {
            let _ = unsafe { DestroyWindow(self.hwnd) };
            self.hwnd = HWND::default();
        }
        if !self.state.is_null() {
            unsafe { drop(Box::from_raw(self.state)) };
            self.state = ptr::null_mut();
        }
    }
}

impl Drop for Win32Window {
    fn drop(&mut self) {
        self.destroy();
    }
}

pub struct NativeEditor {
    kind: Option<EditorKind>,
}

// SAFETY: Win32 windows are bound to the thread that creates them, so a
// `NativeEditor` must stay on the UI thread.  The public API forces the type
// into a `Receiver` (`open_vst2_async`); on Windows that channel is filled and
// drained synchronously on the same thread, so no editor value ever crosses a
// thread boundary.
unsafe impl Send for NativeEditor {}

enum EditorKind {
    Vst3(Vst3Editor),
    Vst2(Vst2Editor),
}

impl NativeEditor {
    /// Kept signature-compatible with the Linux host.
    ///
    /// Win32 windows are bound to the thread that creates them and the editor
    /// child windows must be pumped from that same thread, so the open runs
    /// inline and the result is delivered through the returned channel.
    pub fn open_vst2_async(
        shared: Arc<SharedVst2>,
        title: String,
        _parent_x11: Option<u32>,
        cascade: i32,
        _request_hyprland_float: bool,
    ) -> Receiver<Result<Self, String>> {
        let (sender, receiver) = mpsc::channel();
        let result = Vst2Editor::open(&shared, &title, cascade).map(|editor| Self {
            kind: Some(EditorKind::Vst2(editor)),
        });
        let _ = sender.send(result);
        receiver
    }

    pub fn open(
        plugin: &SharedPlugin,
        title: &str,
        _parent_x11: Option<u32>,
        cascade: i32,
        _request_hyprland_float: bool,
    ) -> Result<Self, String> {
        let kind = match plugin {
            SharedPlugin::Vst3(shared) => {
                EditorKind::Vst3(Vst3Editor::open(shared, title, cascade)?)
            }
            SharedPlugin::Vst2(shared) => {
                EditorKind::Vst2(Vst2Editor::open(shared, title, cascade)?)
            }
            SharedPlugin::Lv2(_) => {
                return Err("LV2 usa el panel genérico de parámetros".to_string());
            }
        };
        Ok(Self { kind: Some(kind) })
    }

    pub fn poll(&mut self) {
        let Some(kind) = self.kind.as_mut() else {
            return;
        };
        let close = match kind {
            EditorKind::Vst3(editor) => editor.poll(),
            EditorKind::Vst2(editor) => editor.poll(),
        };
        if close {
            self.close();
        }
    }

    pub fn is_open(&self) -> bool {
        self.kind.as_ref().is_some_and(|kind| kind.is_open())
    }

    pub fn is_hidden(&self) -> bool {
        self.kind.as_ref().is_some_and(|kind| kind.is_hidden())
    }

    pub fn show(&mut self) {
        if let Some(kind) = self.kind.as_mut() {
            kind.show();
        }
    }

    pub fn hide(&mut self) {
        if let Some(kind) = self.kind.as_mut() {
            kind.hide();
        }
    }

    /// Idempotent: detaches the plugin view (if any), then destroys the window.
    pub fn close(&mut self) {
        if let Some(mut kind) = self.kind.take() {
            kind.close();
        }
    }
}

impl Drop for NativeEditor {
    fn drop(&mut self) {
        self.close();
    }
}

impl EditorKind {
    fn is_open(&self) -> bool {
        match self {
            Self::Vst3(editor) => editor.window.is_open(),
            Self::Vst2(editor) => editor.window.is_open(),
        }
    }

    fn is_hidden(&self) -> bool {
        match self {
            Self::Vst3(editor) => editor.window.is_hidden(),
            Self::Vst2(editor) => editor.window.is_hidden(),
        }
    }

    fn show(&mut self) {
        match self {
            Self::Vst3(editor) => editor.window.show(),
            Self::Vst2(editor) => editor.window.show(),
        }
    }

    fn hide(&mut self) {
        match self {
            Self::Vst3(editor) => editor.window.hide(),
            Self::Vst2(editor) => editor.window.hide(),
        }
    }

    fn close(&mut self) {
        match self {
            Self::Vst3(editor) => {
                let _ = editor.shared.lock().close_editor();
                editor.window.destroy();
            }
            Self::Vst2(editor) => {
                let _ = editor.shared.lock().close_editor();
                editor.window.destroy();
            }
        }
    }
}

struct Vst3Editor {
    shared: Arc<SharedVst3>,
    window: Win32Window,
    /// Plugin resize requests are ignored until this instant after a host
    /// resize; see [`PLUGIN_RESIZE_SETTLE`].
    settle_until: Option<Instant>,
}

impl Vst3Editor {
    fn open(shared: &Arc<SharedVst3>, title: &str, cascade: i32) -> Result<Self, String> {
        let requested = {
            let plugin = shared.lock();
            plugin.get_editor_size().unwrap_or(VST3_DEFAULT_SIZE)
        };
        let mut window = Win32Window::create(title, requested.0, requested.1, cascade)?;
        let handle = window.raw_handle();
        let result = {
            let mut plugin = shared.lock();
            // SAFETY: `handle` is a live top-level window owned by `window`,
            // which outlives the attached view (it is destroyed after
            // `close_editor`).
            unsafe { plugin.open_editor(WindowHandle::from_hwnd(handle)) }
        };
        if let Err(error) = result {
            window.destroy();
            return Err(format!("No se pudo abrir el editor VST3: {error}"));
        }
        // The attached view reports its physical size; prefer it or the editor
        // can start clipped.  Without it, fall back to the DPI-scaled request.
        let attached = shared.lock().attached_editor_size().ok().flatten();
        let size = attached
            .filter(|size| valid_size(*size))
            .unwrap_or_else(|| scale_for_dpi(requested, window.dpi()));
        window.set_client_size(size);
        window.show();
        Ok(Self {
            shared: Arc::clone(shared),
            window,
            settle_until: None,
        })
    }

    /// Returns `true` when the user closed the editor.
    fn poll(&mut self) -> bool {
        self.window.pump();
        if self.window.close_requested() {
            return true;
        }
        let Self {
            shared,
            window,
            settle_until,
        } = self;
        // Never wait for the audio thread; a busy block just delays one poll.
        let Some(mut plugin) = shared.try_lock() else {
            return false;
        };
        plugin.service_run_loop();

        let settling = settle_until.is_some_and(|until| Instant::now() < until);
        if let Some(request) = plugin
            .take_editor_resize_request()
            .filter(|size| valid_size(*size))
            && !settling
            && window.client_size() != Some(request)
        {
            drop(plugin);
            window.set_client_size(request);
            return false;
        }

        if let Some(size) = window.take_size_change() {
            // Only forward when the view accepts host-driven resizes; asking a
            // fixed-size editor would just be refused every frame.
            if plugin.attached_editor_can_resize() == Some(true) {
                match plugin.resize_editor(size.0, size.1) {
                    Ok(accepted) => window.mark_forwarded(accepted),
                    Err(error) => {
                        tracing::debug!(%error, "VST3 editor resize failed");
                        window.mark_forwarded(size);
                    }
                }
            } else {
                window.mark_forwarded(size);
            }
            *settle_until = Some(Instant::now() + PLUGIN_RESIZE_SETTLE);
        }
        false
    }
}

struct Vst2Editor {
    shared: Arc<SharedVst2>,
    window: Win32Window,
    last_idle: Instant,
}

impl Vst2Editor {
    fn open(shared: &Arc<SharedVst2>, title: &str, cascade: i32) -> Result<Self, String> {
        if !shared.has_editor {
            return Err("el plugin VST2 no tiene editor nativo".to_string());
        }
        let mut window =
            Win32Window::create(title, VST2_DEFAULT_SIZE.0, VST2_DEFAULT_SIZE.1, cascade)?;
        let handle = window.raw_handle();
        let reported = {
            let mut plugin = shared.lock();
            if let Err(error) = plugin.open_editor(handle) {
                window.destroy();
                return Err(format!("No se pudo abrir el editor VST2: {error}"));
            }
            plugin.editor_size().filter(|size| valid_size(*size))
        };
        if let Some((width, height)) = reported {
            window.set_client_size((width, height));
        }
        window.show();
        Ok(Self {
            shared: Arc::clone(shared),
            window,
            last_idle: Instant::now(),
        })
    }

    /// Returns `true` when the user closed the editor.
    fn poll(&mut self) -> bool {
        self.window.pump();
        if self.window.close_requested() {
            return true;
        }
        if self.last_idle.elapsed() < EDITOR_IDLE_INTERVAL {
            return false;
        }
        // Never wait for the audio thread: if the plugin is busy rendering a
        // block, skip this tick and retry on the next poll.  Leaving
        // `last_idle` untouched keeps the editor idle as soon as the callback
        // releases the lock, instead of delaying it by a whole interval.
        let Some(mut plugin) = self.shared.try_lock() else {
            return false;
        };
        self.last_idle = Instant::now();
        if let Err(error) = plugin.editor_idle() {
            tracing::debug!(%error, "VST2 editor idle failed");
            return true;
        }
        false
    }
}
