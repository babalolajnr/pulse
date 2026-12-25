use gpui_kit::component::Theme;
use gpui_kit::{Hsla, Rgba};
use pulse_core::HttpMethod;

/// Method colors follow the theme's base semantic palette.
pub fn method_color(method: HttpMethod, theme: &Theme) -> Hsla {
    let color = match method {
        HttpMethod::Get => theme.green,
        HttpMethod::Post => theme.yellow,
        HttpMethod::Put => theme.blue,
        HttpMethod::Patch => theme.magenta,
        HttpMethod::Delete => theme.red,
        HttpMethod::Head => theme.cyan,
        HttpMethod::Options => theme.muted_foreground,
    };
    readable(color, theme)
}

/// Status colors use the same palette as the request methods.
pub fn status_color(status: u16, theme: &Theme) -> Hsla {
    let color = match status {
        200..=299 => theme.green,
        300..=399 => theme.blue,
        400..=499 => theme.yellow,
        500..=599 => theme.red,
        _ => theme.muted_foreground,
    };
    readable(color, theme)
}

fn readable(mut color: Hsla, theme: &Theme) -> Hsla {
    let background = luminance(theme.background);
    let sidebar = luminance(theme.sidebar);
    let lighten = background < 0.18;
    // Maintain readable text over both the pane and the navigation surfaces.
    for _ in 0..34 {
        let foreground = luminance(color);
        if contrast(foreground, background) >= 4.5 && contrast(foreground, sidebar) >= 4.5 {
            break;
        }
        color.l = if lighten {
            (color.l + 0.025).min(1.0)
        } else {
            (color.l - 0.025).max(0.0)
        };
    }
    color
}

fn luminance(color: Hsla) -> f32 {
    let color = Rgba::from(color);
    let linear = |channel: f32| {
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

fn contrast(a: f32, b: f32) -> f32 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
