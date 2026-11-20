//! Entrada MIDI en tiempo real usando el secuenciador de ALSA.
//!
//! El motor abre un cliente del secuenciador, crea un puerto de entrada y se
//! suscribe a un puerto fuente (por ejemplo, un teclado USB). La lectura se
//! hace en un hilo propio con [`poll`](alsa::poll) y un timeout, de modo que no
//! hay busy-loop y el hilo puede terminar limpiamente al pedir `stop` o al
//! dropear el [`MidiInputEngine`].
//!
//! # Tiempo de los eventos
//!
//! [`MidiEvent::frame_time`] está expresado en **microsegundos desde que
//! arrancó el hilo de entrada**. Se mide cuando el evento se extrae de la cola
//! del secuenciador, no cuando el dispositivo lo generó: incluye la latencia de
//! la cola de ALSA y la del scheduler, que en la práctica es de pocos
//! milisegundos. Si se necesita ubicar el evento en una línea de tiempo de
//! audio, [`MidiEvent::frames_at`] convierte esos microsegundos a frames para
//! una frecuencia de muestreo dada.
//!
//! # Ejemplo
//!
//! ```ignore
//! use crate::midi_input::{start, MidiInputConfig};
//!
//! let config = MidiInputConfig::default();
//! let (_engine, handle, rx) = start(config).expect("no hay entrada MIDI");
//! for event in rx {
//!     println!("{:?} @ {} us", event.message, event.frame_time);
//! }
//! handle.stop();
//! ```
//!
//! (El ejemplo asume que `midi_input` está declarado como módulo del binario;
//! la integración con `app.rs` puede usar `mod midi_input;`.)

// La API pública está pensada para integrarse desde `app.rs`. Mientras la
// integración esté en curso, parte de ella (parser de bytes, helpers de
// tiempo) puede no tener llamadas todavía; no queremos que `-D warnings`
// convierta esa superficie pública en ruido de `dead_code`.
#![allow(dead_code)]

use std::ffi::CString;
use std::io::ErrorKind;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use alsa::seq::{
    Addr, ClientIter, EvCtrl, EvNote, Event, EventType, PortCap, PortIter, PortSubscribe, PortType,
    Seq,
};
use alsa::{Direction, PollDescriptors};

/// Nombre de cliente ALSA usado cuando [`MidiInputConfig::client_name`] está
/// vacío.
pub const DEFAULT_CLIENT_NAME: &str = "Klyntone";

/// Cada cuánto despierta el hilo lector para revisar comandos y el flag de
/// parada. Los eventos MIDI despiertan el `poll` inmediatamente, así que este
/// valor solo afecta la latencia de `stop` y de un cambio de puerto.
const POLL_TIMEOUT_MS: i32 = 20;

/// Tiempo máximo que [`MidiInputHandle::set_port`] espera la confirmación del
/// hilo lector.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(2);

/// Configuración para arrancar el motor de entrada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MidiInputConfig {
    /// Puerto de entrada al que conectarse.
    ///
    /// Acepta el nombre devuelto por [`list_midi_ports`] (por ejemplo
    /// `"24:0"`), la etiqueta completa `"24:0 Nombre del puerto"` o una parte
    /// del nombre del puerto, sin distinguir mayúsculas y minúsculas. Con
    /// `None` se elige el primer puerto de entrada disponible.
    pub port_name: Option<String>,
    /// Nombre con el que el cliente aparece en ALSA (por ejemplo en
    /// `aconnect`). Si está vacío se usa [`DEFAULT_CLIENT_NAME`].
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

/// Un mensaje MIDI ya decodificado.
///
/// Los canales son 0-based (0..=15), igual que en ALSA. `Other` contiene los
/// bytes MIDI crudos del mensaje, incluido el byte de estado, para los mensajes
/// que no tienen una variante específica (aftertouch, SysEx, song select,
/// active sensing, etc.).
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
    /// Valor de pitch bend sin signo en el rango 0..=16383, con 8192 como
    /// centro.
    PitchBend {
        channel: u8,
        value: u16,
    },
    ProgramChange {
        channel: u8,
        program: u8,
    },
    /// Tick de reloj MIDI (0xF8).
    Clock,
    /// Start (0xFA).
    Start,
    /// Stop (0xFC).
    Stop,
    /// Continue (0xFB).
    Continue,
    /// Mensaje MIDI crudo que no tiene una variante propia.
    Other(Vec<u8>),
}

/// Evento MIDI recibido, con su marca de tiempo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MidiEvent {
    /// Microsegundos transcurridos desde que arrancó el motor de entrada.
    ///
    /// Es el instante en que el evento se extrajo de la cola de ALSA, por lo
    /// que incluye una latencia pequeña y variable. No depende del tempo ni de
    /// la frecuencia de muestreo del proyecto.
    pub frame_time: u64,
    pub message: MidiMessage,
}

