use std::io::{self, Write};

/// Writes mono 16-bit PCM, peak-normalised.
pub fn write_mono(out: &mut impl Write, samples: &[f64], sample_rate: u32) -> io::Result<()> {
    let peak = samples.iter().fold(0.0_f64, |m, s| m.max(s.abs())).max(1e-12);
    let data_len = (samples.len() * 2) as u32;
    out.write_all(b"RIFF")?;
    out.write_all(&(36 + data_len).to_le_bytes())?;
    out.write_all(b"WAVEfmt ")?;
    out.write_all(&16u32.to_le_bytes())?;
    out.write_all(&1u16.to_le_bytes())?;
    out.write_all(&1u16.to_le_bytes())?;
    out.write_all(&sample_rate.to_le_bytes())?;
    out.write_all(&(sample_rate * 2).to_le_bytes())?;
    out.write_all(&2u16.to_le_bytes())?;
    out.write_all(&16u16.to_le_bytes())?;
    out.write_all(b"data")?;
    out.write_all(&data_len.to_le_bytes())?;
    for s in samples {
        out.write_all(&((s / peak * 32000.0) as i16).to_le_bytes())?;
    }
    Ok(())
}
