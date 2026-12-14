//! The content handler that the [`graphics`](super) feature contributes to the
//! `floats` feature: `includegraphics`, which accepts exactly one image.
//!
//! A float type lists by name the **content handlers** it accepts. A content
//! handler ([`FloatContentHandler`]) is a value that accepts a float's content
//! or refuses it, contributed to the service slot
//! [`CONTENT_SLOT`](crate::stdlib::features::floats::CONTENT_SLOT)
//! (`flm.floats.content`) by the feature that owns that kind of content. This
//! feature owns images, so it contributes [`HANDLER`] (`includegraphics`,
//! [`IncludeGraphicsContent`]): it accepts a float's content where the content
//! is exactly one node of the image element [`IMAGE_ELEMENT`] (the body of a
//! `figure` holding `\includegraphics{plot.png}` beside its caption and
//! labels), and refuses it otherwise with the words `exactly one image`, which
//! complete the float's Error ("a ‘figure’ must hold exactly one image").
//!
//! The handler gives one [content
//! property](crate::stdlib::features::floats::ContentProperties) of the image
//! it accepted: its **shown width**, the width at which the image is shown
//! ([`shown_size`], with the magnification of the float's backend), where
//! that width is known and is a physical length. It reads for it the table
//! of records [`INFO`] and the render options [`GraphicsRenderOptions`].
//!
//! The contribution is a peer contribution: in a registry without the
//! `floats` feature, no feature declares the slot, the registry build drops
//! the contribution with one Note, and the `graphics` feature builds and works
//! as it does on its own.

use techy::core::node::NodeRef;

use crate::core::lowering::{LowerError, Lowerer};
use crate::lang::Flm;
use crate::model::element::element_of;
use crate::stdlib::backends::pres::PhysicalLength;
use crate::stdlib::features::floats::{
    ContentProperties, ContentPropertiesReads, FloatContentHandler,
};

use super::IMAGE_ELEMENT;
use super::inspect::INFO;
use super::options::image_options;
use super::rules::shown_size;
use super::strategy::GraphicsRenderOptions;

/// The name of the feature's content handler, `includegraphics`: the name a
/// float type lists among its handlers to accept one image
/// ([`FloatType::handlers`](crate::stdlib::features::floats::FloatType::handlers)).
pub const HANDLER: &str = "includegraphics";

/// The content handler [`HANDLER`] (`includegraphics`): it accepts exactly one
/// image, a node of [`IMAGE_ELEMENT`], and refuses anything else: two images,
/// text, an image beside a paragraph, or no content at all. Its content
/// properties hold the shown width of the image. See the [module
/// documentation](self).
#[derive(Debug, Default, Clone, Copy)]
pub struct IncludeGraphicsContent;

impl FloatContentHandler for IncludeGraphicsContent {
    fn name(&self) -> &str {
        HANDLER
    }

    fn admit(&self, content: &[NodeRef<'_, Flm>]) -> Result<(), String> {
        match content {
            [one] if element_of(one).name.as_str() == IMAGE_ELEMENT => Ok(()),
            _ => Err(String::from("exactly one image")),
        }
    }

    /// Returns the shown width of the one image of `content`, computed by
    /// [`shown_size`] from the image's options, its record in the table
    /// [`INFO`] and the magnification of the backend of `lw`
    /// ([`GraphicsRenderOptions::magnification_for`]), where it is known and
    /// is a physical length.
    fn content_properties(
        &self,
        content: &[NodeRef<'_, Flm>],
        lw: &dyn Lowerer,
    ) -> Result<ContentProperties, LowerError> {
        let mut properties = ContentProperties::default();
        let [image] = content else {
            return Err(LowerError::structure("a float's image content that is not one node"));
        };
        let options = image_options(image)?;
        let addr = lw.addr_of(image)?;
        let record = lw.get(INFO)?.and_then(|info| info.get(addr));
        let magnification = lw.option::<GraphicsRenderOptions>()?.magnification_for(lw.backend().as_str());
        let (width, _) = shown_size(&options, record, &magnification);
        properties.shown_width = width.and_then(PhysicalLength::new);
        Ok(properties)
    }

    /// The table of records [`INFO`] and the render options
    /// [`GraphicsRenderOptions`].
    fn content_properties_reads(&self) -> ContentPropertiesReads {
        ContentPropertiesReads::new().reads(INFO).option::<GraphicsRenderOptions>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stdlib::features::floats::INCLUDEGRAPHICS_HANDLER;

    #[test]
    fn the_handler_is_the_one_the_default_float_types_name() {
        assert_eq!(IncludeGraphicsContent.name(), HANDLER);
        assert_eq!(HANDLER, INCLUDEGRAPHICS_HANDLER);
    }

    #[test]
    fn no_content_is_refused() {
        assert_eq!(IncludeGraphicsContent.admit(&[]), Err(String::from("exactly one image")));
    }
}
