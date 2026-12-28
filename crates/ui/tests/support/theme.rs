//! A contrast theme of Windows, as `lazymkv-app-model`'s tests have it.

use lazymkv_app_model::colors::{Look, look};
use lazymkv_platform::look::SystemColors;

/// How the app looks with a dark contrast theme.
pub fn contrast_look() -> Look {
    look(Some(&SystemColors {
        window: (0, 0, 0),
        window_text: (255, 255, 255),
        hot_light: (255, 255, 0),
        highlight: (26, 235, 255),
        highlight_text: (0, 0, 0),
        gray_text: (63, 242, 63),
        button_face: (0, 0, 0),
        button_text: (255, 255, 255),
    }))
}
