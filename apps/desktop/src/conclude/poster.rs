//! The shareable poster (`features/conclude/poster.ts`): a 1080 × 1920 picture of the period.
//! The web draws it on a canvas. Here Rune draws it, as an element tree off to the side of the
//! window that `Tx::capture_subtree` reads back (`views/conclude/poster.rs`): the same fonts and
//! text shaping as the page, so Vietnamese comes out as it does on screen, and no font rasteriser
//! to carry besides. This module is its arithmetic: where each line sits, and the picture made
//! ready to save or copy.

use rune::ClipboardImage;

use super::periods::{self, Period};

pub const WIDTH: u32 = 1080;
pub const HEIGHT: u32 = 1920;
pub const MARGIN: f32 = 96.0;
/// The element's key, which `capture_subtree` names.
pub const KEY: &str = "conclude-poster";
/// What a save offers the file to be called: `musify-conclude-2026-11.png`.
pub fn file_name(period: Period) -> String {
    format!("musify-conclude-{}.png", periods::key(period))
}

/// What the poster has to say, which decides which blocks it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Content {
    pub level_is_year: bool,
    pub top_track: bool,
    /// How many tracks the list holds (at most five).
    pub rows: usize,
    pub artists: bool,
    pub persona: bool,
}

/// Where each block sits: baselines of text, and the top of the artwork, in poster pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub owner: f32,
    /// The year, or "Tháng N" for a month.
    pub title: f32,
    /// A month's year, under its name.
    pub year_line: Option<f32>,
    pub minutes: f32,
    /// The top of the top track's block: its artwork starts here.
    pub top: Option<f32>,
    pub list_label: Option<f32>,
    pub rows: Vec<f32>,
    pub artists_label: Option<f32>,
    pub artists: Option<f32>,
    pub persona_label: Option<f32>,
    pub persona: Option<f32>,
    pub footer: f32,
}

/// The baseline of the line the persona's name ends on, which must clear the footer.
const TAIL: f32 = 1756.0;
/// A row of the list is this far from the one above (the web's), and no closer than `MIN_PITCH`.
const PITCH: f32 = 72.0;
const MIN_PITCH: f32 = 52.0;

/// The web's rhythm, line by line; where its last block would end past the footer (a month's
/// poster, which carries one more line at the top, does), the list's rows move closer until
/// it ends above it.
pub fn layout(content: Content) -> Layout {
    build(content, PITCH)
}

fn build(content: Content, pitch: f32) -> Layout {
    let mut y = MARGIN + 40.0;
    let owner = y;
    y += 250.0;
    let (title, year_line) = if content.level_is_year {
        (y, None)
    } else {
        let lines = (y - 40.0, Some(y + 30.0));
        y += 50.0;
        lines
    };
    y += 90.0;
    let minutes = y + 60.0;
    y += 140.0;
    let top = content.top_track.then(|| {
        let at = y;
        y += 300.0 + 110.0;
        at
    });
    let mut rows = Vec::new();
    let list_label = (content.rows > 0).then(|| {
        let at = y;
        y += 30.0;
        for _ in 0..content.rows {
            y += pitch;
            rows.push(y);
        }
        y += 110.0;
        at
    });
    let (artists_label, artists) = if content.artists {
        let at = y;
        y += 180.0;
        (Some(at), Some(at + 76.0))
    } else {
        (None, None)
    };
    let (persona_label, persona) = if content.persona {
        (Some(y), Some(y + 86.0))
    } else {
        (None, None)
    };
    Layout {
        owner,
        title,
        year_line,
        minutes,
        top,
        list_label,
        rows,
        artists_label,
        artists,
        persona_label,
        persona,
        footer: HEIGHT as f32 - MARGIN,
    }
}

/// [`layout`], with the list's rows drawn closer where the web's rhythm would run into the
/// footer.
pub fn fitted(content: Content) -> Layout {
    let first = layout(content);
    let end = first.persona.or(first.artists).unwrap_or(0.0);
    if content.rows == 0 || end <= TAIL {
        return first;
    }
    let pitch = (PITCH - (end - TAIL) / content.rows as f32).max(MIN_PITCH);
    build(content, pitch)
}

