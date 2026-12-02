//! libsfizz spike: generate/load a minimal SFZ, play a note, render 1 s stereo,
//! assert the result is not silent and write a WAV for manual inspection.
//!
//! Usage:
//!   cargo run --release                       # self-contained demo assets
//!   cargo run --release -- --sfz path/to.sfz  # any real SFZ instrument
//!   cargo run --release -- --sfz X.sfz --out /tmp/x.wav --seconds 2

use sfizz_sys::{Synth, LIB_DIR, LINK_SOURCE, VERSION};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

const SAMPLE_RATE: u32 = 48_000;
const BLOCK: usize = 512;
const NOTE: u8 = 60; // C4
const VELOCITY: u8 = 100;

struct Args {
    sfz: PathBuf,
    out: PathBuf,
    seconds: f32,
    rate: u32,
    block: usize,
    note: u8,
    velocity: u8,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            sfz: PathBuf::from("assets/demo.sfz"),
            out: PathBuf::from("out.wav"),
            seconds: 1.0,
            rate: SAMPLE_RATE,
            block: BLOCK,
            note: NOTE,
            velocity: VELOCITY,
        }
    }
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut val = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--sfz" => a.sfz = PathBuf::from(val("--sfz")?),
            "--out" => a.out = PathBuf::from(val("--out")?),
            "--seconds" => {
                a.seconds = val("--seconds")?.parse().map_err(|e| format!("--seconds: {e}"))?
            }
            "--rate" => a.rate = val("--rate")?.parse().map_err(|e| format!("--rate: {e}"))?,
            "--block" => a.block = val("--block")?.parse().map_err(|e| format!("--block: {e}"))?,
            "--note" => {
                a.note = val("--note")?.parse().map_err(|e| format!("--note: {e}"))?
            }
            "--velocity" => {
                a.velocity = val("--velocity")?.parse().map_err(|e| format!("--velocity: {e}"))?
            }
            "-h" | "--help" => {
                println!(
                    "sfizz-spike [--sfz FILE] [--out WAV] [--seconds N] [--rate HZ] \
                     [--block FRAMES] [--note 0-127] [--velocity 1-127]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    if a.block == 0 || a.block > 8192 {
        return Err("--block must be in 1..=8192".into());
    }
    Ok(a)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args = parse_args()?;

    println!("== libsfizz spike ==");
    println!("version (build metadata): {VERSION}");
    println!("link source:              {LINK_SOURCE}");
    println!("build lib dir:            {LIB_DIR}");
    println!("resolved libsfizz:        {}", resolved_lib_path().unwrap_or_else(|| "<not in maps>".into()));

    // Self-contained demo assets when using the default path.
    if args.sfz == Path::new("assets/demo.sfz") {
        ensure_demo_assets(args.rate)?;
    }
    if !args.sfz.is_file() {
        return Err(format!("SFZ not found: {}", args.sfz.display()));
    }

    let mut synth = Synth::new(args.rate, args.block).map_err(|e| e.to_string())?;

    let t0 = Instant::now();
    synth.load_sfz(&args.sfz).map_err(|e| e.to_string())?;
    let load = t0.elapsed();

    println!("sfz:                      {}", args.sfz.display());
    println!("load time:                {:.3} ms", load.as_secs_f64() * 1e3);
    println!("regions:                  {}", synth.num_regions());
    println!(
        "format:                   {} Hz, {} frames/block, stereo f32",
        args.rate, args.block
    );

    let total_frames = (args.seconds * args.rate as f32).round() as usize;
    let release_at = (total_frames as f32 * 0.8) as usize; // note off at 80 %

    let mut out_l = Vec::with_capacity(total_frames);
    let mut out_r = Vec::with_capacity(total_frames);
    let mut peak = 0.0f32;
    let mut sum_sq = 0.0f64;
    let mut max_voices = 0u32;
    let mut note_on_sent = false;
    let mut note_off_sent = false;
    let mut blocks = 0usize;

    let mut left = vec![0.0f32; args.block];
    let mut right = vec![0.0f32; args.block];

    while out_l.len() < total_frames {
        let frames = args.block.min(total_frames - out_l.len());
        let ls = &mut left[..frames];
        let rs = &mut right[..frames];
        ls.fill(0.0);
        rs.fill(0.0);

        if !note_on_sent {
            synth.note_on(args.note, args.velocity, 0);
            note_on_sent = true;
        }
        if note_on_sent && !note_off_sent && out_l.len() + frames >= release_at {
            synth.note_off(args.note, 0, 0);
            note_off_sent = true;
        }

        synth.render(ls, rs).map_err(|e| e.to_string())?;
        blocks += 1;
        max_voices = max_voices.max(synth.active_voices());

        for &s in ls.iter().chain(rs.iter()) {
            peak = peak.max(s.abs());
            sum_sq += (s as f64) * (s as f64);
        }
        out_l.extend_from_slice(ls);
        out_r.extend_from_slice(rs);
    }
    // Flush any queued release tail voices to zero (not required, but keeps ASAN/valgrind clean).
    synth.all_sound_off();

    let frames = out_l.len();
    let rms = (sum_sq / (frames * 2) as f64).sqrt();
    let rms_db = if rms > 0.0 { 20.0 * rms.log10() } else { f64::NEG_INFINITY };

    println!("rendered:                 {blocks} blocks / {frames} frames");
    println!("max active voices:        {max_voices}");
    println!("peak:                     {peak:.5}");
    println!("RMS:                      {rms:.6} ({rms_db:.1} dBFS)");

    if let Some(parent) = args.out.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("create {:?}: {e}", parent))?;
        }
    }
    write_wav_i16(&args.out, args.rate, &out_l, &out_r)?;
    println!("wrote:                    {}", args.out.display());

    const MIN_RMS: f64 = 1e-4; // ≈ -80 dBFS
    if rms < MIN_RMS || peak < 1e-4 {
        return Err(format!(
            "output is silent (rms={rms:.8}, peak={peak:.8}); check the SFZ and sample files"
        ));
    }
    println!("OK: non-silent audio rendered from SFIZZ");
    Ok(())
}