impl MidiEvent {
    /// Convierte [`Self::frame_time`] a frames de audio para `sample_rate`.
    ///
    /// Devuelve 0 si `sample_rate` es 0.
    pub fn frames_at(&self, sample_rate: u32) -> u64 {
        if sample_rate == 0 {
            return 0;
        }
        self.frame_time.saturating_mul(u64::from(sample_rate)) / 1_000_000
    }
}

/// Puerto de entrada MIDI detectado en el secuenciador de ALSA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MidiInputPortInfo {
    pub client: i32,
    pub port: i32,
    pub name: String,
}

impl MidiInputPortInfo {
    /// Dirección estable con el formato `cliente:puerto`, por ejemplo `"24:0"`.
    pub fn address(&self) -> String {
        format!("{}:{}", self.client, self.port)
    }

    /// Etiqueta legible: dirección y, si existe, nombre del puerto.
    pub fn label(&self) -> String {
        if self.name.is_empty() {
            self.address()
        } else {
            format!("{} {}", self.address(), self.name)
        }
    }
}

/// Enumera los puertos de entrada MIDI de ALSA como cadenas `"cliente:puerto"`.
///
/// Solo se incluyen puertos a los que se puede suscribir un consumidor
/// (`READ | SUBS_READ`) y se excluyen los puertos internos del sistema. Se
/// devuelve un error si no se puede abrir el secuenciador de ALSA. La lista
/// puede estar vacía si no hay dispositivos conectados.
///
/// Para obtener también el nombre de cada puerto usá
/// [`list_midi_port_infos`].
pub fn list_midi_ports() -> Result<Vec<String>, String> {
    Ok(list_midi_port_infos()?
        .into_iter()
        .map(|info| info.address())
        .collect())
}

/// Enumera los puertos de entrada MIDI con su dirección y su nombre.
///
/// A diferencia de [`list_midi_ports`], esta función conserva la etiqueta
/// completa para poder mostrarla en una interfaz de usuario.
pub fn list_midi_port_infos() -> Result<Vec<MidiInputPortInfo>, String> {
    let seq = open_seq("Klyntone MIDI scan")?;
    let own_client = seq
        .client_id()
        .map_err(|error| format!("No se pudo consultar el cliente ALSA: {error}"))?;
    collect_input_ports(&seq, own_client)
}

/// Arranca el motor de entrada MIDI.
///
/// Devuelve el motor (que hay que mantener vivo y que al dropearse detiene el
/// hilo), un handle de control clonable y el receptor de eventos. Si
/// [`MidiInputConfig::port_name`] es `None` se conecta al primer puerto de
/// entrada disponible. Si no hay puertos, devuelve un error descriptivo.
pub fn start(
    config: MidiInputConfig,
) -> Result<(MidiInputEngine, MidiInputHandle, Receiver<MidiEvent>), String> {
    let seq = open_seq(&config.client_name)?;

    let port_name = format!("{} input", normalized_client_name(&config.client_name));
    let port_name = c_string(&port_name)?;
    let input_port = seq
        .create_simple_port(
            &port_name,
            PortCap::WRITE | PortCap::SUBS_WRITE,
            PortType::MIDI_GENERIC | PortType::APPLICATION,
        )
        .map_err(|error| format!("No se pudo crear el puerto de entrada MIDI: {error}"))?;

    let current_port = Arc::new(Mutex::new(None));
    reconnect(&seq, input_port, config.port_name.as_deref(), &current_port)?;

    let (event_tx, event_rx) = mpsc::channel();
    let (command_tx, command_rx) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let running = Arc::new(AtomicBool::new(true));
    let last_error = Arc::new(Mutex::new(None));

    let worker_stop = Arc::clone(&stop);
    let worker_running = Arc::clone(&running);
    let worker_current_port = Arc::clone(&current_port);
    let worker_last_error = Arc::clone(&last_error);

    let join = thread::Builder::new()
        .name("klyntone-midi".to_string())
        .spawn(move || {
            run_worker(WorkerContext {
                seq,
                input_port,
                event_tx,
                command_rx,
                stop: worker_stop,
                running: worker_running,
                current_port: worker_current_port,
                last_error: worker_last_error,
            });
        })
        .map_err(|error| format!("No se pudo crear el hilo de entrada MIDI: {error}"))?;

    let handle = MidiInputHandle {
        stop: Arc::clone(&stop),
        running: Arc::clone(&running),
        command_tx,
        current_port,
        last_error,
    };
    let engine = MidiInputEngine {
        stop,
        running: Arc::clone(&handle.running),
        command_tx: handle.command_tx.clone(),
        join: Some(join),
    };

    Ok((engine, handle, event_rx))
}

/// Dueño del hilo de entrada MIDI. Al dropearse detiene y espera al hilo.
#[derive(Debug)]
pub struct MidiInputEngine {
    stop: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    command_tx: Sender<Command>,
    join: Option<JoinHandle<()>>,
}

impl MidiInputEngine {
    /// Pide al hilo que termine y espera a que lo haga.
    pub fn stop(&mut self) {
        self.shutdown();
    }

    /// Indica si el hilo de lectura sigue activo.
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Release);
        // El envío despierta al hilo si está esperando; si ya terminó, el
        // error es esperable y se ignora.
        let _ = self.command_tx.send(Command::Stop);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for MidiInputEngine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Control clonable sobre un motor en ejecución.
