//! The same FFmpeg DSP kernel meters local audio on both platforms.
extern "C" {
    fn ff_scalarproduct_float_c(a: *const f32, b: *const f32, len: i32) -> f32;
}

pub fn mic_level(pcm: &[i16]) -> f32 {
    if pcm.is_empty() {
        return 0.0;
    }
    let mut block = [0f32; 256];
    let mut energy = 0.0;
    for frame in pcm.chunks(block.len()) {
        for (out, sample) in block.iter_mut().zip(frame) {
            *out = f32::from(*sample) / 32768.0;
        }
        // Both pointers cover exactly frame.len() initialized floats, at most 256.
        energy +=
            unsafe { ff_scalarproduct_float_c(block.as_ptr(), block.as_ptr(), frame.len() as i32) };
    }
    // The display range is -60 to 0 dBFS. Do not amplify noise below the floor.
    (1.0 + (energy / pcm.len() as f32).max(1e-6).log10() / 6.0).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meter_handles_silence_full_scale_and_partial_blocks() {
        assert_eq!(mic_level(&[]), 0.0);
        assert_eq!(mic_level(&[0; 480]), 0.0);
        assert_eq!(mic_level(&[i16::MIN; 481]), 1.0);
        assert!((mic_level(&[3277; 960]) - 2.0 / 3.0).abs() < 0.001);
    }
}