/// Reads `/proc/self/maps` to show which libsfizz.so the dynamic loader actually used.
fn resolved_lib_path() -> Option<String> {
    let maps = fs::read_to_string("/proc/self/maps").ok()?;
    maps.lines()
        .filter(|l| l.contains("libsfizz.so"))
        .find_map(|l| l.split_whitespace().last().map(str::to_string))
}

/// Writes a tiny SFZ instrument plus a C4 sine sample when assets are absent.
fn ensure_demo_assets(rate: u32) -> Result<(), String> {
    let sfz = Path::new("assets/demo.sfz");
    let sample = Path::new("assets/samples/note_c4.wav");
    if sfz.is_file() && sample.is_file() {
        return Ok(());
    }
    fs::create_dir_all("assets/samples").map_err(|e| format!("create assets: {e}"))?;

    let sfz_text = "\
<control>
default_path=samples/

<global>
ampeg_attack=0.003
ampeg_release=0.250
volume=0

<region>
sample=note_c4.wav
lokey=0
hikey=127
pitch_keycenter=60
";
    fs::write(sfz, sfz_text).map_err(|e| format!("write demo.sfz: {e}"))?;

    // 1.5 s of C4 (261.63 Hz) with a little second harmonic and click-free fades.
    let secs = 1.5f32;
    let n = (secs * rate as f32) as usize;
    let freq = 261.6256f64;
    let mut l = Vec::with_capacity(n);
    let mut r = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / rate as f64;
        let env = fade(t, 0.005, 0.05, secs as f64);
        let s = (0.55 * (2.0 * std::f64::consts::PI * freq * t).sin()
            + 0.18 * (2.0 * std::f64::consts::PI * 2.0 * freq * t).sin())
            * env;
        l.push(s as f32);
        r.push(s as f32);
    }
    write_wav_i16(sample, rate, &l, &r)?;
    println!("generated demo assets:    assets/demo.sfz + assets/samples/note_c4.wav");
    Ok(())
}

fn fade(t: f64, fade_in: f64, fade_out: f64, len: f64) -> f64 {
    let a = if t < fade_in { t / fade_in } else { 1.0 };
    let b = if t > len - fade_out { (len - t) / fade_out } else { 1.0 };
    a.min(b).clamp(0.0, 1.0)
}

fn write_wav_i16(path: &Path, rate: u32, left: &[f32], right: &[f32]) -> Result<(), String> {
    let channels = 2u16;
    let bits = 16u16;
    let frames = left.len().min(right.len());
    let data_len = (frames * channels as usize * 2) as u32;
    let mut f = fs::File::create(path).map_err(|e| format!("create {}: {e}", path.display()))?;

    f.write_all(b"RIFF").map_err(io)?;
    f.write_all(&(36 + data_len).to_le_bytes()).map_err(io)?;
    f.write_all(b"WAVEfmt ").map_err(io)?;
    f.write_all(&16u32.to_le_bytes()).map_err(io)?; // PCM chunk size
    f.write_all(&1u16.to_le_bytes()).map_err(io)?; // PCM format
    f.write_all(&channels.to_le_bytes()).map_err(io)?;
    f.write_all(&rate.to_le_bytes()).map_err(io)?;
    let byte_rate = rate * channels as u32 * (bits / 8) as u32;
    f.write_all(&byte_rate.to_le_bytes()).map_err(io)?;
    let block_align = channels * (bits / 8);
    f.write_all(&block_align.to_le_bytes()).map_err(io)?;
    f.write_all(&bits.to_le_bytes()).map_err(io)?;
    f.write_all(b"data").map_err(io)?;
    f.write_all(&data_len.to_le_bytes()).map_err(io)?;

    for i in 0..frames {
        for s in [left[i], right[i]] {
            let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            f.write_all(&v.to_le_bytes()).map_err(io)?;
        }
    }
    f.flush().map_err(io)?;
    Ok(())
}

fn io(e: std::io::Error) -> String {
    format!("wav write failed: {e}")
}