///
/// Se puede clonar y guardar en la aplicación. [`Self::stop`] es asincrónico:
/// el hilo termina en el siguiente timeout de `poll` (como máximo unos 20 ms);
/// el join se hace al dropear el [`MidiInputEngine`].
#[derive(Debug, Clone)]
pub struct MidiInputHandle {
    stop: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    command_tx: Sender<Command>,
    current_port: Arc<Mutex<Option<MidiInputPortInfo>>>,
    last_error: Arc<Mutex<Option<String>>>,
}

impl MidiInputHandle {
    /// Pide al hilo que termine. Es idempotente.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.command_tx.send(Command::Stop);
    }

    /// Indica si el hilo de lectura sigue activo.
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    /// Puerto actualmente conectado, si el motor llegó a conectarse.
    pub fn current_port(&self) -> Option<MidiInputPortInfo> {
        lock_or_recover(&self.current_port).clone()
    }

    /// Último error fatal del hilo de lectura, si hubo uno.
    pub fn last_error(&self) -> Option<String> {
        lock_or_recover(&self.last_error).clone()
    }

    /// Cambia el puerto de entrada en caliente.
    ///
    /// `port_name` acepta el mismo formato que [`MidiInputConfig::port_name`].
    /// Con `None` se vuelve a elegir el primer puerto disponible. La operación
    /// es sincrónica: espera la confirmación del hilo lector y devuelve error
    /// si el puerto no existe, si ALSA rechaza la conexión o si el motor ya
    /// terminó.
    pub fn set_port(&self, port_name: Option<String>) -> Result<(), String> {
        if !self.is_running() {
            return Err("El motor de entrada MIDI no está en ejecución".to_string());
        }
        let (reply_tx, reply_rx) = mpsc::sync_channel(0);
        self.command_tx
            .send(Command::SetPort {
                port_name,
                reply: reply_tx,
            })
            .map_err(|_| "El hilo de entrada MIDI ya terminó".to_string())?;
        match reply_rx.recv_timeout(COMMAND_TIMEOUT) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => {
                Err("El hilo de entrada MIDI no respondió al cambio de puerto".to_string())
            }
            Err(RecvTimeoutError::Disconnected) => {
                Err("El hilo de entrada MIDI terminó durante el cambio de puerto".to_string())
            }
        }
    }
}

/// Parser incremental de bytes MIDI, con soporte de running status.
///
/// Acepta el flujo byte a byte tal como sale de un puerto serie MIDI. Los
/// mensajes de tiempo real (clock, start, stop, continue) pueden aparecer en
/// medio de otro mensaje y no interrumpen el running status. Los mensajes de
/// sistema común (song position, song select, etc.) sí lo cancelan, como
/// corresponde al protocolo MIDI.
///
/// `NoteOn` con velocity 0 se normaliza a `NoteOff`, que es la convención
/// habitual de los teclados MIDI.
#[derive(Debug, Clone, Default)]
pub struct MidiParser {
    running_status: Option<u8>,
    pending_status: Option<u8>,
    data: [u8; 2],
    data_len: usize,
    sysex: Option<Vec<u8>>,
}

impl MidiParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Procesa un byte y devuelve un mensaje si se completó.
    ///
    /// Los bytes inválidos o incompletos se descartan sin generar error.
    pub fn push(&mut self, byte: u8) -> Option<MidiMessage> {
        if byte >= 0xF8 {
            // Los mensajes de tiempo real son independientes del estado y
            // pueden intercalarse en cualquier momento.
            return realtime_message(byte);
        }

        if self.sysex.is_some() {
            match byte {
                0xF7 => {
                    if let Some(mut bytes) = self.sysex.take() {
                        bytes.push(0xF7);
                        return Some(MidiMessage::Other(bytes));
                    }
                    return None;
                }
                0xF0 => {
                    // SysEx sin terminar: se descarta y empieza el nuevo.
                    self.sysex = Some(vec![byte]);
                    return None;
                }
                value if value & 0x80 != 0 => {
                    // Otra clase de mensaje aborta el SysEx incompleto.
                    self.sysex = None;
                }
                value => {
                    if let Some(bytes) = self.sysex.as_mut() {
                        bytes.push(value);
                    }
                    return None;
                }
            }
        }

        if byte & 0x80 == 0 {
            return self.push_data(byte);
        }

        match byte {
            0xF0 => {
                self.running_status = None;
                self.pending_status = None;
                self.data_len = 0;
                self.sysex = Some(vec![byte]);
                None
            }
            0xF7 => None,
            0xF1..=0xF3 => {
                self.running_status = None;
                self.pending_status = Some(byte);
                self.data_len = 0;
                None
            }
            0xF4 | 0xF5 => {
                self.running_status = None;
                self.pending_status = None;
                self.data_len = 0;
                None
            }
            0xF6 => {
                self.running_status = None;
                self.pending_status = None;
                self.data_len = 0;
                Some(MidiMessage::Other(vec![0xF6]))
            }
            _ => {
                // 0x80..=0xEF: mensaje de canal. Queda como running status.
                self.running_status = Some(byte);
                self.pending_status = Some(byte);
                self.data_len = 0;
                None
            }
        }
    }

    /// Procesa varios bytes y devuelve los mensajes completados.
    pub fn push_bytes(&mut self, bytes: &[u8]) -> Vec<MidiMessage> {
        bytes.iter().filter_map(|byte| self.push(*byte)).collect()
    }

    fn push_data(&mut self, byte: u8) -> Option<MidiMessage> {
        let status = self.pending_status.or(self.running_status)?;
        self.pending_status = Some(status);

        if self.data_len >= self.data.len() {
            self.data_len = 0;
        }
        self.data[self.data_len] = byte;
        self.data_len += 1;

        let needed = expected_data_len(status);
        if self.data_len < needed {
            return None;
        }

        let message = build_message(status, &self.data[..needed]);
        self.data_len = 0;
        self.pending_status = None;
        message
    }
}

