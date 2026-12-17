//! Helpers shared by unit tests.

use std::io::Write;
use std::path::Path;

/// Write a mono 16-bit PCM WAV file containing a sine tone.
///
/// Generated media keeps the test suite free of third-party samples while
/// still exercising real demuxing and decoding in libmpv.
pub fn write_wav(path: &Path, seconds: f64, frequency: f64) {
    const RATE: u32 = 8_000;
    let samples = (seconds * f64::from(RATE)).round() as u32;
    let data_len = samples * 2;
    let mut bytes = Vec::with_capacity(44 + data_len as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    bytes.extend_from_slice(&1_u16.to_le_bytes()); // mono
    bytes.extend_from_slice(&RATE.to_le_bytes());
    bytes.extend_from_slice(&(RATE * 2).to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    for index in 0..samples {
        let t = f64::from(index) / f64::from(RATE);
        let sample = ((t * frequency * std::f64::consts::TAU).sin() * 8_000.0) as i16;
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    std::fs::File::create(path).and_then(|mut file| file.write_all(&bytes)).expect("write test wav");
}
