//! RustTB sahne motoru. Windows'a bagimli degildir; her platformda test edilir.
//!
//! Cikti: on carpimli (premultiplied) BGRA pikseller (`0xAARRGGBB`), dogrudan
//! `UpdateLayeredWindow` ile gorev cubugunun arkasina cizilir.

pub mod canvas;
pub mod config;
pub mod fx;
pub mod gif;
pub mod presets;
pub mod render;
pub mod spectrum;
pub mod style;

pub use config::{Config, Key, Kind};
pub use render::{Frame, Input, Renderer};
