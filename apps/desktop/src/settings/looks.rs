//! Looks: a scheme, an accent and a backdrop chosen together, applied in one tap
//! (`apps/web/src/features/settings/looks.ts`). They are shortcuts; every part can still be
//! changed on its own.

use super::scheme::{Accent, Mode, Scheme};
use super::wallpaper::NONE;

pub struct Look {
    pub id: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub scheme: Scheme,
    pub accent: Accent,
    pub wallpaper: &'static str,
}

pub const LOOKS: [Look; 8] = [
    Look {
        id: "aurora",
        label: "Theo bài hát",
        hint: "Tối, màu lấy từ ảnh bìa",
        scheme: Scheme::Dark,
        accent: Accent::Artwork,
        wallpaper: NONE,
    },
    Look {
        id: "daylight",
        label: "Ban ngày",
        hint: "Sáng, trong, dễ đọc",
        scheme: Scheme::Light,
        accent: Accent::Cobalt,
        wallpaper: NONE,
    },
    Look {
        id: "midnight",
        label: "Nửa đêm",
        hint: "Đen OLED, điểm đỏ thẫm",
        scheme: Scheme::Oled,
        accent: Accent::Crimson,
        wallpaper: NONE,
    },
    Look {
        id: "study",
        label: "Góc học bài",
        hint: "Giấy ấm, không chói",
        scheme: Scheme::Paper,
        accent: Accent::Amber,
        wallpaper: NONE,
    },
    Look {
        id: "onsen",
        label: "Capybara Onsen",
        hint: "Espresso và hoàng hôn",
        scheme: Scheme::Espresso,
        accent: Accent::Amber,
        wallpaper: "capybara-onsen",
    },
    Look {
        id: "matcha",
        label: "Shiba Matcha",
        hint: "Nắng trưa, xanh trà",
        scheme: Scheme::Light,
        accent: Accent::Emerald,
        wallpaper: "shiba-matcha",
    },
    Look {
        id: "stargazing",
        label: "Mèo ngắm sao",
        hint: "Đêm xanh, sắc chàm",
        scheme: Scheme::Dusk,
        accent: Accent::Indigo,
        wallpaper: "cat-stargazing",
    },
    Look {
        id: "autumn",
        label: "Rừng thu",
        hint: "Gấu trúc đỏ, sắc hồng",
        scheme: Scheme::Dark,
        accent: Accent::Rose,
        wallpaper: "red-panda-autumn",
    },
];

/// The look the current settings amount to, if any. The mode, not the resolved scheme:
/// "follow the system" matches no look.
pub fn active_look(mode: Mode, accent: Accent, wallpaper: &str) -> Option<&'static Look> {
    LOOKS
        .iter()
        .find(|l| Mode::Scheme(l.scheme) == mode && l.accent == accent && l.wallpaper == wallpaper)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::wallpaper::preset;

    #[test]
    fn every_look_names_a_picture_that_exists() {
        for look in LOOKS.iter() {
            assert!(
                look.wallpaper == NONE || preset(look.wallpaper).is_some(),
                "{}",
                look.id
            );
        }
    }

    #[test]
    fn a_look_is_active_only_when_all_three_parts_match() {
        let day = &LOOKS[1];
        assert_eq!(
            active_look(Mode::Scheme(Scheme::Light), Accent::Cobalt, NONE).map(|l| l.id),
            Some(day.id)
        );
        // Another accent, or following the system: no look.
        assert!(active_look(Mode::Scheme(Scheme::Light), Accent::Teal, NONE).is_none());
        assert!(active_look(Mode::System, Accent::Cobalt, NONE).is_none());
        // A picture makes it another look.
        assert_eq!(
            active_look(
                Mode::Scheme(Scheme::Espresso),
                Accent::Amber,
                "capybara-onsen"
            )
            .map(|l| l.id),
            Some("onsen")
        );
        assert!(active_look(Mode::Scheme(Scheme::Espresso), Accent::Amber, NONE).is_none());
    }
}
