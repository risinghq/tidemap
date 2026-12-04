//! Draw maps of ocean grids, coasts, stations and focal mechanisms.
//!
//! A map is described by a [`Spec`], usually read from JSON. [`render_svg`]
//! draws it as SVG; with the `raster` feature, [`output`] turns the SVG into
//! PNG or PDF.

pub mod beachball;
pub mod clip;
pub mod coast;
pub mod colour;
pub mod contour;
mod frame;
pub mod grid;
mod layers;
pub mod map;
#[cfg(feature = "raster")]
pub mod output;
pub mod raster;
mod render;
pub mod spec;
mod svg;

use std::fmt;
use std::path::{Path, PathBuf};

pub use render::render_svg;
pub use spec::Spec;

#[derive(Debug)]
pub enum Error {
    /// The embedded coast data is damaged.
    Coast(String),
    /// The spec asks for something impossible.
    Spec(String),
    /// A grid file is malformed.
    Grid(String),
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    /// The SVG could not be turned into PNG or PDF.
    Output(String),
}

impl Error {
    pub fn io(path: &Path, source: std::io::Error) -> Self {
        Self::Io {
            path: path.to_owned(),
            source,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Coast(why) => write!(f, "coast data: {why}"),
            Self::Spec(why) => write!(f, "spec: {why}"),
            Self::Grid(why) => write!(f, "grid: {why}"),
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
            Self::Output(why) => write!(f, "output: {why}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}