/// Atajo para parsear un buffer MIDI completo con un [`MidiParser`] nuevo.
pub fn parse_midi_bytes(bytes: &[u8]) -> Vec<MidiMessage> {
    MidiParser::new().push_bytes(bytes)
}

#[derive(Debug)]
enum Command {
    Stop,
    SetPort {
        port_name: Option<String>,
        reply: SyncSender<Result<(), String>>,
    },
}

struct WorkerContext {
    seq: Seq,
    input_port: i32,
    event_tx: Sender<MidiEvent>,
    command_rx: Receiver<Command>,
    stop: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    current_port: Arc<Mutex<Option<MidiInputPortInfo>>>,
    last_error: Arc<Mutex<Option<String>>>,
}

fn run_worker(context: WorkerContext) {
    let WorkerContext {
        seq,
        input_port,
        event_tx,
        command_rx,
        stop,
        running,
        current_port,
        last_error,
    } = context;

    let started = Instant::now();
    let mut input = seq.input();
    let mut poll_fds = match (&seq, Some(Direction::Capture)).get() {
        Ok(fds) if !fds.is_empty() => fds,
        Ok(_) => {
            record_error(
                &last_error,
                "ALSA no devolvió descriptores para el puerto de entrada",
            );
            running.store(false, Ordering::Release);
            return;
        }
        Err(error) => {
            record_error(
                &last_error,
                format!("No se pudo preparar el poll de entrada MIDI: {error}"),
            );
            running.store(false, Ordering::Release);
            return;
        }
    };

    loop {
        if stop.load(Ordering::Acquire) {
            break;
        }

        // Los comandos se atienden entre lecturas. Como máximo se demora un
        // timeout de poll.
        loop {
            match command_rx.try_recv() {
                Ok(Command::Stop) => {
                    stop.store(true, Ordering::Release);
                    break;
                }
                Ok(Command::SetPort { port_name, reply }) => {
                    let result = reconnect(&seq, input_port, port_name.as_deref(), &current_port);
                    let _ = reply.send(result);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    stop.store(true, Ordering::Release);
                    break;
                }
            }
        }
        if stop.load(Ordering::Acquire) {
            break;
        }

        match alsa::poll::poll(&mut poll_fds, POLL_TIMEOUT_MS) {
            Ok(_) => {}
            Err(error) if is_interrupted(&error) => continue,
            Err(error) => {
                record_error(
                    &last_error,
                    format!("Falló el poll de entrada MIDI: {error}"),
                );
                break;
            }
        }

        let pending = match input.event_input_pending(true) {
            Ok(pending) => pending,
            Err(error) => {
                record_error(
                    &last_error,
                    format!("No se pudo consultar la cola de entrada MIDI: {error}"),
                );
                break;
            }
        };

        let mut receiver_alive = true;
        let mut input_failed = false;
        for _ in 0..pending {
            let event = match input.event_input() {
                Ok(event) => event,
                Err(error) if is_would_block(&error) => break,
                Err(error) => {
                    record_error(
                        &last_error,
                        format!("No se pudo leer un evento MIDI: {error}"),
                    );
                    input_failed = true;
                    break;
                }
            };
            let Some(message) = message_from_alsa_event(&event) else {
                continue;
            };
            let frame_time = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
            if event_tx
                .send(MidiEvent {
                    frame_time,
                    message,
                })
                .is_err()
            {
                // La aplicación soltó el receptor: no tiene sentido seguir.
                stop.store(true, Ordering::Release);
                receiver_alive = false;
                break;
            }
        }
        if !receiver_alive || input_failed {
            break;
        }
    }

    // La subscripción la destruye ALSA al cerrar el Seq, que se dropea acá.
    running.store(false, Ordering::Release);
}

