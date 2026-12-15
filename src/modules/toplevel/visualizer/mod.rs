//! Audio visualizer: spectrum, smoothing stages and bar layout.

pub mod audio_capture;
pub mod audio_stages;
pub mod bars;
#[cfg(test)]
pub mod cpu_stages;
pub mod fft;
pub mod gl_bars;
pub mod shaders;
pub mod sphere;
pub mod visualizer;
