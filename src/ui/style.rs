//! Look and feel: icons, colours and reusable widget styles.

use crate::Message;
use iced::widget::{Text, button, container, row, text};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Shadow, Theme, border};

pub const ICON_FONT: Font = Font::with_name("lucide");
/// Bundled fonts (Geist, SIL Open Font License), so the app looks the
/// same on every system instead of depending on fontconfig fallbacks.
pub const SANS: Font = Font::with_name("Geist");
pub const BOLD: Font = Font {
    weight: iced::font::Weight::Semibold,
    ..SANS
};
pub const MONO: Font = Font::with_name("Geist Mono");

/// Lucide icons (https://lucide.dev, ISC licence) used in the app.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub enum Icon {
    Home,
    Updates,
    Search,
    Package,
    Cleanup,
    History,
    Console,
    Settings,
    Settings2,
    Newspaper,
    Globe,
    Bell,
    Key,
    Refresh,
    Trash,
    Download,
    Check,
    Close,
    Plus,
    Sparkles,
    Sun,
    Moon,
    Play,
    Undo,
    PackagePlus,
    PackageX,
    Disk,
    Info,
    Alert,
    Wand,
    Square,
    SquareCheck,
    Pencil,
    Zap,
    ChevronDown,
    ChevronRight,
    ChevronUp,
    ArrowUp,
    ArrowDown,
    Copy,
    Folder,
    Compass,
    Palette,
    Wrench,
    FileSearch,
    GitBranch,
    FileText,
    ShieldCheck,
    HeartPulse,
    Upload,
    BarChart,
    List,
    ExternalLink,
    Merge,
    Monitor,
    Image,
    ListTree,
    Brush,
    Gamepad,
    Chat,
    Code,
    Briefcase,
    PenTool,
    Terminal,
    AppWindow,
    Mouse,
    Music,
    Layers,
    Clock,
    Film,
    Boxes,
    CircleX,
    Grid,
    Hammer,
    Files,
    Import,
    Cpu,
    Shield,
}

impl Icon {
    pub fn char(self) -> char {
        let cp = match self {
            Icon::Home => 0xe0f5,
            Icon::Updates => 0xe07b,
            Icon::Search => 0xe151,
            Icon::Package => 0xe129,
            Icon::Cleanup => 0xe666,
            Icon::History => 0xe1f5,
            Icon::Console => 0xe20a,
            Icon::Settings => 0xe154,
            Icon::Settings2 => SETTINGS2,
            Icon::Newspaper => NEWSPAPER,
            Icon::Globe => GLOBE,
            Icon::Bell => BELL,
            Icon::Key => KEY,
            Icon::Refresh => 0xe145,
            Icon::Trash => 0xe18e,
            Icon::Download => 0xe0b2,
            Icon::Check => 0xe226,
            Icon::Close => 0xe1b2,
            Icon::Plus => 0xe13d,
            Icon::Sparkles => 0xe412,
            Icon::Sun => 0xe178,
            Icon::Moon => 0xe11e,
            Icon::Play => 0xe13c,
            Icon::Undo => 0xe2a1,
            Icon::PackagePlus => 0xe268,
            Icon::PackageX => 0xe26a,
            Icon::Disk => 0xe0ed,
            Icon::Info => 0xe0f9,
            Icon::Alert => 0xe193,
            Icon::Wand => 0xe357,
            Icon::Square => 0xe167,
            Icon::SquareCheck => 0xe559,
            Icon::Pencil => 0xe1f9,
            Icon::Zap => 0xe1b4,
            Icon::ChevronDown => 0xe06d,
            Icon::ChevronRight => 0xe06f,
            Icon::ChevronUp => 0xe070,
            Icon::ArrowUp => 0xe04a,
            Icon::ArrowDown => 0xe042,
            Icon::Copy => 0xe09e,
            Icon::Folder => 0xe247,
            Icon::Compass => 0xe09b,
            Icon::Palette => 0xe1dd,
            Icon::Wrench => 0xe1b1,
            Icon::FileSearch => 0xe0cb,
            Icon::GitBranch => 0xe0e2,
            Icon::FileText => 0xe0cc,
            Icon::ShieldCheck => 0xe1ff,
            Icon::HeartPulse => 0xe36e,
            Icon::Upload => 0xe19e,
            Icon::BarChart => 0xe2a3,
            Icon::List => 0xe106,
            Icon::ExternalLink => 0xe0b9,
            Icon::Merge => 0xe0e4,
            Icon::Monitor => 0xe11d,
            Icon::Image => 0xe0f6,
            Icon::ListTree => 0xe408,
            Icon::Brush => 0xe1d3,
            Icon::Gamepad => 0xe0df,
            Icon::Chat => 0xe116,
            Icon::Code => 0xe093,
            Icon::Briefcase => 0xe062,
            Icon::PenTool => 0xe131,
            Icon::Terminal => 0xe181,
            Icon::AppWindow => 0xe426,
            Icon::Mouse => 0xe11f,
            Icon::Music => 0xe34c,
            Icon::Layers => 0xe529,
            Icon::Clock => 0xe250,
            Icon::Film => 0xe0d0,
            Icon::Boxes => 0xe2d0,
            Icon::CircleX => 0xe084,
            Icon::Grid => 0xe0ff,
            Icon::Hammer => 0xe0ec,
            Icon::Files => 0xe0cf,
            Icon::Import => 0xe22f,
            Icon::Cpu => 0xe0a9,
            Icon::Shield => 0xe158,
        };
        char::from_u32(cp).unwrap_or('?')
    }
}