/// Reconecta el puerto de entrada a `requested` (o al primero disponible).
fn reconnect(
    seq: &Seq,
    own_port: i32,
    requested: Option<&str>,
    current_port: &Mutex<Option<MidiInputPortInfo>>,
) -> Result<(), String> {
    let own_client = seq
        .client_id()
        .map_err(|error| format!("No se pudo consultar el cliente ALSA: {error}"))?;
    let ports = collect_input_ports(seq, own_client)?;
    if ports.is_empty() {
        return Err(
            "No hay puertos de entrada MIDI disponibles. Conectá un dispositivo y \
             revisá la salida de `aconnect -i`."
                .to_string(),
        );
    }

    let target = resolve_port(&ports, requested)?.clone();
    let previous = lock_or_recover(current_port).clone();
    if previous
        .as_ref()
        .is_some_and(|port| port.client == target.client && port.port == target.port)
    {
        return Ok(());
    }

    subscribe_input(seq, target.addr(), own_client, own_port)?;

    if let Some(previous) = previous {
        // Si el puerto anterior desapareció, ALSA puede rechazar el
        // unsubscribe; es inofensivo.
        let _ = seq.unsubscribe_port(
            previous.addr(),
            Addr {
                client: own_client,
                port: own_port,
            },
        );
    }

    *lock_or_recover(current_port) = Some(target);
    Ok(())
}

fn subscribe_input(seq: &Seq, source: Addr, own_client: i32, own_port: i32) -> Result<(), String> {
    let subscription = PortSubscribe::empty()
        .map_err(|error| format!("No se pudo preparar la subscripción MIDI: {error}"))?;
    subscription.set_sender(source);
    subscription.set_dest(Addr {
        client: own_client,
        port: own_port,
    });
    seq.subscribe_port(&subscription).map_err(|error| {
        format!(
            "No se pudo conectar al puerto MIDI {}:{}: {error}",
            source.client, source.port
        )
    })
}

fn open_seq(client_name: &str) -> Result<Seq, String> {
    let name = c_string(normalized_client_name(client_name))?;
    let seq = Seq::open(None, Some(Direction::Capture), true)
        .map_err(|error| format!("No se pudo abrir el secuenciador ALSA: {error}"))?;
    seq.set_client_name(&name)
        .map_err(|error| format!("No se pudo configurar el cliente ALSA: {error}"))?;
    Ok(seq)
}

fn normalized_client_name(client_name: &str) -> &str {
    let trimmed = client_name.trim();
    if trimmed.is_empty() {
        DEFAULT_CLIENT_NAME
    } else {
        trimmed
    }
}

fn c_string(value: &str) -> Result<CString, String> {
    CString::new(value).map_err(|_| "El nombre del cliente MIDI contiene un byte NUL".to_string())
}

fn collect_input_ports(seq: &Seq, exclude_client: i32) -> Result<Vec<MidiInputPortInfo>, String> {
    let mut ports = Vec::new();
    for client in ClientIter::new(seq) {
        let client_id = client.get_client();
        // El cliente 0 es el sistema (timer/announce) y nunca es una fuente
        // MIDI útil. El cliente propio tampoco puede ser su propia fuente.
        if client_id == 0 || client_id == exclude_client {
            continue;
        }
        for port in PortIter::new(seq, client_id) {
            let caps = port.get_capability();
            if !caps.contains(PortCap::READ)
                || !caps.contains(PortCap::SUBS_READ)
                || caps.contains(PortCap::NO_EXPORT)
            {
                continue;
            }
            ports.push(MidiInputPortInfo {
                client: port.get_client(),
                port: port.get_port(),
                name: port.get_name().unwrap_or("").trim().to_string(),
            });
        }
    }
    ports.sort_by_key(|port| (port.client, port.port));
    ports.dedup();
    Ok(ports)
}

fn resolve_port<'a>(
    ports: &'a [MidiInputPortInfo],
    requested: Option<&str>,
) -> Result<&'a MidiInputPortInfo, String> {
    let Some(query) = requested.map(str::trim).filter(|query| !query.is_empty()) else {
        return ports
            .first()
            .ok_or_else(|| "No hay puertos de entrada MIDI disponibles".to_string());
    };

    if let Some((client, port)) = parse_address_prefix(query)
        && let Some(found) = ports
            .iter()
            .find(|candidate| candidate.client == client && candidate.port == port)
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

impl MidiInputPortInfo {
    fn addr(&self) -> Addr {
        Addr {
            client: self.client,
            port: self.port,
        }
    }
}

fn realtime_message(byte: u8) -> Option<MidiMessage> {
    match byte {
        0xF8 => Some(MidiMessage::Clock),
        0xFA => Some(MidiMessage::Start),
        0xFB => Some(MidiMessage::Continue),
        0xFC => Some(MidiMessage::Stop),
        // Active sensing (0xFE) y reset (0xFF) no tienen variante propia.
        0xFE | 0xFF => Some(MidiMessage::Other(vec![byte])),
        _ => None,
    }
}

fn expected_data_len(status: u8) -> usize {
    match status {
        0xF1 | 0xF3 => 1,
        0xF2 => 2,
        _ => match status & 0xF0 {
            0xC0 | 0xD0 => 1,
            _ => 2,
        },
    }
}

