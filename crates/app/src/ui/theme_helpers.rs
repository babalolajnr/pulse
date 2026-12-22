use gpui_kit::{Hsla, hsla};
use pulse_core::HttpMethod;

/// Distinct semantic accent color for each HTTP method badge.
pub fn method_color(method: HttpMethod) -> Hsla {
    match method {
        HttpMethod::Get => hsla(142.0 / 360.0, 0.71, 0.45, 1.0), // Emerald
        HttpMethod::Post => hsla(38.0 / 360.0, 0.92, 0.50, 1.0), // Amber
        HttpMethod::Put => hsla(217.0 / 360.0, 0.91, 0.60, 1.0), // Blue
        HttpMethod::Patch => hsla(271.0 / 360.0, 0.81, 0.60, 1.0), // Purple
        HttpMethod::Delete => hsla(0.0, 0.84, 0.60, 1.0),        // Red
        HttpMethod::Head => hsla(189.0 / 360.0, 0.85, 0.45, 1.0), // Cyan
        HttpMethod::Options => hsla(215.0 / 360.0, 0.20, 0.55, 1.0), // Slate
    }
}

/// Semantic status badge color based on HTTP status code class.
pub fn status_color(status: u16) -> Hsla {
    match status {
        200..=299 => hsla(142.0 / 360.0, 0.71, 0.45, 1.0), // Green
        300..=399 => hsla(217.0 / 360.0, 0.91, 0.60, 1.0), // Blue
        400..=499 => hsla(38.0 / 360.0, 0.92, 0.50, 1.0),  // Amber
        500..=599 => hsla(0.0, 0.84, 0.60, 1.0),           // Red
        _ => hsla(215.0 / 360.0, 0.20, 0.55, 1.0),         // Neutral
    }
}
