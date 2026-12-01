//! Mirrors [`flm_core::stdlib::backends`]: the names of the presentation
//! elements and of the HTML, LaTeX and text constructs, which a lowering
//! rule's body stages, and the lowered trees a backend's emit stage reads.

pub mod html;
pub mod latex;
pub mod lowering;
pub mod pres;
pub mod text;