fn build_message(status: u8, data: &[u8]) -> Option<MidiMessage> {
    let channel = status & 0x0F;
    match status & 0xF0 {
        0x80 | 0x90 => {
            let note = *data.first()?;
            let velocity = *data.get(1)?;
            if status & 0xF0 == 0x80 || velocity == 0 {
                Some(MidiMessage::NoteOff { channel, note })
            } else {
                Some(MidiMessage::NoteOn {
                    channel,
                    note,
                    velocity,
                })
            }
        }
        0xA0 => Some(MidiMessage::Other(vec![
            status,
            *data.first()?,
            *data.get(1)?,
        ])),
        0xB0 => Some(MidiMessage::ControlChange {
            channel,
            controller: *data.first()?,
            value: *data.get(1)?,
        }),
        0xC0 => Some(MidiMessage::ProgramChange {
            channel,
            program: *data.first()?,
        }),
        0xD0 => Some(MidiMessage::Other(vec![status, *data.first()?])),
        0xE0 => {
            let lsb = u16::from(*data.first()?);
            let msb = u16::from(*data.get(1)?);
            Some(MidiMessage::PitchBend {
                channel,
                value: (msb << 7) | lsb,
            })
        }
        _ => match status {
            0xF1 => Some(MidiMessage::Other(vec![status, *data.first()?])),
            0xF2 => Some(MidiMessage::Other(vec![
                status,
                *data.first()?,
                *data.get(1)?,
            ])),
            0xF3 => Some(MidiMessage::Other(vec![status, *data.first()?])),
            _ => None,
        },
    }
}

fn message_from_alsa_event(event: &Event<'_>) -> Option<MidiMessage> {
    match event.get_type() {
        EventType::Noteon | EventType::Note => {
            let note = event.get_data::<EvNote>()?;
            let channel = note.channel & 0x0F;
            let key = note.note & 0x7F;
            let velocity = note.velocity & 0x7F;
            if velocity == 0 {
                Some(MidiMessage::NoteOff { channel, note: key })
            } else {
                Some(MidiMessage::NoteOn {
                    channel,
                    note: key,
                    velocity,
                })
            }
        }
        EventType::Noteoff => {
            let note = event.get_data::<EvNote>()?;
            Some(MidiMessage::NoteOff {
                channel: note.channel & 0x0F,
                note: note.note & 0x7F,
            })
        }
        EventType::Keypress => {
            let note = event.get_data::<EvNote>()?;
            Some(MidiMessage::Other(vec![
                0xA0 | (note.channel & 0x0F),
                note.note & 0x7F,
                note.velocity & 0x7F,
            ]))
        }
        EventType::Controller => {
            let control = event.get_data::<EvCtrl>()?;
            let controller = u8::try_from(control.param).ok()?;
            if controller > 127 {
                return None;
            }
            Some(MidiMessage::ControlChange {
                channel: control.channel & 0x0F,
                controller,
                value: control.value.clamp(0, 127) as u8,
            })
        }
        EventType::Pgmchange => {
            let change = event.get_data::<EvCtrl>()?;
            Some(MidiMessage::ProgramChange {
                channel: change.channel & 0x0F,
                program: change.value.clamp(0, 127) as u8,
            })
        }
        EventType::Pitchbend => {
            let bend = event.get_data::<EvCtrl>()?;
            // ALSA usa -8192..=8191; MIDI usa 0..=16383 con centro en 8192.
            let value = bend.value.clamp(-8192, 8191) + 8192;
            Some(MidiMessage::PitchBend {
                channel: bend.channel & 0x0F,
                value: value as u16,
            })
        }
        EventType::Chanpress => {
            let pressure = event.get_data::<EvCtrl>()?;
            Some(MidiMessage::Other(vec![
                0xD0 | (pressure.channel & 0x0F),
                pressure.value.clamp(0, 127) as u8,
            ]))
        }
        EventType::Clock => Some(MidiMessage::Clock),
        EventType::Start => Some(MidiMessage::Start),
        EventType::Stop => Some(MidiMessage::Stop),
        EventType::Continue => Some(MidiMessage::Continue),
        EventType::Sysex => {
            let data = event.get_ext()?;
            if data.is_empty() {
                return None;
            }
            let mut bytes = Vec::with_capacity(data.len() + 2);
            if data.first().copied() != Some(0xF0) {
                bytes.push(0xF0);
            }
            bytes.extend_from_slice(data);
            if bytes.last().copied() != Some(0xF7) {
                bytes.push(0xF7);
            }
            Some(MidiMessage::Other(bytes))
        }
        EventType::Songpos => {
            let position = event.get_data::<EvCtrl>()?;
            let value = position.value.clamp(0, 16383) as u16;
            Some(MidiMessage::Other(vec![
                0xF2,
                (value & 0x7F) as u8,
                (value >> 7) as u8,
            ]))
        }
        EventType::Songsel => {
            let select = event.get_data::<EvCtrl>()?;
            Some(MidiMessage::Other(vec![
                0xF3,
                select.value.clamp(0, 127) as u8,
            ]))
        }
        EventType::Qframe => {
            let frame = event.get_data::<EvCtrl>()?;
            Some(MidiMessage::Other(vec![
                0xF1,
                frame.value.clamp(0, 127) as u8,
            ]))
        }
        EventType::TuneRequest => Some(MidiMessage::Other(vec![0xF6])),
        EventType::Sensing => Some(MidiMessage::Other(vec![0xFE])),
        EventType::Reset => Some(MidiMessage::Other(vec![0xFF])),
        _ => None,
    }
}