pub fn icon<'a>(i: Icon) -> Text<'a> {
    text(i.char().to_string())
        .font(ICON_FONT)
        .size(16)
        .line_height(1.0)
}

/// A button with an icon and a label.
pub fn icon_button<'a>(i: Icon, label: &'a str) -> button::Button<'a, Message> {
    button(
        row![icon(i), text(label).size(14)]
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .padding([8, 14])
}

/// A small square icon-only button.
pub fn icon_only<'a>(i: Icon) -> button::Button<'a, Message> {
    button(icon(i).size(15)).padding(7).style(ghost)
}

// ---------------------------------------------------------------- colours

pub fn is_dark(t: &Theme) -> bool {
    t.extended_palette().is_dark
}

/// Slightly raised surface (cards, panels).
pub fn surface(t: &Theme) -> Color {
    if is_dark(t) {
        Color::from_rgb8(0x1d, 0x1f, 0x27)
    } else {
        Color::WHITE
    }
}

/// Sidebar background.
pub fn sidebar_bg(t: &Theme) -> Color {
    if is_dark(t) {
        Color::from_rgb8(0x10, 0x11, 0x16)
    } else {
        Color::from_rgb8(0xec, 0xee, 0xf4)
    }
}

pub fn hairline(t: &Theme) -> Color {
    // Opaque, so overlapping edges and corners don't render darker.
    if is_dark(t) {
        Color::from_rgb8(0x2e, 0x31, 0x3c)
    } else {
        Color::from_rgb8(0xdc, 0xdf, 0xe7)
    }
}

/// Stronger edge for inputs and controls.
pub fn edge(t: &Theme) -> Color {
    if is_dark(t) {
        Color::from_rgb8(0x3a, 0x3e, 0x4b)
    } else {
        Color::from_rgb8(0xc9, 0xcd, 0xd8)
    }
}

pub fn muted_color(t: &Theme) -> Color {
    t.palette().text.scale_alpha(0.58)
}

pub fn warn_color(t: &Theme) -> Color {
    if is_dark(t) {
        Color::from_rgb8(0xfb, 0xbf, 0x24)
    } else {
        Color::from_rgb8(0xb4, 0x53, 0x09)
    }
}

// ---------------------------------------------------------------- text styles

pub fn muted(t: &Theme) -> text::Style {
    text::Style {
        color: Some(muted_color(t)),
    }
}

pub fn error(t: &Theme) -> text::Style {
    text::Style {
        color: Some(t.palette().danger),
    }
}

pub fn warn(t: &Theme) -> text::Style {
    text::Style {
        color: Some(warn_color(t)),
    }
}

pub fn accent_text(t: &Theme) -> text::Style {
    text::Style {
        color: Some(t.palette().primary),
    }
}

pub fn success(t: &Theme) -> text::Style {
    text::Style {
        color: Some(t.palette().success),
    }
}

// ---------------------------------------------------------------- containers

pub fn card_style(t: &Theme) -> container::Style {
    container::Style {
        background: Some(surface(t).into()),
        border: Border {
            color: hairline(t),
            width: 1.0,
            radius: 12.0.into(),
        },
        ..Default::default()
    }
}

pub fn card<'a>(content: impl Into<Element<'a, Message>>) -> container::Container<'a, Message> {
    container(content)
        .padding(18)
        .width(Length::Fill)
        .style(card_style)
}

