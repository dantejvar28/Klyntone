//! Entrada MIDI en tiempo real usando WinMM (`winmm.dll`).
//!
//! Es el equivalente Windows de `midi_input` (ALSA) y conserva exactamente su
//! API pública para que `app.rs` no cambie. La enumeración usa
//! [`midiInGetNumDevs`] y [`midiInGetDevCapsW`]; la apertura usa [`midiInOpen`]
//! con `CALLBACK_FUNCTION` y varios búferes preparados con
//! [`midiInPrepareHeader`] + [`midiInAddBuffer`].
//!
//! # Identidad del puerto
//!
//! [`MidiInputPortInfo`] mantiene los campos `client`/`port` del backend ALSA.
//! En WinMM no hay clientes ni puertos: el índice que devuelve
//! `midiInGetDevCapsW` se guarda en `client` y `port` queda en `0`. La dirección
//! estable es entonces `"3:0"` para el cuarto dispositivo de entrada. El
//! índice es estable mientras el dispositivo siga conectado; un dispositivo
//! que se conecta o desconecta puede reordenar los índices posteriores, algo
//! que el contrato de WinMM no permite evitar. [`MidiInputConfig::client_name`]
//! se ignora: WinMM no permite nombrar al cliente.
//!
//! # Tiempo de los eventos
//!
//! [`MidiEvent::frame_time`] está en **microsegundos desde que arrancó el
//! motor**, igual que en ALSA. Se mide con [`Instant`] dentro del callback de
//! WinMM, que corre en un hilo del sistema. WinMM también entrega un timestamp
//! del dispositivo en milisegundos, pero se ignora: no comparte origen con
//! `Instant` y no sería comparable entre dispositivos.
//!
//! # Hilos y parada
//!
//! El callback corre en un hilo propiedad del driver y nunca se bloquea: solo
//! decodifica el mensaje y lo envía por un canal `mpsc` (envío no bloqueante),
//! sin tocar el hilo de audio ni el de la interfaz. A diferencia de ALSA no hay
//! hilo lector propio; [`MidiInputEngine::stop`] (y el `Drop`) hace la parada
//! completa de forma sincrónica: saca el contexto del registro de callbacks,
//! luego `midiInStop`/`midiInReset`/`midiInClose`. Al sacar el contexto antes
//! de cerrar, un callback en vuelo no puede reencolar búferes ni usar memoria
//! liberada.
//!
//! # SysEx
//!
//! WinMM entrega los mensajes largos completos en un único búfer
//! (`MIM_LONGDATA`). Se emiten como [`MidiMessage::Other`] solo si el búfer
//! contiene un SysEx completo (empieza en `0xF0` y termina en `0xF7`); los
//! buffers truncados o con error (`MIM_LONGERROR`) se descartan. Reensamblar
//! fragmentos entre búferes no aporta nada al contrato actual de la aplicación.
//! Los búferes se reencolan desde el propio callback.

#![allow(dead_code)]

use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

pub const DEFAULT_CLIENT_NAME: &str = "Klyntone";

/// `CALLBACK_FUNCTION`: WinMM invoca una función en un hilo del sistema.
const CALLBACK_FUNCTION: u32 = 0x0003_0000;

const MMSYSERR_NOERROR: u32 = 0;
const MMSYSERR_INVALHANDLE: u32 = 5;
const MIDIERR_STILLPLAYING: u32 = 65;

const MM_MIM_OPEN: u32 = 0x03C1;
const MM_MIM_CLOSE: u32 = 0x03C2;
const MM_MIM_DATA: u32 = 0x03C3;
const MM_MIM_LONGDATA: u32 = 0x03C4;
const MM_MIM_LONGERROR: u32 = 0x03C6;

/// Cantidad de búferes de entrada. Más búferes absorben ráfagas de SysEx y de
/// clock sin perder eventos mientras el callback se ejecuta.
const INPUT_BUFFERS: usize = 8;

/// Tamaño de cada búfer de entrada. Cubre cualquier SysEx habitual.
const INPUT_BUFFER_BYTES: usize = 1024;

