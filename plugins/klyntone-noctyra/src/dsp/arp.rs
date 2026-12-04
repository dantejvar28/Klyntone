//! Global, sample-accurate arpeggiator.
//!
//! The arpeggiator sits before the layer router: MIDI note-on/off events feed a
//! small held-note table, and the engine asks [`Arpeggiator::tick`] once per
//! output sample for the next gate/step event. Generated steps keep the
//! original note's velocity, MIDI channel and host note ID, so MPE
//! channel/note expression (bend, pressure, timbre) still applies to the
//! transposed/octave-shifted step.
//!
//! Everything is stored in fixed-size arrays: the audio thread never allocates.

/// Maximum number of simultaneously held keys the arpeggiator tracks.
pub const MAX_ARP_NOTES: usize = 32;
/// Maximum pattern length: every held key across four octaves.
pub const MAX_ARP_PATTERN: usize = MAX_ARP_NOTES * 4;

const DEFAULT_TEMPO: f64 = 120.0;

/// Arpeggiator pattern direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArpMode {
    Up,
    Down,
    UpDown,
    DownUp,
    Random,
    AsPlayed,
}

impl ArpMode {
    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Down,
            2 => Self::UpDown,
            3 => Self::DownUp,
            4 => Self::Random,
            5 => Self::AsPlayed,
            _ => Self::Up,
        }
    }

    pub fn index(self) -> i32 {
        match self {
            Self::Up => 0,
            Self::Down => 1,
            Self::UpDown => 2,
            Self::DownUp => 3,
            Self::Random => 4,
            Self::AsPlayed => 5,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Up => "Up",
            Self::Down => "Down",
            Self::UpDown => "UpDown",
            Self::DownUp => "DownUp",
            Self::Random => "Random",
            Self::AsPlayed => "AsPlayed",
        }
    }
}

/// Step resolution. Values are indices; the host-facing `arp_rate` parameter
/// uses exactly this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArpRate {
    Quarter,
    Eighth,
    EighthTriplet,
    Sixteenth,
    SixteenthTriplet,
    ThirtySecond,
}

impl ArpRate {
    pub fn from_index(index: i32) -> Self {
        match index {
            0 => Self::Quarter,
            2 => Self::EighthTriplet,
            3 => Self::Sixteenth,
            4 => Self::SixteenthTriplet,
            5 => Self::ThirtySecond,
            _ => Self::Eighth,
        }
    }

    pub fn index(self) -> i32 {
        match self {
            Self::Quarter => 0,
            Self::Eighth => 1,
            Self::EighthTriplet => 2,
            Self::Sixteenth => 3,
            Self::SixteenthTriplet => 4,
            Self::ThirtySecond => 5,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Quarter => "1/4",
            Self::Eighth => "1/8",
            Self::EighthTriplet => "1/8T",
            Self::Sixteenth => "1/16",
            Self::SixteenthTriplet => "1/16T",
            Self::ThirtySecond => "1/32",
        }
    }

    /// Length of one step in quarter notes.
    pub fn beats_per_step(self) -> f64 {
        match self {
            Self::Quarter => 1.0,
            Self::Eighth => 0.5,
            Self::EighthTriplet => 1.0 / 3.0,
            Self::Sixteenth => 0.25,
            Self::SixteenthTriplet => 1.0 / 6.0,
            Self::ThirtySecond => 0.125,
        }
    }
}

/// Audio-thread copy of the arpeggiator parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArpParams {
    pub on: bool,
    pub mode: ArpMode,
    pub rate: ArpRate,
    /// 1..=4 octaves.
    pub octaves: u8,
    /// Note length as a fraction of the step, 0.05..=1.0.
    pub gate: f32,
    pub latch: bool,
    /// Swing amount, 0.0..=0.75.
    pub swing: f32,
}

impl Default for ArpParams {
    fn default() -> Self {
        Self {
            on: false,
            mode: ArpMode::Up,
            rate: ArpRate::Eighth,
            octaves: 1,
            gate: 0.5,
            latch: false,
            swing: 0.0,
        }
    }
}

impl ArpParams {
    fn normalized(self) -> Self {
        Self {
            octaves: self.octaves.clamp(1, 4),
            gate: if self.gate.is_finite() {
                self.gate.clamp(0.05, 1.0)
            } else {
                0.5
            },
            swing: if self.swing.is_finite() {
                self.swing.clamp(0.0, 0.75)
            } else {
                0.0
            },
            ..self
        }
    }
}