/// A softly tinted box used for notes and banners.
pub fn tinted(color: fn(&Theme) -> Color) -> impl Fn(&Theme) -> container::Style {
    move |t: &Theme| container::Style {
        background: Some(color(t).scale_alpha(0.12).into()),
        border: border::rounded(10),
        text_color: Some(color(t)),
        ..Default::default()
    }
}

pub fn accent_of(t: &Theme) -> Color {
    t.palette().primary
}
pub fn success_of(t: &Theme) -> Color {
    t.palette().success
}
pub fn danger_of(t: &Theme) -> Color {
    t.palette().danger
}

pub fn pill<'a>(label: &'a str, color: fn(&Theme) -> Color) -> Element<'a, Message> {
    container(text(label).size(11))
        .padding([2, 8])
        .style(move |t: &Theme| container::Style {
            background: Some(color(t).scale_alpha(0.16).into()),
            text_color: Some(color(t)),
            border: border::rounded(20),
            ..Default::default()
        })
        .into()
}

pub fn badge<'a>(n: usize) -> Element<'a, Message> {
    container(text(n.to_string()).size(11).font(BOLD))
        .padding([1, 7])
        .style(|t: &Theme| container::Style {
            background: Some(t.palette().primary.into()),
            text_color: Some(Color::WHITE),
            border: border::rounded(20),
            ..Default::default()
        })
        .into()
}