/// Intentos de `midiInClose` cuando el driver todavía reporta búferes
/// encolados después de un `midiInReset`.
const CLOSE_RETRIES: u32 = 8;
const CLOSE_RETRY_DELAY: Duration = Duration::from_millis(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MidiInputConfig {
    pub port_name: Option<String>,
    pub client_name: String,
}

impl Default for MidiInputConfig {
    fn default() -> Self {
        Self {
            port_name: None,
            client_name: DEFAULT_CLIENT_NAME.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MidiMessage {
    NoteOn {
        channel: u8,
        note: u8,
        velocity: u8,
    },
    NoteOff {
        channel: u8,
        note: u8,
    },
    ControlChange {
        channel: u8,
        controller: u8,
        value: u8,
    },
    PitchBend {
        channel: u8,
        value: u16,
    },
    ProgramChange {
        channel: u8,
        program: u8,
    },
    Clock,
    Start,
    Stop,
    Continue,
    Other(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MidiEvent {
    pub frame_time: u64,
    pub message: MidiMessage,
}

impl MidiEvent {
    pub fn frames_at(&self, sample_rate: u32) -> u64 {
        if sample_rate == 0 {
            return 0;
        }
        self.frame_time.saturating_mul(u64::from(sample_rate)) / 1_000_000
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MidiInputPortInfo {
    pub client: i32,
    pub port: i32,
    pub name: String,
}

impl MidiInputPortInfo {
    pub fn address(&self) -> String {
        format!("{}:{}", self.client, self.port)
    }

    pub fn label(&self) -> String {
        if self.name.is_empty() {
            self.address()
        } else {
            format!("{} {}", self.address(), self.name)
        }
    }
}

/// Enumera los dispositivos de entrada WinMM como direcciones `"índice:0"`.
///
/// WinMM no informa errores de enumeración: si no hay dispositivos devuelve una
/// lista vacía. Un dispositivo cuyas capacidades no se pueden leer se omite.
pub fn list_midi_ports() -> Result<Vec<String>, String> {
    Ok(list_midi_port_infos()?
        .into_iter()
        .map(|info| info.address())
        .collect())
}

/// Enumera los dispositivos de entrada WinMM con su nombre de producto.
pub fn list_midi_port_infos() -> Result<Vec<MidiInputPortInfo>, String> {
    let count = unsafe { midiInGetNumDevs() };
    let mut ports = Vec::with_capacity(count as usize);
    for index in 0..count {
        let mut caps = MidiInCapsW::default();
        let result = unsafe { midiInGetDevCapsW(index as usize, &mut caps, midiin_caps_size()) };
        if result != MMSYSERR_NOERROR {
            continue;
        }
        let name_length = caps
            .sz_pname
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(caps.sz_pname.len());
        let name = String::from_utf16_lossy(&caps.sz_pname[..name_length])
            .trim()
            .to_string();
        ports.push(MidiInputPortInfo {
            client: i32::try_from(index).unwrap_or(i32::MAX),
            port: 0,
            name,
        });
    }
    Ok(ports)
}

/// Arranca la entrada MIDI en `config.port_name` (o en el primer dispositivo).
///
/// Devuelve el motor que posee el dispositivo, un handle de control clonable y
/// el receptor de eventos. El motor debe mantenerse vivo; al dropearse cierra
/// el dispositivo en WinMM.
pub fn start(
    config: MidiInputConfig,
) -> Result<(MidiInputEngine, MidiInputHandle, Receiver<MidiEvent>), String> {
    let ports = list_midi_port_infos()?;
    let target = resolve_port(&ports, config.port_name.as_deref())?.clone();

    let (event_tx, event_rx) = mpsc::channel();
    let shared = Arc::new(SharedState::new(event_tx));
    let device = open_device(&target, &shared)?;

    *lock_or_recover(&shared.current_port) = Some(target);
    *lock_or_recover(&shared.device) = Some(device);
    *lock_or_recover(&shared.last_error) = None;
    shared.running.store(true, Ordering::Release);

    let engine = MidiInputEngine {
        shared: Arc::clone(&shared),
    };
    let handle = MidiInputHandle { shared };
    Ok((engine, handle, event_rx))
}

/// Dueño del dispositivo MIDI abierto. Al dropearse lo cierra.
pub struct MidiInputEngine {
    shared: Arc<SharedState>,
}

impl std::fmt::Debug for MidiInputEngine {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MidiInputEngine")
            .field("running", &self.is_running())
            .finish()
    }
}

impl MidiInputEngine {
    /// Detiene la entrada y cierra el dispositivo.
    pub fn stop(&mut self) {
        shutdown(&self.shared);
    }

    /// Indica si el dispositivo sigue abierto y entregando eventos.
    pub fn is_running(&self) -> bool {
        self.shared.running.load(Ordering::Acquire)
    }
}

impl Drop for MidiInputEngine {
    fn drop(&mut self) {
        shutdown(&self.shared);
    }
}

/// Control clonable sobre un motor en ejecución.
///
/// A diferencia de ALSA, [`Self::stop`] cierra el dispositivo de forma
/// sincrónica en lugar de solo señalizar al hilo lector.
#[derive(Clone)]
pub struct MidiInputHandle {
    shared: Arc<SharedState>,
}

impl std::fmt::Debug for MidiInputHandle {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MidiInputHandle")
            .field("running", &self.is_running())
            .field("current_port", &self.current_port())
            .finish()
    }
}

impl MidiInputHandle {
    /// Detiene la entrada y cierra el dispositivo. Es idempotente.
    pub fn stop(&self) {
        shutdown(&self.shared);
    }

    /// Indica si el dispositivo sigue abierto y entregando eventos.
    pub fn is_running(&self) -> bool {
        self.shared.running.load(Ordering::Acquire)
    }

    /// Dispositivo conectado actualmente, si el motor llegó a abrirlo.
    pub fn current_port(&self) -> Option<MidiInputPortInfo> {
        lock_or_recover(&self.shared.current_port).clone()
    }

    /// Último error fatal del backend, si hubo uno.
    pub fn last_error(&self) -> Option<String> {
        lock_or_recover(&self.shared.last_error).clone()
    }

    /// Cambia de dispositivo de entrada en caliente.
    ///
    /// Acepta la dirección `"3:0"`, el índice `"3"`, el nombre del dispositivo o
    /// su etiqueta completa. Con `None` se elige el primero disponible. Si el
    /// dispositivo pedido ya está abierto no hace nada; si no, cierra el actual
    /// y abre el nuevo. Es sincrónico.
    pub fn set_port(&self, port_name: Option<String>) -> Result<(), String> {
        if !self.is_running() {
            return Err("El motor de entrada MIDI no está en ejecución".to_string());
        }

        let ports = list_midi_port_infos()?;
        let target = resolve_port(&ports, port_name.as_deref())?.clone();
        let device_index = u32::try_from(target.client)
            .map_err(|_| format!("Índice de dispositivo MIDI inválido: {}", target.client))?;

        let mut device = lock_or_recover(&self.shared.device);
        if device
            .as_ref()
            .is_some_and(|open| open.device_index == device_index)
        {
            *lock_or_recover(&self.shared.current_port) = Some(target);
            return Ok(());
        }

        if let Some(previous) = device.take()
            && let Some(error) = close_device(previous)
        {
            record_error(&self.shared.last_error, error);
        }

        match open_device(&target, &self.shared) {
            Ok(open) => {
                *device = Some(open);
                *lock_or_recover(&self.shared.current_port) = Some(target);
                *lock_or_recover(&self.shared.last_error) = None;
                self.shared.running.store(true, Ordering::Release);
                Ok(())
            }
            Err(error) => {
                self.shared.running.store(false, Ordering::Release);
                *lock_or_recover(&self.shared.current_port) = None;
                record_error(&self.shared.last_error, error.clone());
                Err(error)
            }
        }
    }
}

/// Estado compartido entre el motor, el handle y los callbacks de WinMM.
struct SharedState {
    device: Mutex<Option<OpenDevice>>,
    running: AtomicBool,
    current_port: Mutex<Option<MidiInputPortInfo>>,
    last_error: Mutex<Option<String>>,
    event_tx: Mutex<Sender<MidiEvent>>,
    /// Origen de los timestamps de [`MidiEvent::frame_time`].
    started: Instant,
}

impl SharedState {
    fn new(event_tx: Sender<MidiEvent>) -> Self {
        Self {
            device: Mutex::new(None),
            running: AtomicBool::new(false),
            current_port: Mutex::new(None),
            last_error: Mutex::new(None),
            event_tx: Mutex::new(event_tx),
            started: Instant::now(),
        }
    }
}

/// Contexto asociado a un handle de WinMM mientras el dispositivo está abierto.
struct CallbackContext {
    shared: Arc<SharedState>,
    active: AtomicBool,
}

/// Dispositivo abierto y sus búferes. Los `Box` mantienen estables las
/// direcciones que el driver guarda en `lpData`/`lpNext`; `buffers` existe solo
/// para que `lpData` siga apuntando a memoria válida.
#[allow(clippy::vec_box)]
struct OpenDevice {
    handle: HmidiIn,
    device_index: u32,
    headers: Vec<Box<MidiHdr>>,
    buffers: Vec<Box<[u8; INPUT_BUFFER_BYTES]>>,
}

/// Registro global de callbacks, indexado por el handle de WinMM.
///
/// Es global porque `CALLBACK_FUNCTION` no permite pasar un puntero a un
/// contexto con dueño seguro: el puntero podría sobrevivir al cierre. Un `Arc`
/// en este registro se libera recién después de sacarlo y de `midiInClose`; un
/// callback que ya lo había clonado conserva el contexto vivo.
static CALLBACK_REGISTRY: Mutex<Vec<(usize, Arc<CallbackContext>)>> = Mutex::new(Vec::new());

fn register_callback(handle: HmidiIn, context: Arc<CallbackContext>) {
    let mut registry = lock_or_recover(&CALLBACK_REGISTRY);
    registry.retain(|(key, _)| *key != handle as usize);
    registry.push((handle as usize, context));
}

fn unregister_callback(handle: HmidiIn) {
    let mut registry = lock_or_recover(&CALLBACK_REGISTRY);
    if let Some(index) = registry.iter().position(|(key, _)| *key == handle as usize) {
        let (_, context) = registry.remove(index);
        context.active.store(false, Ordering::Release);
    }
}

fn callback_context(handle: HmidiIn) -> Option<Arc<CallbackContext>> {
    let registry = lock_or_recover(&CALLBACK_REGISTRY);
    registry
        .iter()
        .find(|(key, _)| *key == handle as usize)
        .map(|(_, context)| Arc::clone(context))
}

/// Callback de WinMM. Corre en un hilo del sistema y no debe bloquear.
unsafe extern "system" fn midi_callback(
    handle: HmidiIn,
    message: u32,
    _instance: usize,
    param1: usize,
    param2: usize,
) {
    // `param2` es el timestamp del dispositivo en milisegundos; usamos
    // `Instant` para compartir origen con el resto del motor.
    let _ = param2;

    let Some(context) = callback_context(handle) else {
        return;
    };
    if !context.active.load(Ordering::Acquire) {
        return;
    }

    match message {
        MM_MIM_DATA => {
            let packed = param1 as u32;
            let status = (packed & 0x00FF) as u8;
            let data1 = ((packed >> 8) & 0x00FF) as u8;
            let data2 = ((packed >> 16) & 0x00FF) as u8;
            if let Some(message) = decode_short_message(status, data1, data2) {
                emit_event(&context.shared, message);
            }
        }
        MM_MIM_LONGDATA | MM_MIM_LONGERROR => {
            let header = param1 as *mut MidiHdr;
            if header.is_null() {
                return;
            }
            let header = unsafe { &mut *header };

            if message == MM_MIM_LONGDATA {
                let recorded = header.dw_bytes_recorded as usize;
                let capacity = header.dw_buffer_length as usize;
                if recorded > 0 && recorded <= capacity && !header.lp_data.is_null() {
                    let bytes = unsafe { std::slice::from_raw_parts(header.lp_data, recorded) };
                    if bytes.first() == Some(&0xF0) && bytes.last() == Some(&0xF7) {
                        emit_event(&context.shared, MidiMessage::Other(bytes.to_vec()));
                    }
                }
            }

            // El búfer vuelve al driver aunque el mensaje se haya descartado.
            header.dw_bytes_recorded = 0;
            header.dw_flags = 0;
            if context.active.load(Ordering::Acquire) {
                unsafe { midiInAddBuffer(handle, header, midihdr_size()) };
            }
        }
        MM_MIM_CLOSE => {
            // Un cierre que no pedimos nosotros: el dispositivo desapareció.
            context.active.store(false, Ordering::Release);
            context.shared.running.store(false, Ordering::Release);
            record_error(
                &context.shared.last_error,
                "El dispositivo MIDI de entrada se desconectó",
            );
        }
        // MM_MIM_OPEN y mensajes desconocidos no requieren acción.
        _ => {}
    }
}

fn emit_event(shared: &SharedState, message: MidiMessage) {
    let frame_time = u64::try_from(shared.started.elapsed().as_micros()).unwrap_or(u64::MAX);
    let sender = lock_or_recover(&shared.event_tx);
    // El canal es no bloqueante; si la aplicación soltó el receptor se ignora.
    let _ = sender.send(MidiEvent {
        frame_time,
        message,
    });
}

fn decode_short_message(status: u8, data1: u8, data2: u8) -> Option<MidiMessage> {
    let channel = status & 0x0F;
    let data1 = data1 & 0x7F;
    let data2 = data2 & 0x7F;
    match status & 0xF0 {
        0x80 => Some(MidiMessage::NoteOff {
            channel,
            note: data1,
        }),
        0x90 => {
            if data2 == 0 {
                Some(MidiMessage::NoteOff {
                    channel,
                    note: data1,
                })
            } else {
                Some(MidiMessage::NoteOn {
                    channel,
                    note: data1,
                    velocity: data2,
                })
            }
        }
        0xA0 => Some(MidiMessage::Other(vec![status, data1, data2])),
        0xB0 => Some(MidiMessage::ControlChange {
            channel,
            controller: data1,
            value: data2,
        }),
        0xC0 => Some(MidiMessage::ProgramChange {
            channel,
            program: data1,
        }),
        0xD0 => Some(MidiMessage::Other(vec![status, data1])),
        0xE0 => Some(MidiMessage::PitchBend {
            channel,
            value: (u16::from(data2) << 7) | u16::from(data1),
        }),
        _ => decode_system_message(status, data1, data2),
    }
}

fn decode_system_message(status: u8, data1: u8, data2: u8) -> Option<MidiMessage> {
    match status {
        0xF1 => Some(MidiMessage::Other(vec![status, data1])),
        0xF2 => Some(MidiMessage::Other(vec![status, data1, data2])),
        0xF3 => Some(MidiMessage::Other(vec![status, data1])),
        0xF6 => Some(MidiMessage::Other(vec![status])),
        0xF8 => Some(MidiMessage::Clock),
        0xFA => Some(MidiMessage::Start),
        0xFB => Some(MidiMessage::Continue),
        0xFC => Some(MidiMessage::Stop),
        0xFE | 0xFF => Some(MidiMessage::Other(vec![status])),
        // 0xF0/0xF7 llegan como mensajes largos y el resto no tiene contrato.
        _ => None,
    }
}

fn resolve_port<'a>(
    ports: &'a [MidiInputPortInfo],
    requested: Option<&str>,
) -> Result<&'a MidiInputPortInfo, String> {
    let Some(query) = requested.map(str::trim).filter(|query| !query.is_empty()) else {
        return ports.first().ok_or_else(|| {
            "No hay puertos de entrada MIDI disponibles. Conectá un dispositivo MIDI.".to_string()
        });
    };

    if ports.is_empty() {
        return Err(
            "No hay puertos de entrada MIDI disponibles. Conectá un dispositivo MIDI.".to_string(),
        );
    }

    if let Some((client, port)) = parse_address_prefix(query)
        && let Some(found) = ports
            .iter()
            .find(|candidate| candidate.client == client && candidate.port == port)
    {
        return Ok(found);
    }

    // Acepta también el índice solo, que es la forma corta de "índice:0".
    if let Ok(client) = query.parse::<i32>()
        && let Some(found) = ports.iter().find(|candidate| candidate.client == client)
    {
        return Ok(found);
    }

    let query_lower = query.to_lowercase();
    if let Some(found) = ports
        .iter()
        .find(|port| port.name.to_lowercase() == query_lower)
        .or_else(|| {
            ports
                .iter()
                .find(|port| port.name.to_lowercase().contains(&query_lower))
        })
        .or_else(|| {
            ports.iter().find(|port| {
                let label = port.label().to_lowercase();
                label == query_lower || label.contains(&query_lower)
            })
        })
    {
        return Ok(found);
    }

    let available = ports
        .iter()
        .map(|port| port.label())
        .collect::<Vec<_>>()
        .join(", ");
    Err(format!(
        "No se encontró el puerto de entrada MIDI '{query}'. Disponibles: {available}"
    ))
}

fn parse_address_prefix(value: &str) -> Option<(i32, i32)> {
    let mut parts = value.splitn(3, ':');
    let client = parts.next()?.trim().parse::<i32>().ok()?;
    let port = parts.next()?.trim().parse::<i32>().ok()?;
    Some((client, port))
}

fn open_device(port: &MidiInputPortInfo, shared: &Arc<SharedState>) -> Result<OpenDevice, String> {
    let device_index = u32::try_from(port.client)
        .map_err(|_| format!("Índice de dispositivo MIDI inválido: {}", port.client))?;

    let mut handle: HmidiIn = 0;
    let result = unsafe {
        midiInOpen(
            &mut handle,
            device_index,
            open_callback() as usize,
            0,
            CALLBACK_FUNCTION,
        )
    };
    if result != MMSYSERR_NOERROR {
        return Err(format!(
            "No se pudo abrir el dispositivo MIDI '{}' (código {result})",
            port.label()
        ));
    }
    if handle == 0 {
        return Err("WinMM devolvió un handle MIDI inválido".to_string());
    }

    let mut buffers = Vec::with_capacity(INPUT_BUFFERS);
    let mut headers = Vec::with_capacity(INPUT_BUFFERS);
    for _ in 0..INPUT_BUFFERS {
        let mut buffer = Box::new([0u8; INPUT_BUFFER_BYTES]);
        let mut header = Box::new(MidiHdr::zeroed());
        header.lp_data = buffer.as_mut_ptr();
        header.dw_buffer_length = INPUT_BUFFER_BYTES as u32;
        buffers.push(buffer);
        headers.push(header);
    }

    let mut device = OpenDevice {
        handle,
        device_index,
        headers,
        buffers,
    };

    register_callback(
        handle,
        Arc::new(CallbackContext {
            shared: Arc::clone(shared),
            active: AtomicBool::new(true),
        }),
    );

    if let Err(message) = queue_buffers(handle, &mut device.headers) {
        return Err(open_failure(device, message));
    }

    let started = unsafe { midiInStart(handle) };
    if started != MMSYSERR_NOERROR {
        return Err(open_failure(
            device,
            format!("No se pudo iniciar la entrada MIDI (código {started})"),
        ));
    }

    Ok(device)
}

fn queue_buffers(handle: HmidiIn, headers: &mut [Box<MidiHdr>]) -> Result<(), String> {
    let size = midihdr_size();
    for header in headers {
        let prepared = unsafe { midiInPrepareHeader(handle, header.as_mut(), size) };
        if prepared != MMSYSERR_NOERROR {
            return Err(format!(
                "No se pudo preparar un búfer de entrada MIDI (código {prepared})"
            ));
        }
        let added = unsafe { midiInAddBuffer(handle, header.as_mut(), size) };
        if added != MMSYSERR_NOERROR {
            return Err(format!(
                "No se pudo encolar un búfer de entrada MIDI (código {added})"
            ));
        }
    }
    Ok(())
}

/// Cierra un dispositivo a medio abrir y devuelve el mensaje original con el
/// detalle del cierre, si falló.
fn open_failure(device: OpenDevice, message: String) -> String {
    match close_device(device) {
        Some(close_error) => format!("{message}; además falló el cierre: {close_error}"),
        None => message,
    }
}

/// Cierra el dispositivo: saca el callback del registro y hace
/// stop/reset/unprepare/close. Devuelve un error solo si no se pudo cerrar.
fn close_device(mut device: OpenDevice) -> Option<String> {
    unregister_callback(device.handle);
    let handle = device.handle;

    unsafe {
        let _ = midiInStop(handle);
        let _ = midiInReset(handle);
        let size = midihdr_size();
        for header in &mut device.headers {
            let _ = midiInUnprepareHeader(handle, header.as_mut(), size);
        }

        let mut result = midiInClose(handle);
        let mut attempts = 0;
        while result == MIDIERR_STILLPLAYING && attempts < CLOSE_RETRIES {
            let _ = midiInReset(handle);
            thread::sleep(CLOSE_RETRY_DELAY);
            result = midiInClose(handle);
            attempts += 1;
        }

        match result {
            MMSYSERR_NOERROR | MMSYSERR_INVALHANDLE => None,
            code => {
                // El driver todavía puede estar usando los búferes: es más
                // seguro filtrar el dispositivo que liberar memoria en uso.
                std::mem::forget(device);
                Some(format!(
                    "No se pudo cerrar el dispositivo MIDI de entrada (código {code})"
                ))
            }
        }
    }
}

fn shutdown(shared: &SharedState) {
    shared.running.store(false, Ordering::Release);
    let device = lock_or_recover(&shared.device).take();
    if let Some(device) = device
        && let Some(error) = close_device(device)
    {
        record_error(&shared.last_error, error);
    }
    *lock_or_recover(&shared.current_port) = None;
}

fn lock_or_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn record_error(slot: &Mutex<Option<String>>, message: impl Into<String>) {
    *lock_or_recover(slot) = Some(message.into());
}

fn open_callback() -> *const () {
    midi_callback as *const ()
}

const fn midihdr_size() -> u32 {
    size_of::<MidiHdr>() as u32
}

const fn midiin_caps_size() -> u32 {
    size_of::<MidiInCapsW>() as u32
}

type HmidiIn = isize;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct MidiInCapsW {
    w_mid: u16,
    w_pid: u16,
    v_driver_version: u32,
    sz_pname: [u16; 32],
    w_technology: u16,
    w_reserved1: u16,
    dw_support: u32,
}

#[repr(C)]
struct MidiHdr {
    lp_data: *mut u8,
    dw_buffer_length: u32,
    dw_bytes_recorded: u32,
    dw_user: usize,
    dw_flags: u32,
    lp_next: *mut MidiHdr,
    reserved: usize,
    dw_offset: u32,
    dw_reserved: [usize; 8],
}

impl MidiHdr {
    fn zeroed() -> Self {
        // Todos los campos son punteros o enteros: el cero es un valor válido.
        unsafe { std::mem::zeroed() }
    }
}

// Los punteros apuntan a los `Box` que `OpenDevice` mantiene vivos y solo se
// tocan desde el callback de WinMM o con el mutex del dispositivo tomado.
unsafe impl Send for MidiHdr {}

#[link(name = "winmm")]
unsafe extern "system" {
    fn midiInGetNumDevs() -> u32;
    fn midiInGetDevCapsW(device_id: usize, caps: *mut MidiInCapsW, caps_size: u32) -> u32;
    fn midiInOpen(
        handle: *mut HmidiIn,
        device_id: u32,
        callback: usize,
        instance: usize,
        flags: u32,
    ) -> u32;
    fn midiInClose(handle: HmidiIn) -> u32;
    fn midiInPrepareHeader(handle: HmidiIn, header: *mut MidiHdr, header_size: u32) -> u32;
    fn midiInUnprepareHeader(handle: HmidiIn, header: *mut MidiHdr, header_size: u32) -> u32;
    fn midiInAddBuffer(handle: HmidiIn, header: *mut MidiHdr, header_size: u32) -> u32;
    fn midiInStart(handle: HmidiIn) -> u32;
    fn midiInStop(handle: HmidiIn) -> u32;
    fn midiInReset(handle: HmidiIn) -> u32;
}