/// One generated note step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ArpStep {
    pub note: u8,
    pub velocity: f32,
    pub channel: u8,
    pub note_id: i32,
}

/// The note events the engine must apply for one output sample. There can be a
/// gate-off and a new note-on in the same sample.
#[derive(Clone, Copy, Debug, Default)]
pub struct ArpTick {
    pub note_off: Option<ArpStep>,
    pub note_on: Option<ArpStep>,
}

#[derive(Clone, Copy, Debug)]
struct HeldNote {
    note: u8,
    velocity: f32,
    channel: u8,
    note_id: i32,
}

pub struct Arpeggiator {
    params: ArpParams,
    held: [Option<HeldNote>; MAX_ARP_NOTES],
    held_len: usize,
    pattern: [ArpStep; MAX_ARP_PATTERN],
    pattern_len: usize,
    step_index: usize,
    step_countdown: f64,
    gate_countdown: f64,
    gate_active: bool,
    current: Option<ArpStep>,
    steps_emitted: u64,
    tempo: f64,
    rng: u32,
    /// How many physical (non-latched) key-ons are down per MIDI note.
    physical: [u8; 128],
    physical_total: u32,
}

impl Default for Arpeggiator {
    fn default() -> Self {
        Self::new()
    }
}

impl Arpeggiator {
    pub fn new() -> Self {
        Self {
            params: ArpParams::default(),
            held: [None; MAX_ARP_NOTES],
            held_len: 0,
            pattern: [ArpStep::default(); MAX_ARP_PATTERN],
            pattern_len: 0,
            step_index: 0,
            step_countdown: 0.0,
            gate_countdown: 0.0,
            gate_active: false,
            current: None,
            steps_emitted: 0,
            tempo: DEFAULT_TEMPO,
            rng: 0x1234_5678,
            physical: [0; 128],
            physical_total: 0,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.params.on
    }

    pub fn has_notes(&self) -> bool {
        self.held_len > 0
    }

    pub fn params(&self) -> ArpParams {
        self.params
    }

    /// Cumulative number of steps emitted since the last reset. Used by tests
    /// and useful for lightweight UI feedback later.
    pub fn steps_emitted(&self) -> u64 {
        self.steps_emitted
    }

    pub fn current_step(&self) -> Option<ArpStep> {
        self.current
    }

    pub fn tempo(&self) -> f64 {
        self.tempo
    }

    /// Host tempo; a missing/invalid value falls back to 120 BPM.
    pub fn set_tempo(&mut self, tempo: Option<f64>) {
        let tempo = match tempo {
            Some(value) if value.is_finite() && value > 0.0 => value,
            _ => DEFAULT_TEMPO,
        };
        if (tempo - self.tempo).abs() > 1e-9 && self.step_countdown > 0.0 {
            // Keep the remaining fraction of the step: sample count is
            // inversely proportional to tempo.
            self.step_countdown *= self.tempo / tempo;
        }
        self.tempo = tempo;
    }

    /// Applies new parameters. Returns a step that must be released immediately
    /// when a structural change invalidates the note that is currently
    /// sounding.
    pub fn set_params(&mut self, params: ArpParams) -> Option<ArpStep> {
        let params = params.normalized();
        let old = self.params;
        if params == old {
            return None;
        }
        self.params = params;

        if !params.on {
            let released = self.stop_current();
            self.reset();
            return released;
        }

        if !old.on {
            // Arp was just enabled. The engine panics any directly played voice
            // so nothing can be left held across the transition.
            self.reset();
            return None;
        }

        let structural =
            old.mode != params.mode || old.rate != params.rate || old.octaves != params.octaves;
        if structural {
            let released = self.stop_current();
            self.step_index = 0;
            if self.held_len > 0 {
                self.step_countdown = 0.0;
                self.rebuild_pattern();
            }
            return released;
        }

        if old.latch && !params.latch {
            // Dropping latch also drops the latched chord so it cannot hang.
            let released = self.stop_current();
            self.clear_notes();
            return released;
        }

        None
    }

    /// Registers a held key. Returns a step that must be released when starting
    /// a new latched chord.
    pub fn note_on(&mut self, note: u8, velocity: f32, channel: u8, note_id: i32) -> ArpTick {
        let mut out = ArpTick::default();
        if !self.params.on {
            return out;
        }
        let note = note.min(127);
        let channel = channel.min(15);
        let velocity = if velocity.is_finite() {
            velocity.clamp(0.0, 1.0)
        } else {
            0.0
        };

        self.physical[note as usize] = self.physical[note as usize].saturating_add(1);
        self.physical_total = self.physical_total.saturating_add(1);

        let was_empty = self.held_len == 0;
        let mut new_chord = was_empty;
        if self.params.latch && !was_empty && self.physical_total == 1 {
            // All physical keys were up: a new press replaces the latched
            // chord instead of layering on top of it.
            out.note_off = self.stop_current();
            self.clear_notes();
            new_chord = true;
        }

        if let Some(index) = self.find_held(note, channel, note_id) {
            if let Some(held) = &mut self.held[index] {
                held.velocity = velocity;
            }
        } else if self.held_len < MAX_ARP_NOTES {
            self.held[self.held_len] = Some(HeldNote {
                note,
                velocity,
                channel,
                note_id,
            });
            self.held_len += 1;
        }
        self.rebuild_pattern();

        if new_chord {
            if out.note_off.is_none() {
                out.note_off = self.stop_current();
            }
            self.step_index = 0;
            self.step_countdown = 0.0;
        } else if self.pattern_len > 0 {
            self.step_index %= self.pattern_len;
        }
        out
    }

    /// Releases a held key. With latch enabled the note stays in the pattern.
    /// Returns a step to release when the last key is lifted.
    pub fn note_off(&mut self, note: u8, channel: u8, note_id: i32) -> ArpTick {
        let mut out = ArpTick::default();
        if !self.params.on {
            return out;
        }
        let note = note.min(127);
        let channel = channel.min(15);

        if self.physical[note as usize] > 0 {
            self.physical[note as usize] -= 1;
        }
        if self.physical_total > 0 {
            self.physical_total -= 1;
        }

        if self.params.latch {
            return out;
        }

        if !self.remove_held(note, channel, note_id) {
            return out;
        }
        self.rebuild_pattern();
        if self.held_len == 0 {
            out.note_off = self.stop_current();
            self.step_index = 0;
            self.step_countdown = 0.0;
        } else if self.pattern_len > 0 {
            self.step_index %= self.pattern_len;
        }
        out
    }

    /// Advances one output sample and returns at most one gate-off plus one
    /// note-on. `sample_rate` is the host sample rate.
    pub fn tick(&mut self, sample_rate: f32) -> ArpTick {
        let mut out = ArpTick::default();
        if !self.params.on {
            return out;
        }

        if self.gate_active {
            self.gate_countdown -= 1.0;
            if self.gate_countdown <= 0.0 {
                self.gate_active = false;
                out.note_off = self.current.take();
            }
        }

        if self.held_len == 0 || self.pattern_len == 0 {
            if let Some(step) = self.current.take() {
                if out.note_off.is_none() {
                    out.note_off = Some(step);
                }
                self.gate_active = false;
            }
            self.step_countdown = 0.0;
            return out;
        }

        if self.step_countdown > 0.0 {
            self.step_countdown -= 1.0;
        }
        if self.step_countdown <= 0.0 {
            if let Some(step) = self.current.take() {
                if out.note_off.is_none() {
                    out.note_off = Some(step);
                }
            }
            let step = self.next_step();
            out.note_on = Some(step);
            self.current = Some(step);
            self.gate_active = true;

            let base = self.base_step_samples(sample_rate);
            self.gate_countdown = (self.params.gate as f64 * base).clamp(1.0, base.max(1.0));
            self.steps_emitted = self.steps_emitted.wrapping_add(1);

            // Straight intervals are constant; swing delays every second step
            // and shortens the following one so each pair keeps its length.
            let next_is_offbeat = self.steps_emitted % 2 == 1;
            let swing = self.params.swing as f64 * 0.5;
            let factor = if next_is_offbeat {
                1.0 + swing
            } else {
                1.0 - swing
            };
            self.step_countdown = (base * factor).max(1.0);
        }

        out
    }

    /// Clears every note/timer. Safe to call from all-sound-off.
    pub fn reset(&mut self) {
        self.held = [None; MAX_ARP_NOTES];
        self.held_len = 0;
        self.pattern_len = 0;
        self.step_index = 0;
        self.step_countdown = 0.0;
        self.gate_countdown = 0.0;
        self.gate_active = false;
        self.current = None;
        self.steps_emitted = 0;
        self.physical = [0; 128];
        self.physical_total = 0;
    }

    fn base_step_samples(&self, sample_rate: f32) -> f64 {
        let sample_rate = sample_rate.max(1.0) as f64;
        self.params.rate.beats_per_step() * 60.0 / self.tempo.max(0.001) * sample_rate
    }

    fn stop_current(&mut self) -> Option<ArpStep> {
        self.gate_active = false;
        self.gate_countdown = 0.0;
        self.current.take()
    }

    fn clear_notes(&mut self) {
        self.held = [None; MAX_ARP_NOTES];
        self.held_len = 0;
        self.pattern_len = 0;
        self.step_index = 0;
        self.step_countdown = 0.0;
        self.gate_active = false;
        self.gate_countdown = 0.0;
        self.current = None;
    }

    fn find_held(&self, note: u8, channel: u8, note_id: i32) -> Option<usize> {
        self.held[..self.held_len].iter().position(|entry| {
            entry.is_some_and(|held| {
                held.channel == channel
                    && if note_id >= 0 {
                        held.note_id == note_id
                    } else {
                        held.note == note
                    }
            })
        })
    }

    fn remove_held(&mut self, note: u8, channel: u8, note_id: i32) -> bool {
        let Some(index) = self.find_held(note, channel, note_id) else {
            return false;
        };
        for i in index..self.held_len.saturating_sub(1) {
            self.held[i] = self.held[i + 1];
        }
        self.held_len -= 1;
        self.held[self.held_len] = None;
        true
    }

    fn next_step(&mut self) -> ArpStep {
        match self.params.mode {
            ArpMode::Random => {
                let index = self.next_random() as usize % self.pattern_len.max(1);
                self.pattern[index]
            }
            _ => {
                let index = self.step_index.min(self.pattern_len.saturating_sub(1));
                let step = self.pattern[index];
                self.step_index = (index + 1) % self.pattern_len.max(1);
                step
            }
        }
    }

    fn next_random(&mut self) -> u32 {
        let mut value = self.rng;
        value ^= value << 13;
        value ^= value >> 17;
        value ^= value << 5;
        self.rng = if value == 0 { 0x9E37_79B9 } else { value };
        value
    }

    fn rebuild_pattern(&mut self) {
        self.pattern_len = 0;
        if self.held_len == 0 {
            self.step_index = 0;
            return;
        }

        let mut base = [0usize; MAX_ARP_NOTES];
        for (i, slot) in base.iter_mut().take(self.held_len).enumerate() {
            *slot = i;
        }
        if matches!(
            self.params.mode,
            ArpMode::Up | ArpMode::Random | ArpMode::UpDown
        ) {
            self.sort_base(&mut base, true);
        } else if matches!(self.params.mode, ArpMode::Down | ArpMode::DownUp) {
            self.sort_base(&mut base, false);
        }

        let octaves = self.params.octaves.clamp(1, 4) as usize;
        let descending_first = matches!(self.params.mode, ArpMode::Down | ArpMode::DownUp);
        if descending_first {
            for octave in (0..octaves).rev() {
                for &index in &base[..self.held_len] {
                    self.push_pattern_step(index, octave);
                }
            }
        } else {
            for octave in 0..octaves {
                for &index in &base[..self.held_len] {
                    self.push_pattern_step(index, octave);
                }
            }
        }

        if matches!(self.params.mode, ArpMode::UpDown | ArpMode::DownUp) {
            let primary_len = self.pattern_len;
            if primary_len > 2 {
                for offset in 1..primary_len - 1 {
                    if self.pattern_len >= MAX_ARP_PATTERN {
                        break;
                    }
                    let step = self.pattern[primary_len - 1 - offset];
                    self.pattern[self.pattern_len] = step;
                    self.pattern_len += 1;
                }
            }
        }

        if self.pattern_len > 0 {
            self.step_index %= self.pattern_len;
        } else {
            self.step_index = 0;
        }
    }

    fn sort_base(&self, base: &mut [usize; MAX_ARP_NOTES], ascending: bool) {
        for i in 1..self.held_len {
            let value = base[i];
            let mut j = i;
            while j > 0 {
                let previous = base[j - 1];
                let previous_note = self.held[previous].map(|h| h.note).unwrap_or(0);
                let value_note = self.held[value].map(|h| h.note).unwrap_or(0);
                let should_swap = if ascending {
                    previous_note > value_note
                } else {
                    previous_note < value_note
                };
                if !should_swap {
                    break;
                }
                base[j] = previous;
                j -= 1;
            }
            base[j] = value;
        }
    }

    fn push_pattern_step(&mut self, held_index: usize, octave: usize) {
        if self.pattern_len >= MAX_ARP_PATTERN {
            return;
        }
        let Some(held) = self.held[held_index] else {
            return;
        };
        let shifted = held.note as i32 + 12 * octave as i32;
        if !(0..=127).contains(&shifted) {
            return;
        }
        self.pattern[self.pattern_len] = ArpStep {
            note: shifted as u8,
            velocity: held.velocity,
            channel: held.channel,
            note_id: held.note_id,
        };
        self.pattern_len += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn make(params: ArpParams) -> Arpeggiator {
        let mut arp = Arpeggiator::new();
        arp.set_params(params);
        arp.set_tempo(Some(120.0));
        arp
    }

    fn enabled(rate: ArpRate) -> ArpParams {
        ArpParams {
            on: true,
            rate,
            ..ArpParams::default()
        }
    }

    /// Runs `frames` samples and returns every note-on/off with its sample.
    fn run(arp: &mut Arpeggiator, frames: usize) -> Vec<(usize, Option<ArpStep>, Option<ArpStep>)> {
        let mut events = Vec::new();
        for sample in 0..frames {
            let tick = arp.tick(SR);
            if tick.note_on.is_some() || tick.note_off.is_some() {
                events.push((sample, tick.note_on, tick.note_off));
            }
        }
        events
    }

    /// Advances the real sample clock until `count` steps have been emitted.
    fn take_steps(arp: &mut Arpeggiator, count: usize) -> Vec<ArpStep> {
        let mut steps = Vec::new();
        for _ in 0..5_000_000 {
            if let Some(step) = arp.tick(SR).note_on {
                steps.push(step);
                if steps.len() == count {
                    break;
                }
            }
        }
        assert_eq!(steps.len(), count, "not enough steps emitted");
        steps
    }

    #[test]
    fn step_counts_at_120_bpm() {
        let cases = [
            (ArpRate::Quarter, 2),
            (ArpRate::Eighth, 4),
            (ArpRate::Sixteenth, 8),
            (ArpRate::ThirtySecond, 16),
        ];
        for (rate, expected) in cases {
            let mut arp = make(enabled(rate));
            arp.note_on(60, 0.8, 0, 100);
            run(&mut arp, 48_000);
            assert_eq!(arp.steps_emitted(), expected, "{rate:?} step count in 1 s");
        }
    }

    #[test]
    fn first_step_is_immediate() {
        let mut arp = make(enabled(ArpRate::Eighth));
        arp.note_on(60, 0.8, 0, 100);
        let first = arp.tick(SR);
        assert_eq!(first.note_on.map(|s| s.note), Some(60));
    }

    #[test]
    fn up_down_random_and_as_played_orders() {
        let mut up = make(enabled(ArpRate::Eighth));
        for note in [64, 60, 67] {
            up.note_on(note, 0.8, 0, note as i32);
        }
        let notes: Vec<u8> = take_steps(&mut up, 3).iter().map(|s| s.note).collect();
        assert_eq!(notes, [60, 64, 67]);

        let mut down = make(ArpParams {
            mode: ArpMode::Down,
            ..enabled(ArpRate::Eighth)
        });
        for note in [64, 60, 67] {
            down.note_on(note, 0.8, 0, note as i32);
        }
        let notes: Vec<u8> = take_steps(&mut down, 3).iter().map(|s| s.note).collect();
        assert_eq!(notes, [67, 64, 60]);

        let mut up_down = make(ArpParams {
            mode: ArpMode::UpDown,
            ..enabled(ArpRate::Eighth)
        });
        for note in [60, 64, 67] {
            up_down.note_on(note, 0.8, 0, note as i32);
        }
        let notes: Vec<u8> = take_steps(&mut up_down, 8).iter().map(|s| s.note).collect();
        assert_eq!(notes, [60, 64, 67, 64, 60, 64, 67, 64]);

        let mut down_up = make(ArpParams {
            mode: ArpMode::DownUp,
            ..enabled(ArpRate::Eighth)
        });
        for note in [60, 64, 67] {
            down_up.note_on(note, 0.8, 0, note as i32);
        }
        let notes: Vec<u8> = take_steps(&mut down_up, 8).iter().map(|s| s.note).collect();
        assert_eq!(notes, [67, 64, 60, 64, 67, 64, 60, 64]);

        let mut as_played = make(ArpParams {
            mode: ArpMode::AsPlayed,
            ..enabled(ArpRate::Eighth)
        });
        for note in [67, 60, 64] {
            as_played.note_on(note, 0.8, 0, note as i32);
        }
        let notes: Vec<u8> = take_steps(&mut as_played, 3)
            .iter()
            .map(|s| s.note)
            .collect();
        assert_eq!(notes, [67, 60, 64]);

        let mut random = make(ArpParams {
            mode: ArpMode::Random,
            ..enabled(ArpRate::Eighth)
        });
        for note in [60, 64, 67] {
            random.note_on(note, 0.8, 0, note as i32);
        }
        let notes: Vec<u8> = take_steps(&mut random, 16).iter().map(|s| s.note).collect();
        assert!(notes.iter().all(|n| [60, 64, 67].contains(n)));
        assert!(notes.windows(5).any(|w| w.windows(2).any(|p| p[0] != p[1])));
    }

    #[test]
    fn octaves_expand_the_pattern() {
        for (octaves, expected) in [
            (1, vec![60u8, 64, 67]),
            (2, vec![60, 64, 67, 72, 76, 79]),
            (3, vec![60, 64, 67, 72, 76, 79, 84, 88, 91]),
            (4, vec![60, 64, 67, 72, 76, 79, 84, 88, 91, 96, 100, 103]),
        ] {
            let mut arp = make(ArpParams {
                octaves,
                ..enabled(ArpRate::Eighth)
            });
            for note in [60, 64, 67] {
                arp.note_on(note, 0.8, 0, note as i32);
            }
            let notes: Vec<u8> = take_steps(&mut arp, expected.len())
                .iter()
                .map(|s| s.note)
                .collect();
            assert_eq!(notes, expected, "{octaves} octaves");
        }
    }

    #[test]
    fn gate_controls_note_length() {
        let mut arp = make(ArpParams {
            gate: 0.25,
            ..enabled(ArpRate::Eighth)
        });
        arp.note_on(60, 0.8, 0, 100);
        let events = run(&mut arp, 12_100);
        let on = events.iter().find(|e| e.1.is_some()).unwrap().0;
        let off = events.iter().find(|e| e.2.is_some()).expect("gate-off").0;
        let length = off - on;
        assert!(
            (2_900..=3_100).contains(&length),
            "gate 0.25 should be ~3000 samples, got {length}"
        );
        // Next step still lands on the straight 1/8 grid.
        let second_on = events
            .iter()
            .filter(|e| e.1.is_some())
            .nth(1)
            .map(|e| e.0)
            .unwrap();
        assert!((11_900..=12_100).contains(&second_on));
    }

    #[test]
    fn note_off_stops_the_arp_without_stuck_notes() {
        let mut arp = make(enabled(ArpRate::Eighth));
        arp.note_on(60, 0.8, 0, 100);
        let tick = arp.tick(SR);
        assert!(tick.note_on.is_some());
        let released = arp.note_off(60, 0, 100);
        assert_eq!(released.note_off.map(|s| s.note), Some(60));
        assert!(!arp.has_notes());
        let after = arp.tick(SR);
        assert!(after.note_on.is_none());
        assert!(after.note_off.is_none());
    }

    #[test]
    fn latch_keeps_the_pattern_until_the_next_chord() {
        let mut arp = make(ArpParams {
            latch: true,
            ..enabled(ArpRate::Eighth)
        });
        arp.note_on(60, 0.8, 0, 1);
        arp.note_on(64, 0.8, 0, 2);
        let _ = arp.tick(SR);
        // Both keys are released: latch keeps playing.
        assert!(arp.note_off(60, 0, 1).note_off.is_none());
        assert!(arp.note_off(64, 0, 2).note_off.is_none());
        assert!(arp.has_notes());
        let notes = take_steps(&mut arp, 4);
        assert_eq!(notes.len(), 4);

        // A fresh chord after all keys are up replaces the old one.
        arp.note_on(67, 0.8, 0, 3);
        assert_eq!(arp.held_len, 1);
        let tick = arp.tick(SR);
        assert_eq!(tick.note_on.map(|s| s.note), Some(67));
    }

    #[test]
    fn disabling_or_changing_mode_releases_the_current_step() {
        for change in [true, false] {
            let mut arp = make(enabled(ArpRate::Eighth));
            arp.note_on(60, 0.8, 0, 1);
            assert!(arp.tick(SR).note_on.is_some());

            let released = if change {
                arp.set_params(ArpParams::default())
            } else {
                arp.set_params(ArpParams {
                    mode: ArpMode::Down,
                    ..enabled(ArpRate::Eighth)
                })
            };
            assert_eq!(released.map(|s| s.note), Some(60));
            assert!(arp.current_step().is_none());
            if change {
                assert!(!arp.has_notes());
                assert!(arp.tick(SR).note_on.is_none());
            } else {
                // The pattern restarts immediately after a mode change.
                assert!(arp.tick(SR).note_on.is_some());
            }
        }
    }

    #[test]
    fn all_sound_off_clears_state() {
        let mut arp = make(enabled(ArpRate::Eighth));
        arp.note_on(60, 0.8, 0, 1);
        let _ = arp.tick(SR);
        arp.reset();
        assert!(!arp.has_notes());
        assert!(arp.current_step().is_none());
        assert!(arp.tick(SR).note_on.is_none());
    }

    #[test]
    fn swing_delays_offbeats_and_preserves_pair_length() {
        let mut arp = make(ArpParams {
            swing: 0.75,
            ..enabled(ArpRate::Eighth)
        });
        arp.note_on(60, 0.8, 0, 1);
        let ons: Vec<usize> = run(&mut arp, 48_000)
            .iter()
            .filter_map(|(sample, note_on, _)| note_on.map(|_| *sample))
            .collect();
        assert_eq!(ons.len(), 4, "ons: {ons:?}");
        let first_gap = ons[1] - ons[0];
        let second_gap = ons[2] - ons[1];
        let pair = ons[2] - ons[0];
        assert!(
            first_gap > 15_000 && second_gap < 9_000,
            "swing gaps {first_gap}/{second_gap}"
        );
        assert!(
            (23_900..=24_100).contains(&pair),
            "pair length should stay 24k samples, got {pair}"
        );
    }

    #[test]
    fn generated_steps_keep_velocity_channel_and_note_id() {
        let mut arp = make(enabled(ArpRate::Sixteenth));
        arp.note_on(60, 0.42, 5, 900);
        let step = arp.tick(SR).note_on.unwrap();
        assert_eq!(step.note, 60);
        assert!((step.velocity - 0.42).abs() < 1e-6);
        assert_eq!(step.channel, 5);
        assert_eq!(step.note_id, 900);
    }

    #[test]
    fn tempo_sets_step_duration_and_falls_back_to_120() {
        let mut arp = make(enabled(ArpRate::Quarter));
        arp.set_tempo(Some(60.0));
        arp.note_on(60, 0.8, 0, 1);
        let ons: Vec<usize> = run(&mut arp, 48_100)
            .iter()
            .filter_map(|(sample, note_on, _)| note_on.map(|_| *sample))
            .collect();
        assert_eq!(ons, [0, 48_000]);

        let mut fallback = make(enabled(ArpRate::Quarter));
        fallback.set_tempo(None);
        assert!((fallback.tempo() - 120.0).abs() < 1e-9);
        fallback.set_tempo(Some(f64::NAN));
        assert!((fallback.tempo() - 120.0).abs() < 1e-9);
    }

    #[test]
    fn arp_stays_cheap_when_idle() {
        let mut arp = Arpeggiator::new();
        let started = std::time::Instant::now();
        for _ in 0..480_000 {
            let _ = arp.tick(SR);
        }
        assert!(started.elapsed().as_secs_f32() < 1.0);
    }
}