fn is_would_block(error: &alsa::Error) -> bool {
    std::io::Error::from_raw_os_error(error.errno()).kind() == ErrorKind::WouldBlock
}

fn is_interrupted(error: &alsa::Error) -> bool {
    std::io::Error::from_raw_os_error(error.errno()).kind() == ErrorKind::Interrupted
}

fn lock_or_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn record_error(slot: &Mutex<Option<String>>, message: impl Into<String>) {
    *lock_or_recover(slot) = Some(message.into());
}

#[cfg(test)]
mod tests {
    use super::*;
    use alsa::seq::{EvQueueControl, Event, EventType};

    fn note_on(channel: u8, note: u8, velocity: u8) -> MidiMessage {
        MidiMessage::NoteOn {
            channel,
            note,
            velocity,
        }
    }

    #[test]
    fn parses_note_on_and_off() {
        let mut parser = MidiParser::new();
        assert_eq!(parser.push(0x90), None);
        assert_eq!(parser.push(60), None);
        assert_eq!(parser.push(100), Some(note_on(0, 60, 100)));

        assert_eq!(parser.push(0x80), None);
        assert_eq!(parser.push(60), None);
        assert_eq!(
            parser.push(0),
            Some(MidiMessage::NoteOff {
                channel: 0,
                note: 60
            })
        );
    }

    #[test]
    fn note_on_with_zero_velocity_is_note_off() {
        let messages = parse_midi_bytes(&[0x95, 64, 0]);
        assert_eq!(
            messages,
            vec![MidiMessage::NoteOff {
                channel: 5,
                note: 64
            }]
        );
    }

    #[test]
    fn running_status_reuses_last_channel_message() {
        let mut parser = MidiParser::new();
        let messages = parser.push_bytes(&[0x90, 60, 100, 62, 101, 64, 0]);
        assert_eq!(
            messages,
            vec![
                note_on(0, 60, 100),
                note_on(0, 62, 101),
                MidiMessage::NoteOff {
                    channel: 0,
                    note: 64
                },
            ]
        );
    }

    #[test]
    fn parses_control_change_and_program_change() {
        let messages = parse_midi_bytes(&[
            0xB3, 7, 127, // CC volumen, canal 3
            0xC3, 42, // programa 42, canal 3
        ]);
        assert_eq!(
            messages,
            vec![
                MidiMessage::ControlChange {
                    channel: 3,
                    controller: 7,
                    value: 127
                },
                MidiMessage::ProgramChange {
                    channel: 3,
                    program: 42
                },
            ]
        );
    }

    #[test]
    fn program_change_has_one_data_byte_for_running_status() {
        let messages = parse_midi_bytes(&[0xC0, 1, 2, 3]);
        assert_eq!(
            messages,
            vec![
                MidiMessage::ProgramChange {
                    channel: 0,
                    program: 1
                },
                MidiMessage::ProgramChange {
                    channel: 0,
                    program: 2
                },
                MidiMessage::ProgramChange {
                    channel: 0,
                    program: 3
                },
            ]
        );
    }

    #[test]
    fn parses_pitch_bend_14_bits() {
        let messages = parse_midi_bytes(&[0xE2, 0x00, 0x40, 0x7F, 0x7F]);
        assert_eq!(
            messages,
            vec![
                MidiMessage::PitchBend {
                    channel: 2,
                    value: 8192
                },
                MidiMessage::PitchBend {
                    channel: 2,
                    value: 16383
                },
            ]
        );
    }

    #[test]
    fn realtime_messages_do_not_break_running_status() {
        let messages = parse_midi_bytes(&[
            0x90, 60, 100,  // Note on
            0xF8, // Clock intercalado
            62, 101, // Note on por running status
            0xFA, 0xFB, 0xFC, // Start, Continue, Stop
        ]);
        assert_eq!(
            messages,
            vec![
                note_on(0, 60, 100),
                MidiMessage::Clock,
                note_on(0, 62, 101),
                MidiMessage::Start,
                MidiMessage::Continue,
                MidiMessage::Stop,
            ]
        );
    }

    #[test]
    fn system_common_cancels_running_status() {
        let mut parser = MidiParser::new();
        assert_eq!(parser.push_bytes(&[0x90, 60, 100]).len(), 1);
        // Song position (F2) cancela el running status.
        assert_eq!(
            parser.push_bytes(&[0xF2, 1, 2]),
            vec![MidiMessage::Other(vec![0xF2, 1, 2])]
        );
        assert_eq!(parser.push_bytes(&[60, 100]), Vec::<MidiMessage>::new());
    }

