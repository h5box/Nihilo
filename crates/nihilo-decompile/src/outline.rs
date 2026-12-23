//! The shape of the board.

use crate::gerber::{Form, Image};

/// Area inside the largest closed line, in square millimetres.
pub fn largest_ring(_image: &Image) -> f64 {
    0.0
}

pub fn is_outline(image: &Image) -> bool {
    image.objects.iter().all(|o| matches!(o.form, Form::Stroke(..)))
}
