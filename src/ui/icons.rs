//! A 24-point icon grid, tinted by the native SVG view.
use nsh_core::{element::ImageSrc, prelude::*};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Play,
    Photo,
    Left,
    X,
    Home,
    Search,
    ZoomIn,
    ZoomOut,
    Bookmark,
    Bell,
    Mail,
    Reply,
    Repost,
    Heart,
    Stats,
    Share,
    Plus,
    Close,
    Back,
    More,
    Sliders,
    User,
    Check,
    Badge,
    Link,
    Moon,
    Mute,
    Right,
}

impl Icon {
    fn path(self) -> &'static str {
        match self {
            Self::Play => "M7 3.5L21 12L7 20.5Z",
            Self::Photo => {
                "M5 3.5H19Q21 3.5 21 5.5V18.5Q21 20.5 19 20.5H5Q3 20.5 3 18.5V5.5Q3 3.5 5 3.5ZM3 16L8.5 11L12 14.5L15.5 11L21 16M17 8A1.5 1.5 0 1 1 14 8A1.5 1.5 0 1 1 17 8"
            }
            Self::Left => "M15 5L8 12L15 19",
            Self::X => {
                "M1 1.75H7.9L13.3 9L19.67 1.75H22L14.38 10.4L23 22.25H16.1L10.32 14.46L3.45 22.25H1.12L9.24 13.03Z M4.35 3.43L16.95 20.57H19.66L7.08 3.43Z"
            }
            Self::Home => "M2.4 10.4L12 2.6L21.6 10.4L20 21H15V16A3 3 0 0 0 9 16V21H4Z",
            Self::Search => {
                "M18.4 10.5A7.9 7.9 0 1 1 2.6 10.5A7.9 7.9 0 1 1 18.4 10.5M16.3 16.3L21.6 21.6"
            }
            Self::ZoomIn => {
                "M18.4 10.5A7.9 7.9 0 1 1 2.6 10.5A7.9 7.9 0 1 1 18.4 10.5M16.3 16.3L21.6 21.6M7 10.5H14M10.5 7V14"
            }
            Self::ZoomOut => {
                "M18.4 10.5A7.9 7.9 0 1 1 2.6 10.5A7.9 7.9 0 1 1 18.4 10.5M16.3 16.3L21.6 21.6M7 10.5H14"
            }
            Self::Bookmark => "M5 3.7Q5 2.7 6 2.7H18Q19 2.7 19 3.7V21.5L12 17L5 21.5Z",
            Self::Bell => {
                "M2.6 18C4.4 15.8 4.8 14.8 4.9 10.3C5.1 5 7.8 2.4 12 2.4C16.2 2.4 18.9 5 19.1 10.3C19.2 14.8 19.6 15.8 21.4 18ZM9.3 21Q12 23.3 14.7 21"
            }
            Self::Mail => {
                "M4 4.2H20Q22 4.2 22 6.2V17.8Q22 19.8 20 19.8H4Q2 19.8 2 17.8V6.2Q2 4.2 4 4.2ZM2 6L12 13L22 6"
            }
            Self::Reply => {
                "M12.5 2.6C6 2.6 2.4 6.2 2.4 11.1C2.4 15.7 5.6 18.9 10.8 19V22.1C18.2 19.2 21.6 15.5 21.6 10.8C21.6 6 18.1 2.6 12.5 2.6Z"
            }
            Self::Repost => {
                "M1.2 8.3L5 4.5L8.8 8.3M5 5V16Q5 19 8 19H13M22.8 15.7L19 19.5L15.2 15.7M19 19V8Q19 5 16 5H11"
            }
            Self::Heart => {
                "M12 21.3C8.3 18.8 1.8 14.2 1.8 8.9C1.8 2.5 9.3 1.2 12 6.4C14.7 1.2 22.2 2.5 22.2 8.9C22.2 14.2 15.7 18.8 12 21.3Z"
            }
            Self::Stats => "M4 21V12M9.4 21V3M14.8 21V8M20.2 21V14",
            Self::Share => "M12 15V2.8M6.8 8L12 2.8L17.2 8M3 14V19Q3 21 5 21H19Q21 21 21 19V14",
            Self::Plus => "M12 3.2V20.8M3.2 12H20.8",
            Self::Close => "M5 5L19 19M19 5L5 19",
            Self::Back => "M21 12H3M11 4L3 12L11 20",
            Self::More => "M4.6 12h.1M12 12h.1M19.4 12h.1",
            Self::Sliders => {
                "M2.5 7H6M11 7H21.5M2.5 17H13M18 17H21.5M11 7A2.5 2.5 0 1 1 6 7A2.5 2.5 0 1 1 11 7M18 17A2.5 2.5 0 1 1 13 17A2.5 2.5 0 1 1 18 17"
            }
            Self::User => {
                "M16.8 7.2A4.8 4.8 0 1 1 7.2 7.2A4.8 4.8 0 1 1 16.8 7.2M3.2 21C3.2 12 20.8 12 20.8 21Z"
            }
            Self::Check => "M5.5 12L10 16.5L18.5 7.8",
            Self::Badge => {
                "M12 0L15 2L18.6 2.1L20 5.4L23 7.5L22.4 11.1L24 14.3L21.4 17L20.5 20.6L16.8 21L14 23.5L10.5 22.3L7 23L4.9 20L1.5 18.7L1.6 15L0 12L1.8 8.9L1.8 5.3L5.1 4L7.2 1Z"
            }
            Self::Link => {
                "M8.5 15.5L15.5 8.5M8.5 8L12 4.5A5.3 5.3 0 0 1 19.5 12L16 15.5M15.5 16L12 19.5A5.3 5.3 0 0 1 4.5 12L8 8.5"
            }
            Self::Moon => "M20.8 15A9.5 9.5 0 0 1 9 3A9.5 9.5 0 1 0 20.8 15Z",
            Self::Mute => "M3 9H7L13 4V20L7 15H3ZM17 10L22 15M22 10L17 15",
            Self::Right => "M9 5L16 12L9 19",
        }
    }

    pub fn draw(self, size: f32, tint: AdaptiveColor, filled: bool) -> impl IntoElement {
        let path = self.path();
        let shape = match self {
            Self::X => format!(r#"<path fill="currentColor" fill-rule="evenodd" d="{path}"/>"#),
            Self::Badge => format!(
                r#"<path fill="currentColor" d="{path}"/><path fill="none" stroke="white" stroke-width="2.6" d="{}"/>"#,
                Self::Check.path()
            ),
            _ => {
                let fill = if filled && self != Self::Search {
                    "currentColor"
                } else {
                    "none"
                };
                let width = match self {
                    Self::More => 3.5,
                    Self::Stats => 2.2,
                    _ if filled => 2.3,
                    _ => 1.85,
                };
                format!(
                    r#"<path fill="{fill}" stroke="currentColor" stroke-width="{width}" d="{path}"/>"#
                )
            }
        };
        let markup = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" stroke-linecap="round" stroke-linejoin="round">{shape}</svg>"#
        );
        svg(ImageSrc::svg_markup(&markup))
            .w(px(size))
            .h(px(size))
            .flex_shrink_0()
            .text_color(tint)
            .accessibility_elements_hidden(true)
    }
}

pub fn icon(name: Icon, size: f32) -> impl IntoElement {
    name.draw(size, super::INK, false)
}
