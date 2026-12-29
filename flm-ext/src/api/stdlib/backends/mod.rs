//! Mirrors [`flm_core::stdlib::backends`]: the names of the presentation
//! elements and of the HTML, LaTeX and text constructs, which a lowering
//! rule's body stages, the lowered trees a backend's emit stage reads, and
//! the service slot of the pieces.

pub mod html;
pub mod latex;
pub mod lowering;
pub mod pieces;
pub mod pres;
pub mod text;