    #[test]
    fn parses_sysex_and_ignores_incomplete_one() {
        let messages = parse_midi_bytes(&[0x90, 60, 100, 0xF0, 0x7D, 0x01, 0xF7]);
        assert_eq!(
            messages,
            vec![
                note_on(0, 60, 100),
                MidiMessage::Other(vec![0xF0, 0x7D, 0x01, 0xF7]),
            ]
        );

        let messages = parse_midi_bytes(&[0xF0, 0x7D, 0x01]);
        assert!(messages.is_empty());
    }

    #[test]
    fn unknown_channel_messages_are_emitted_as_other() {
        let messages = parse_midi_bytes(&[
            0xA4, 60, 70, // Polyphonic key pressure
            0xD4, 99, // Channel pressure
        ]);
        assert_eq!(
            messages,
            vec![
                MidiMessage::Other(vec![0xA4, 60, 70]),
                MidiMessage::Other(vec![0xD4, 99]),
            ]
        );
    }

    #[test]
    fn data_without_status_is_ignored() {
        let messages = parse_midi_bytes(&[1, 2, 3, 0x90, 60, 100]);
        assert_eq!(messages, vec![note_on(0, 60, 100)]);
    }

    #[test]
    fn incomplete_message_is_kept_between_pushes() {
        let mut parser = MidiParser::new();
        assert_eq!(parser.push(0x91), None);
        assert_eq!(parser.push(60), None);
        assert_eq!(parser.push(64), Some(note_on(1, 60, 64)));
    }

    #[test]
    fn parses_alsa_note_events() {
        let note = EvNote {
            channel: 2,
            note: 64,
            velocity: 90,
            ..EvNote::default()
        };
        let event = Event::new(EventType::Noteon, &note);
        assert_eq!(message_from_alsa_event(&event), Some(note_on(2, 64, 90)));

        let note_off = EvNote {
            channel: 2,
            note: 64,
            ..EvNote::default()
        };
        let event = Event::new(EventType::Noteoff, &note_off);
        assert_eq!(
            message_from_alsa_event(&event),
            Some(MidiMessage::NoteOff {
                channel: 2,
                note: 64
            })
        );
    }

    #[test]
    fn parses_alsa_control_and_transport_events() {
        let control = EvCtrl {
            channel: 1,
            param: 7,
            value: 100,
        };
        let event = Event::new(EventType::Controller, &control);
        assert_eq!(
            message_from_alsa_event(&event),
            Some(MidiMessage::ControlChange {
                channel: 1,
                controller: 7,
                value: 100
            })
        );

        let bend = EvCtrl {
            channel: 0,
            param: 0,
            value: -8192,
        };
        let event = Event::new(EventType::Pitchbend, &bend);
        assert_eq!(
            message_from_alsa_event(&event),
            Some(MidiMessage::PitchBend {
                channel: 0,
                value: 0
            })
        );

        let clock = EvQueueControl {
            queue: 0,
            value: (),
        };
        let event = Event::new(EventType::Clock, &clock);
        assert_eq!(message_from_alsa_event(&event), Some(MidiMessage::Clock));
    }

    #[test]
    fn converts_microseconds_to_frames() {
        let event = MidiEvent {
            frame_time: 500_000,
            message: MidiMessage::Clock,
        };
        assert_eq!(event.frames_at(48_000), 24_000);
        assert_eq!(event.frames_at(0), 0);
    }

    #[test]
    fn resolves_ports_by_address_label_or_name() {
        let ports = vec![
            MidiInputPortInfo {
                client: 14,
                port: 0,
                name: "Midi Through Port-0".to_string(),
            },
            MidiInputPortInfo {
                client: 24,
                port: 1,
                name: "Teclado USB".to_string(),
            },
        ];

        assert_eq!(resolve_port(&ports, None).unwrap().client, 14);
        assert_eq!(
            resolve_port(&ports, Some("24:1")).unwrap().name,
            "Teclado USB"
        );
        assert_eq!(
            resolve_port(&ports, Some("24:1 Teclado USB")).unwrap().port,
            1
        );
        assert_eq!(resolve_port(&ports, Some("teclado")).unwrap().client, 24);
        assert!(resolve_port(&ports, Some("no existe")).is_err());
    }

    #[test]
    fn default_config_is_klyntone_with_first_port() {
        let config = MidiInputConfig::default();
        assert_eq!(config.client_name, DEFAULT_CLIENT_NAME);
        assert_eq!(config.port_name, None);
    }

    #[test]
    fn lists_input_ports_when_available() {
        let ports = match list_midi_ports() {
            Ok(ports) => ports,
            Err(error) => {
                eprintln!("se omite el test: no se pudo abrir ALSA ({error})");
                return;
            }
        };
        if ports.is_empty() {
            eprintln!("se omite el test: no hay puertos de entrada MIDI");
            return;
        }
        for address in ports {
            let mut parts = address.split(':');
            assert!(parts.next().is_some_and(|part| part.parse::<i32>().is_ok()));
            assert!(parts.next().is_some_and(|part| part.parse::<i32>().is_ok()));
        }
    }
}