/// The picture as a PNG of exactly the poster's size. The capture is at the window's scale, so
/// its size is the poster's only on a display at 100 %, 125 %, 150 %…: anything else is resampled
/// to size. `rgba` is straight-alpha, rows top first.
pub fn encode(width: u32, height: u32, rgba: Vec<u8>) -> Result<Vec<u8>, String> {
    let fail = || "Không tạo được ảnh.".to_owned();
    let rgba = if (width, height) == (WIDTH, HEIGHT) {
        rgba
    } else {
        let image = image::RgbaImage::from_raw(width, height, rgba).ok_or_else(fail)?;
        image::imageops::resize(&image, WIDTH, HEIGHT, image::imageops::FilterType::Lanczos3)
            .into_raw()
    };
    // The poster is opaque on its own canvas colour: the alpha is full wherever it is drawn.
    let png = ClipboardImage::from_rgba(WIDTH, HEIGHT, &rgba).ok_or_else(fail)?;
    Ok(png.png().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL_YEAR: Content = Content {
        level_is_year: true,
        top_track: true,
        rows: 5,
        artists: true,
        persona: true,
    };

    #[test]
    fn a_years_blocks_sit_where_the_web_puts_them() {
        let l = layout(FULL_YEAR);
        assert_eq!((l.owner, l.title, l.minutes), (136.0, 386.0, 536.0));
        assert_eq!(l.top, Some(616.0));
        assert_eq!(l.list_label, Some(1026.0));
        assert_eq!(l.rows, [1128.0, 1200.0, 1272.0, 1344.0, 1416.0]);
        assert_eq!((l.artists_label, l.artists), (Some(1526.0), Some(1602.0)));
        assert_eq!((l.persona_label, l.persona), (Some(1706.0), Some(1792.0)));
        assert_eq!(l.footer, 1824.0);
    }

    #[test]
    fn a_month_carries_its_year_under_its_name_and_pushes_the_rest_down() {
        let l = layout(Content {
            level_is_year: false,
            ..FULL_YEAR
        });
        assert_eq!(l.title, 346.0);
        assert_eq!(l.year_line, Some(416.0));
        assert_eq!(l.minutes, 586.0);
        assert_eq!(l.top, Some(666.0));
        // The web's month poster puts the persona's name below its own footer.
        assert_eq!(l.persona, Some(1842.0));
        assert!(l.persona.unwrap_or(0.0) > l.footer);
    }

    #[test]
    fn the_fitted_layout_never_runs_into_the_footer() {
        for level_is_year in [true, false] {
            let l = fitted(Content {
                level_is_year,
                ..FULL_YEAR
            });
            let name = l.persona.unwrap_or(0.0);
            assert!(name <= TAIL + 0.01, "{level_is_year}: {name}");
            assert!(name < l.footer - 30.0);
            let gaps: Vec<f32> = l.rows.windows(2).map(|w| w[1] - w[0]).collect();
            assert!(gaps.iter().all(|g| *g >= MIN_PITCH && *g <= PITCH));
        }
        // A poster with room is left as the web has it.
        assert_eq!(
            fitted(Content {
                rows: 2,
                ..FULL_YEAR
            }),
            layout(Content {
                rows: 2,
                ..FULL_YEAR
            })
        );
    }

    #[test]
    fn blocks_without_content_leave_no_gap() {
        let l = layout(Content {
            level_is_year: true,
            top_track: false,
            rows: 0,
            artists: false,
            persona: false,
        });
        assert_eq!(l.top, None);
        assert!(l.rows.is_empty() && l.artists.is_none() && l.persona.is_none());
    }

    #[test]
    fn the_file_is_named_for_its_period() {
        assert_eq!(
            file_name(Period::Month {
                year: 2026,
                month: 3
            }),
            "musify-conclude-2026-03.png"
        );
        assert_eq!(file_name(Period::Year(2026)), "musify-conclude-2026.png");
    }

    #[test]
    fn a_capture_of_the_posters_size_is_a_png_and_another_size_is_made_to_fit() {
        let exact = encode(WIDTH, HEIGHT, vec![11; (WIDTH * HEIGHT * 4) as usize]).unwrap();
        assert!(exact.starts_with(b"\x89PNG\r\n\x1a\n"));
        let big = encode(1350, 2400, vec![200; 1350 * 2400 * 4]).unwrap();
        let decoded = image::load_from_memory(&big).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (WIDTH, HEIGHT));
        assert!(encode(10, 10, vec![0; 12]).is_err());
    }
}
