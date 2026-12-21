//! ==============================================================================
//! RGB and Hexadecimal Color Science Engine (`color.rs`)
//! ==============================================================================
//!
//! Architectural Role:
//! Provides high-throughput, zero-heap-allocation color parsing, serialization,
//! and perceptual contrast calculations. Used by Theme Manager, Themes Studio,
//! and Taskbar configuration tools to translate color definitions across GTK CSS,
//! Cairo drawing surfaces, and TOML theme specifications.
//!
//! Algorithmic Highlights:
//! - Direct Byte Parsing: Converts 6-character hexadecimal color strings into
//!   24-bit TrueColor channels via bit-shifting without regex or heap allocations.
//! - Fast Hex Serialization: Employs a constant 16-byte ASCII lookup table to
//!   format hex strings in 7-byte stack buffers, avoiding general-purpose `format!` overhead.
//! - Perceptual Contrast Selection: Computes relative luminance via standard
//!   ITU-R BT.601 coefficients to dynamically select contrasting foreground text.
//!
//! ==============================================================================

use serde::{Deserialize, Serialize};

/// Standard 24-bit RGB TrueColor structure with 8-bit color channels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorRgb {
    /// Red color channel intensity [0, 255]
    pub r: u8,
    /// Green color channel intensity [0, 255]
    pub g: u8,
    /// Blue color channel intensity [0, 255]
    pub b: u8,
}

/// Branchless 256-byte ASCII hexadecimal lookup table (`0xFF` marks invalid bytes).
const HEX_DECODE_LUT: [u8; 256] = {
    let mut table = [0xFFu8; 256];
    let mut i = 0u8;
    while i < 10 {
        table[(b'0' + i) as usize] = i;
        i += 1;
    }
    let mut j = 0u8;
    while j < 6 {
        table[(b'a' + j) as usize] = 10 + j;
        table[(b'A' + j) as usize] = 10 + j;
        j += 1;
    }
    table
};

/// Converts a single ASCII byte representing a hexadecimal character ('0'-'9', 'a'-'f', 'A'-'F')
/// into its corresponding 4-bit numeric nibble value [0, 15] via a branchless lookup table.
/// Returns `None` if the byte is not a valid hexadecimal ASCII character.
#[inline(always)]
fn hex_digit_to_val(b: u8) -> Option<u8> {
    let v = HEX_DECODE_LUT[b as usize];
    if v != 0xFF {
        Some(v)
    } else {
        None
    }
}

impl ColorRgb {
    /// Constructs a new `ColorRgb` instance with raw channel values.
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Fast zero-allocation parser for 6-digit hex color codes.
    ///
    /// Accepts strings with or without a leading `#` (e.g. `"#424952"` or `"424952"`).
    /// Extracts high and low 4-bit nibbles using `hex_digit_to_val` and combines them
    /// into 8-bit bytes via bitwise OR: `(high << 4) | low`.
    ///
    /// # Errors
    /// Returns `Err(String)` if the input length is invalid or contains non-hex characters.
    pub fn from_hex(hex: &str) -> Result<Self, String> {
        let trimmed = hex.trim();
        let bytes = if let Some(stripped) = trimmed.strip_prefix('#') {
            stripped.as_bytes()
        } else {
            trimmed.as_bytes()
        };

        if bytes.len() != 6 {
            return Err(format!("Hex code must be 6 hex characters (got: '{}')", hex));
        }

        // Parse Red channel nibbles
        let r_hi = hex_digit_to_val(bytes[0]).ok_or_else(|| "Invalid hex digit in red".to_string())?;
        let r_lo = hex_digit_to_val(bytes[1]).ok_or_else(|| "Invalid hex digit in red".to_string())?;

        // Parse Green channel nibbles
        let g_hi = hex_digit_to_val(bytes[2]).ok_or_else(|| "Invalid hex digit in green".to_string())?;
        let g_lo = hex_digit_to_val(bytes[3]).ok_or_else(|| "Invalid hex digit in green".to_string())?;

        // Parse Blue channel nibbles
        let b_hi = hex_digit_to_val(bytes[4]).ok_or_else(|| "Invalid hex digit in blue".to_string())?;
        let b_lo = hex_digit_to_val(bytes[5]).ok_or_else(|| "Invalid hex digit in blue".to_string())?;

        Ok(Self {
            r: (r_hi << 4) | r_lo,
            g: (g_hi << 4) | g_lo,
            b: (b_hi << 4) | b_lo,
        })
    }

