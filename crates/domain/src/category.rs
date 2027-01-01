use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub const MINIMUM_CONTRAST_RATIO: f64 = 4.5;

pub const SUBSCRIPTION_FAMILY_PARENT_NAMES: [&str; 5] = [
    "SUBSCRIPTION",
    "SALARY",
    "SALARIO",
    "OTHER",
    "OTHER INCOME",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TextColourMode {
    #[default]
    Automatic,
    Manual,
}

impl TextColourMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Manual => "manual",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "automatic" => Some(Self::Automatic),
            "manual" => Some(Self::Manual),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CategoryMergeOutcome {
    Eligible,
    Conflict,
    Noop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CategoryMergeRowAction {
    Transfer,
    Collapse,
    Conflict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CategoryMergeApplyStatus {
    Applied,
    Rejected,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContrastAssessment {
    pub background: String,
    pub foreground: String,
    pub ratio: f64,
    pub minimum_ratio: f64,
    pub suggested_foreground: String,
}

impl ContrastAssessment {
    #[must_use]
    pub fn passing(&self) -> bool {
        self.ratio >= self.minimum_ratio
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColourContrastError {
    InvalidHex,
    ManualTextColourRequired,
    InsufficientContrast,
}

#[must_use]
pub fn is_subscription_family_parent_name(name: &str) -> bool {
    let upper = name.trim().to_ascii_uppercase();
    SUBSCRIPTION_FAMILY_PARENT_NAMES.contains(&upper.as_str())
}

pub fn normalize_hex_colour(raw: &str) -> Result<String, ColourContrastError> {
    let trimmed = raw.trim();
    let hex_digits = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if !matches!(hex_digits.len(), 3 | 6) || !hex_digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ColourContrastError::InvalidHex);
    }

    let lower = hex_digits.to_ascii_lowercase();
    if lower.len() == 3 {
        let mut expanded = String::with_capacity(7);
        expanded.push('#');
        for ch in lower.chars() {
            expanded.push(ch);
            expanded.push(ch);
        }
        Ok(expanded)
    } else {
        Ok(format!("#{lower}"))
    }
}

fn linearize_channel(byte_val: u8) -> f64 {
    let c = f64::from(byte_val) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn relative_luminance(normalized_hex: &str) -> Result<f64, ColourContrastError> {
    let norm = normalize_hex_colour(normalized_hex)?;
    let r = u8::from_str_radix(&norm[1..3], 16).map_err(|_| ColourContrastError::InvalidHex)?;
    let g = u8::from_str_radix(&norm[3..5], 16).map_err(|_| ColourContrastError::InvalidHex)?;
    let b = u8::from_str_radix(&norm[5..7], 16).map_err(|_| ColourContrastError::InvalidHex)?;
    Ok((0.2126 * linearize_channel(r))
        + (0.7152 * linearize_channel(g))
        + (0.0722 * linearize_channel(b)))
}

pub fn contrast_ratio(first: &str, second: &str) -> Result<f64, ColourContrastError> {
    let l1 = relative_luminance(first)?;
    let l2 = relative_luminance(second)?;
    let (lighter, darker) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    Ok((lighter + 0.05) / (darker + 0.05))
}

pub fn automatic_foreground(background: &str) -> Result<String, ColourContrastError> {
    let black_ratio = contrast_ratio(background, "#000000")?;
    let white_ratio = contrast_ratio(background, "#ffffff")?;
    Ok(if black_ratio >= white_ratio {
        "#000000".to_owned()
    } else {
        "#ffffff".to_owned()
    })
}

pub fn assess_contrast(
    background: &str,
    mode: TextColourMode,
    manual_text_colour: Option<&str>,
) -> Result<ContrastAssessment, ColourContrastError> {
    let norm_bg = normalize_hex_colour(background)?;
    let suggested = automatic_foreground(&norm_bg)?;
    let fg = match mode {
        TextColourMode::Automatic => suggested.clone(),
        TextColourMode::Manual => {
            let raw_fg = manual_text_colour
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or(ColourContrastError::ManualTextColourRequired)?;
            normalize_hex_colour(raw_fg)?
        }
    };
    let ratio = contrast_ratio(&norm_bg, &fg)?;
    let assessment = ContrastAssessment {
        background: norm_bg,
        foreground: fg,
        ratio,
        minimum_ratio: MINIMUM_CONTRAST_RATIO,
        suggested_foreground: suggested,
    };
    if mode == TextColourMode::Manual && !assessment.passing() {
        return Err(ColourContrastError::InsufficientContrast);
    }
    Ok(assessment)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_hex_and_validates_wcag_contrast_ratios() {
        assert_eq!(normalize_hex_colour("abc").unwrap(), "#aabbcc");
        assert_eq!(normalize_hex_colour(" #0F172A ").unwrap(), "#0f172a");
        assert_eq!(normalize_hex_colour("zzzzzz"), Err(ColourContrastError::InvalidHex));

        let dark_bg = assess_contrast("#0f172a", TextColourMode::Automatic, None).unwrap();
        assert_eq!(dark_bg.foreground, "#ffffff");
        assert!(dark_bg.ratio > 15.0);

        let light_bg = assess_contrast("#f1f5f9", TextColourMode::Automatic, None).unwrap();
        assert_eq!(light_bg.foreground, "#000000");

        let bad_manual = assess_contrast("#ffffff", TextColourMode::Manual, Some("#fefefe"));
        assert_eq!(bad_manual, Err(ColourContrastError::InsufficientContrast));

        let good_manual = assess_contrast("#ffffff", TextColourMode::Manual, Some("#111827")).unwrap();
        assert!(good_manual.passing());
    }

    #[test]
    fn recognizes_subscription_family_builtin_parents() {
        assert!(is_subscription_family_parent_name("SUBSCRIPTION"));
        assert!(is_subscription_family_parent_name("salary"));
        assert!(!is_subscription_family_parent_name("EXCHANGE"));
    }
}
