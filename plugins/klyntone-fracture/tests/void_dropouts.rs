use klyntone_fracture::dsp::{Engine, SharedState, SynthEvent, TransportSnapshot};
use klyntone_fracture::params::{FractureParams, FractureParamsNicePlug};
use klyntone_fracture::presets::{apply_preset, presets};
use nice_plug::context::gui::GuiContextInner;
use nice_plug::params::internals::ParamPtr;
use nice_plug::plugin::PluginState;
use nice_plug::prelude::*;
use std::sync::Arc;
const SR: f32 = 48_000.0;
const BLOCK: usize = 512;
struct C;
impl GuiContextInner for C {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Vst3
    }
    unsafe fn raw_begin_set_parameter(&self, _: ParamPtr) {}
    unsafe fn raw_set_parameter_normalized(&self, p: ParamPtr, v: f32) {
        unsafe {
            p._internal_set_normalized_value(v);
        }
    }
    unsafe fn raw_end_set_parameter(&self, _: ParamPtr) {}
    fn get_state(&self) -> PluginState {
        PluginState {
            version: "0".into(),
            params: Default::default(),
            fields: Default::default(),
        }
    }
    fn set_state(&self, _: PluginState) {}
    fn request_restart(&self) {}
}
fn load(name: &str) -> FractureParams {
    let preset = presets().iter().find(|p| p.name == name).unwrap();
    let params = FractureParamsNicePlug::default();
    let map: Vec<(String, ParamPtr)> = params
        .param_map()
        .into_iter()
        .map(|(id, p, _)| (id, p))
        .collect();
    let c = C;
    let setter = ParamSetter::new(&c);
    apply_preset(preset, &map, &setter);
    params.snapshot()
}
#[test]
fn signal_void_c4_e4_does_not_chop() {
    let params = load("Signal Void");
    let mut engine = Engine::new(Arc::new(SharedState::new()));
    engine.set_params(params);
    engine.prepare(SR, BLOCK);
    engine.set_transport(TransportSnapshot {
        sample_rate: SR,
        tempo_bpm: 120.0,
        tempo_valid: false,
        ..Default::default()
    });
    let mut l = vec![0.0f32; BLOCK];
    let mut r = vec![0.0f32; BLOCK];
    let total = 20 * SR as usize;
    let mut env = Vec::new();
    let mut acc = 0.0f64;
    let mut cnt = 0usize;
    let mut pos = 0usize;
    let mut ev = vec![
        SynthEvent::NoteOn {
            timing: 0,
            note: 60,
            velocity: 0.9,
            channel: 0,
            note_id: 0,
        },
        SynthEvent::NoteOn {
            timing: 0,
            note: 64,
            velocity: 0.9,
            channel: 0,
            note_id: 1,
        },
    ];
    while pos < total {
        let n = BLOCK.min(total - pos);
        l[..n].fill(0.0);
        r[..n].fill(0.0);
        engine.process_block(&mut l[..n], &mut r[..n], n, &ev);
        ev.clear();
        for i in 0..n {
            let s = (l[i] + r[i]) * 0.5;
            acc += (s * s) as f64;
            cnt += 1;
            if cnt >= 480 {
                env.push((acc / cnt as f64).sqrt() as f32);
                acc = 0.0;
                cnt = 0;
            }
        }
        pos += n;
    }
    let db: Vec<f32> = env.iter().map(|v| 20.0 * v.max(1e-9).log10()).collect();
    let after = &db[100..]; // skip first 1 s
    let below = after.iter().filter(|v| **v < -30.0).count();
    let mut longest = 0;
    let mut run = 0;
    for v in after {
        if *v < -30.0 {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    println!(
        "Signal Void 20s: min {:.1} p5 {:.1} median {:.1} max {:.1}; below -30: {}/{} ({:.1}%), longest {:.0} ms",
        after.iter().cloned().fold(f32::INFINITY, f32::min),
        percentile(after, 5.0),
        percentile(after, 50.0),
        after.iter().cloned().fold(f32::NEG_INFINITY, f32::max),
        below,
        after.len(),
        100.0 * below as f32 / after.len() as f32,
        longest as f32 * 10.0
    );
    assert!(
        below as f32 / after.len() as f32 <= 0.05,
        "too much silence: {below}/{}",
        after.len()
    );
    assert!(longest <= 10, "longest mute is {} ms", longest * 10);
}
fn percentile(x: &[f32], p: f32) -> f32 {
    let mut v = x.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let i = ((p / 100.0) * (v.len() - 1) as f32).round() as usize;
    v[i]
}