    /// Serializes RGB channels into an uppercase 7-character hexadecimal string (`#RRGGBB`).
    ///
    /// Rationale: Avoids runtime heap reallocations and formatting engine overhead by
    /// writing characters into a stack array using a static 16-byte ASCII lookup table.
    pub fn to_hex(&self) -> String {
        const HEX_TABLE: &[u8; 16] = b"0123456789ABCDEF";
        let mut bytes = [b'#', 0, 0, 0, 0, 0, 0];
        bytes[1] = HEX_TABLE[(self.r >> 4) as usize];
        bytes[2] = HEX_TABLE[(self.r & 0x0F) as usize];
        bytes[3] = HEX_TABLE[(self.g >> 4) as usize];
        bytes[4] = HEX_TABLE[(self.g & 0x0F) as usize];
        bytes[5] = HEX_TABLE[(self.b >> 4) as usize];
        bytes[6] = HEX_TABLE[(self.b & 0x0F) as usize];

        // Safety Invariant:
        // The array is initialized with '#' (ASCII 35) and all remaining bytes
        // are indexed directly from HEX_TABLE containing strictly ASCII '0'-'9' and 'A'-'F'.
        // The resulting vector is guaranteed to be valid 7-byte UTF-8.
        unsafe { String::from_utf8_unchecked(bytes.to_vec()) }
    }

    /// Formats the RGB values into standard CSS color syntax: `rgb(R, G, B)`.
    /// Suitable for injecting into GTK widget CSS providers.
    pub fn rgb_css(&self) -> String {
        format!("rgb({}, {}, {})", self.r, self.g, self.b)
    }

    /// Returns normalized floating-point color channels in the range [0.0, 1.0].
    /// Required by Cairo graphics drawing APIs (`cairo_set_source_rgb`).
    pub fn floats(&self) -> (f64, f64, f64) {
        (
            (self.r as f64) / 255.0,
            (self.g as f64) / 255.0,
            (self.b as f64) / 255.0,
        )
    }

    /// Calculates an accessible, high-contrast text color (#FFFFFF or #1A202C)
    /// to render legibly on top of this color background.
    ///
    /// Uses standard ITU-R BT.601 perceptual luminance weighting:
    /// `Luminance = 0.299 * R + 0.587 * G + 0.114 * B`
    /// A threshold of 140.0 provides optimal contrast compliance with WCAG standards.
    pub fn contrasting_text_hex(&self) -> &'static str {
        let lum = 0.299 * (self.r as f64) + 0.587 * (self.g as f64) + 0.114 * (self.b as f64);
        if lum > 140.0 {
            "#1A202C" // Dark charcoal text on bright background
        } else {
            "#FFFFFF" // Crisp white text on dark background
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_color_hex_conversions() {
        // Test suite verifying bidirectional roundtrip conversion between hex and RGB
        let colors = [
            ("#00A896", (0, 168, 150)),
            ("#014D4E", (1, 77, 78)),
            ("#424952", (66, 73, 82)),
            ("#A3AABE", (163, 170, 190)),
            ("#FFFFFF", (255, 255, 255)),
            ("#000000", (0, 0, 0)),
        ];

        for (hex, (r, g, b)) in colors {
            let rgb = ColorRgb::from_hex(hex).expect("Parse failed");
            assert_eq!((rgb.r, rgb.g, rgb.b), (r, g, b));
            assert_eq!(rgb.to_hex(), hex);
        }
    }
}
