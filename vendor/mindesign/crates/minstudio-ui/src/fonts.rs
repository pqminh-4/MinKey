use iced::Font;
use iced::font::{Family, Stretch, Style, Weight};

// Embedded MinStudio Typography Suite (Vietnamese Diacritics & Tabular Numerics Ready)
// Core 5 faces used by MinStudio shells are always embedded; enable feature `all-fonts`
// to also bundle the 6 extended weights (+1.32 MiB).
#[cfg(feature = "all-fonts")]
pub const BE_VIETNAM_PRO_REGULAR: &[u8] =
    include_bytes!("../../../assets/fonts/BeVietnamPro-Regular.ttf");
#[cfg(feature = "all-fonts")]
pub const BE_VIETNAM_PRO_MEDIUM: &[u8] =
    include_bytes!("../../../assets/fonts/BeVietnamPro-Medium.ttf");
pub const BE_VIETNAM_PRO_SEMIBOLD: &[u8] =
    include_bytes!("../../../assets/fonts/BeVietnamPro-SemiBold.ttf");
#[cfg(feature = "all-fonts")]
pub const BE_VIETNAM_PRO_BOLD: &[u8] =
    include_bytes!("../../../assets/fonts/BeVietnamPro-Bold.ttf");

pub const INTER_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
pub const INTER_MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/Inter-Medium.ttf");
pub const INTER_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf");
#[cfg(feature = "all-fonts")]
pub const INTER_BOLD: &[u8] = include_bytes!("../../../assets/fonts/Inter-Bold.ttf");

#[cfg(feature = "all-fonts")]
pub const JETBRAINS_MONO_REGULAR: &[u8] =
    include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");
pub const JETBRAINS_MONO_MEDIUM: &[u8] =
    include_bytes!("../../../assets/fonts/JetBrainsMono-Medium.ttf");
#[cfg(feature = "all-fonts")]
pub const JETBRAINS_MONO_BOLD: &[u8] =
    include_bytes!("../../../assets/fonts/JetBrainsMono-Bold.ttf");

#[cfg(feature = "all-fonts")]
pub const ALL_FONT_BYTES: &[&[u8]] = &[
    BE_VIETNAM_PRO_REGULAR,
    BE_VIETNAM_PRO_MEDIUM,
    BE_VIETNAM_PRO_SEMIBOLD,
    BE_VIETNAM_PRO_BOLD,
    INTER_REGULAR,
    INTER_MEDIUM,
    INTER_SEMIBOLD,
    INTER_BOLD,
    JETBRAINS_MONO_REGULAR,
    JETBRAINS_MONO_MEDIUM,
    JETBRAINS_MONO_BOLD,
];

#[cfg(not(feature = "all-fonts"))]
pub const ALL_FONT_BYTES: &[&[u8]] = &[
    BE_VIETNAM_PRO_SEMIBOLD,
    INTER_REGULAR,
    INTER_MEDIUM,
    INTER_SEMIBOLD,
    JETBRAINS_MONO_MEDIUM,
];

pub const DISPLAY_SEMIBOLD: Font = Font {
    family: Family::Name("Be Vietnam Pro"),
    weight: Weight::Semibold,
    stretch: Stretch::Normal,
    style: Style::Normal,
};

pub const DISPLAY_BOLD: Font = Font {
    family: Family::Name("Be Vietnam Pro"),
    weight: Weight::Bold,
    stretch: Stretch::Normal,
    style: Style::Normal,
};

pub const UI_REGULAR: Font = Font {
    family: Family::Name("Inter"),
    weight: Weight::Normal,
    stretch: Stretch::Normal,
    style: Style::Normal,
};

pub const UI_MEDIUM: Font = Font {
    family: Family::Name("Inter"),
    weight: Weight::Medium,
    stretch: Stretch::Normal,
    style: Style::Normal,
};

pub const UI_SEMIBOLD: Font = Font {
    family: Family::Name("Inter"),
    weight: Weight::Semibold,
    stretch: Stretch::Normal,
    style: Style::Normal,
};

pub const MONO_REGULAR: Font = Font {
    family: Family::Name("JetBrains Mono"),
    weight: Weight::Normal,
    stretch: Stretch::Normal,
    style: Style::Normal,
};

pub const MONO_MEDIUM: Font = Font {
    family: Family::Name("JetBrains Mono"),
    weight: Weight::Medium,
    stretch: Stretch::Normal,
    style: Style::Normal,
};

pub const MONO_BOLD: Font = Font {
    family: Family::Name("JetBrains Mono"),
    weight: Weight::Bold,
    stretch: Stretch::Normal,
    style: Style::Normal,
};