pub fn mono_box(t: &Theme) -> container::Style {
    container::Style {
        background: Some(
            if is_dark(t) {
                Color::from_rgb8(0x0d, 0x0e, 0x12)
            } else {
                Color::from_rgb8(0xf0, 0xf1, 0xf5)
            }
            .into(),
        ),
        border: Border {
            color: hairline(t),
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

// ---------------------------------------------------------------- buttons

fn base_button(bg: Option<Color>, fg: Color, radius: f32) -> button::Style {
    button::Style {
        background: bg.map(Background::Color),
        text_color: fg,
        border: border::rounded(radius),
        shadow: Shadow::default(),
    }
}

pub fn primary(t: &Theme, s: button::Status) -> button::Style {
    let c = t.palette().primary;
    let bg = match s {
        button::Status::Hovered => lighten(c, 0.08),
        button::Status::Pressed => darken(c, 0.08),
        button::Status::Disabled => c.scale_alpha(0.35),
        _ => c,
    };
    let fg = if s == button::Status::Disabled {
        Color::WHITE.scale_alpha(0.6)
    } else {
        Color::WHITE
    };
    base_button(Some(bg), fg, 8.0)
}

pub fn secondary(t: &Theme, s: button::Status) -> button::Style {
    let text = t.palette().text;
    let base = if is_dark(t) {
        Color::from_rgba8(0xff, 0xff, 0xff, 0.07)
    } else {
        Color::from_rgba8(0, 0, 0, 0.06)
    };
    let bg = match s {
        button::Status::Hovered => base.scale_alpha(1.8),
        button::Status::Pressed => base.scale_alpha(2.4),
        _ => base,
    };
    let fg = if s == button::Status::Disabled {
        text.scale_alpha(0.35)
    } else {
        text
    };
    base_button(Some(bg), fg, 8.0)
}

pub fn danger(t: &Theme, s: button::Status) -> button::Style {
    let c = t.palette().danger;
    let (bg, fg) = match s {
        button::Status::Hovered => (c, Color::WHITE),
        button::Status::Pressed => (darken(c, 0.1), Color::WHITE),
        button::Status::Disabled => (c.scale_alpha(0.08), c.scale_alpha(0.4)),
        _ => (c.scale_alpha(0.14), c),
    };
    base_button(Some(bg), fg, 8.0)
}

pub fn ghost(t: &Theme, s: button::Status) -> button::Style {
    let text = t.palette().text;
    let bg = match s {
        button::Status::Hovered => Some(text.scale_alpha(0.07)),
        button::Status::Pressed => Some(text.scale_alpha(0.12)),
        _ => None,
    };
    let fg = if s == button::Status::Disabled {
        text.scale_alpha(0.35)
    } else {
        text.scale_alpha(0.85)
    };
    base_button(bg, fg, 8.0)
}

pub fn nav(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |t: &Theme, s: button::Status| {
        let accent = t.palette().primary;
        if active {
            base_button(Some(accent.scale_alpha(0.16)), accent, 8.0)
        } else {
            ghost(t, s)
        }
    }
}

/// A list row that can be selected.
pub fn list_row(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |t: &Theme, s: button::Status| {
        let accent = t.palette().primary;
        let text = t.palette().text;
        let bg = if selected {
            Some(accent.scale_alpha(0.13))
        } else {
            match s {
                button::Status::Hovered => Some(text.scale_alpha(0.05)),
                button::Status::Pressed => Some(text.scale_alpha(0.09)),
                _ => None,
            }
        };
        base_button(bg, text, 8.0)
    }
}

/// Segmented-control tab.
pub fn segment(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |t: &Theme, s: button::Status| {
        if active {
            let mut st = base_button(Some(surface(t)), t.palette().text, 7.0);
            st.border = Border {
                color: hairline(t),
                width: 1.0,
                radius: 7.0.into(),
            };
            st
        } else {
            let mut st = ghost(t, s);
            st.text_color = muted_color(t);
            st
        }
    }
}

pub fn segment_track(t: &Theme) -> container::Style {
    container::Style {
        background: Some(sidebar_bg(t).into()),
        border: Border {
            color: hairline(t),
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

/// A colour swatch for the accent picker.
pub fn swatch(color: Color, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |t: &Theme, _s: button::Status| button::Style {
        background: Some(color.into()),
        text_color: Color::WHITE,
        border: Border {
            color: if active {
                t.palette().text
            } else {
                Color::TRANSPARENT
            },
            width: 2.0,
            radius: 20.0.into(),
        },
        shadow: Shadow::default(),
    }
}

fn lighten(c: Color, a: f32) -> Color {
    Color::from_rgb((c.r + a).min(1.0), (c.g + a).min(1.0), (c.b + a).min(1.0))
}

fn darken(c: Color, a: f32) -> Color {
    Color::from_rgb((c.r - a).max(0.0), (c.g - a).max(0.0), (c.b - a).max(0.0))
}

/// Dropdowns that match the rest of the app.
pub fn dropdown(t: &Theme, s: iced::widget::pick_list::Status) -> iced::widget::pick_list::Style {
    let text = t.palette().text;
    let hovered = matches!(
        s,
        iced::widget::pick_list::Status::Hovered | iced::widget::pick_list::Status::Opened
    );
    iced::widget::pick_list::Style {
        text_color: text,
        placeholder_color: muted_color(t),
        handle_color: muted_color(t),
        background: surface(t).into(),
        border: Border {
            color: if hovered {
                t.palette().primary.scale_alpha(0.6)
            } else {
                hairline(t)
            },
            width: 1.0,
            radius: 8.0.into(),
        },
    }
}

/// Lucide chevron for pick_list handles, so they match the rest of the icons.
pub fn chevron() -> iced::widget::pick_list::Handle<Font> {
    iced::widget::pick_list::Handle::Static(iced::widget::pick_list::Icon {
        font: ICON_FONT,
        code_point: Icon::ChevronDown.char(),
        size: Some(iced::Pixels(13.0)),
        line_height: iced::widget::text::LineHeight::Relative(1.0),
        shaping: iced::widget::text::Shaping::Basic,
    })
}

/// The list that opens under a dropdown: rounded, same surface and edge.
pub fn dropdown_menu(t: &Theme) -> iced::overlay::menu::Style {
    let text = t.palette().text;
    iced::overlay::menu::Style {
        background: surface(t).into(),
        border: Border {
            color: hairline(t),
            width: 1.0,
            radius: 8.0.into(),
        },
        text_color: text,
        selected_text_color: text,
        selected_background: t.palette().primary.scale_alpha(0.16).into(),
    }
}

/// The trigger of a hand-made dropdown (looks like a pick_list).
pub fn dropdown_button(open: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |t: &Theme, s: button::Status| {
        let hot = open || matches!(s, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(surface(t))),
            text_color: t.palette().text,
            border: Border {
                color: if hot {
                    t.palette().primary.scale_alpha(0.6)
                } else {
                    hairline(t)
                },
                width: 1.0,
                radius: 8.0.into(),
            },
            shadow: Shadow::default(),
        }
    }
}

/// The open list of a hand-made dropdown.
pub fn dropdown_panel(t: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(surface(t))),
        border: Border {
            color: hairline(t),
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

/// Text inputs: solid edge, accent edge when focused.
pub fn input(t: &Theme, s: iced::widget::text_input::Status) -> iced::widget::text_input::Style {
    use iced::widget::text_input::Status;
    let focused = matches!(s, Status::Focused);
    let hovered = matches!(s, Status::Hovered);
    iced::widget::text_input::Style {
        background: surface(t).into(),
        border: Border {
            color: if focused {
                t.palette().primary
            } else if hovered {
                muted_color(t)
            } else {
                edge(t)
            },
            width: 1.0,
            radius: 8.0.into(),
        },
        icon: muted_color(t),
        placeholder: muted_color(t),
        value: t.palette().text,
        selection: t.palette().primary.scale_alpha(0.35),
    }
}

/// Borderless input used inside a search "pill".
pub fn bare_input(
    t: &Theme,
    s: iced::widget::text_input::Status,
) -> iced::widget::text_input::Style {
    let mut st = input(t, s);
    st.border.width = 0.0;
    st.background = Color::TRANSPARENT.into();
    st
}

/// Toggle switch: solid track, no outlines (outlines alias badly when small).
pub fn switch(t: &Theme, s: iced::widget::toggler::Status) -> iced::widget::toggler::Style {
    use iced::widget::toggler::Status;
    let (on, hovered) = match s {
        Status::Active { is_toggled } => (is_toggled, false),
        Status::Hovered { is_toggled } => (is_toggled, true),
        Status::Disabled => (false, false),
    };
    let off_track = if is_dark(t) {
        Color::from_rgb8(0x3a, 0x3e, 0x4b)
    } else {
        Color::from_rgb8(0xc9, 0xcd, 0xd8)
    };
    let track = if on { t.palette().primary } else { off_track };
    iced::widget::toggler::Style {
        background: if hovered { lighten(track, 0.05) } else { track },
        background_border_width: 0.0,
        background_border_color: Color::TRANSPARENT,
        foreground: Color::WHITE,
        foreground_border_width: 0.0,
        foreground_border_color: Color::TRANSPARENT,
    }
}

/// Checkboxes: rounded, solid accent when checked.
pub fn tick(t: &Theme, s: iced::widget::checkbox::Status) -> iced::widget::checkbox::Style {
    use iced::widget::checkbox::Status;
    let (checked, hovered) = match s {
        Status::Active { is_checked } => (is_checked, false),
        Status::Hovered { is_checked } => (is_checked, true),
        Status::Disabled { is_checked } => (is_checked, false),
    };
    let accent = t.palette().primary;
    iced::widget::checkbox::Style {
        background: if checked {
            accent.into()
        } else {
            surface(t).into()
        },
        icon_color: Color::WHITE,
        border: Border {
            color: if checked {
                accent
            } else if hovered {
                muted_color(t)
            } else {
                edge(t)
            },
            width: 1.5,
            radius: 5.0.into(),
        },
        text_color: None,
    }
}

/// Scrollable area with a thin, rounded scrollbar that only shows a thumb.
pub fn scroll<'a>(
    content: impl Into<Element<'a, Message>>,
) -> iced::widget::Scrollable<'a, Message> {
    use iced::widget::scrollable::{Direction, Scrollbar};
    iced::widget::scrollable(content)
        .direction(Direction::Vertical(
            Scrollbar::new().width(6).scroller_width(6).margin(2),
        ))
        .style(scrollbar)
}

pub fn scrollbar(
    t: &Theme,
    s: iced::widget::scrollable::Status,
) -> iced::widget::scrollable::Style {
    use iced::widget::scrollable::{Rail, Scroller, Status, Style};
    let active = matches!(s, Status::Dragged { .. })
        || matches!(
            s,
            Status::Hovered {
                is_vertical_scrollbar_hovered: true,
                ..
            }
        );
    let rail = Rail {
        background: None,
        border: Border::default(),
        scroller: Scroller {
            color: if active { muted_color(t) } else { edge(t) },
            border: border::rounded(3),
        },
    };
    Style {
        container: container::Style::default(),
        vertical_rail: rail,
        horizontal_rail: rail,
        gap: None,
    }
}

/// Progress bar look.
pub fn bar_style(t: &Theme) -> iced::widget::progress_bar::Style {
    iced::widget::progress_bar::Style {
        background: edge(t).into(),
        bar: t.palette().primary.into(),
        border: border::rounded(3),
    }
}
const SETTINGS2: u32 = 0xe29a;
const NEWSPAPER: u32 = 0xe348;
const GLOBE: u32 = 0xe0e8;
const BELL: u32 = 0xe059;
const KEY: u32 = 0xe4a3;
