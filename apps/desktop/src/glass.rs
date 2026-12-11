//! Liquid Glass, ported from the web app's engine (`apps/web/src/glass/optics.ts`,
//! `filters.ts`, `glass.css`) so the two look the same.
//!
//! On the web a glass element runs `backdrop-filter: blur() url(#refract) saturate()
//! brightness()` with an SVG displacement map, paints a tint over that, and a specular layer
//! over the tint. Here the same steps run in one fragment shader at an effect slot that asks
//! for a copy of what is drawn behind it:
//!
//! 1. The rim: for each pixel, its distance from the rounded rectangle's edge and the edge's
//!    outward normal (`sampleRoundedRect`).
//! 2. Refraction: across the bezel the backdrop is read from further inside, by the squircle
//!    profile bent at n = 1.5 (`refractionProfile`), normalised so the rim moves it by the
//!    full `refraction` in points; red bends a little less and blue a little more
//!    (`dispersion`), as the web's three displacement maps do.
//! 3. The frost blur, `saturate(1.65)` and `brightness(1.1 − 0.3 × clarity)`, in sRGB as
//!    browsers apply CSS filters.
//! 4. The tint (`--lg-ink` at the variant's density), then the specular highlight
//!    (`buildSpecularPixels`: a crisp line riding the rim and a glow across the bezel,
//!    weighted by how the rim faces the light, with a weaker bounce on the far side).
//!
//! Glass costs a copy of the frame per surface, so it is for the chrome and a few surfaces.

use std::collections::HashMap;
use std::num::NonZeroU64;

use rune::El;
use rune::compose::{Compositor, DeviceKey, Frame};
use rune::render::{EffectPhase, EffectSite};
use rune::wgpu;

use crate::settings::scheme::{Scheme, Tone};

/// The lens: how wide the bevel is, how far its rim moves the backdrop, and how much red and
/// blue part at the rim. Points, as the web's `GlassOptics`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Optics {
    pub bezel: f32,
    pub refraction: f32,
    pub dispersion: f32,
}

impl Optics {
    /// The owner's tuning (`DEFAULT_OPTICS` in `engine.ts`, Glass Lab, 2026-11-28).
    pub const DEFAULT: Optics = Optics {
        bezel: 27.0,
        refraction: 50.0,
        dispersion: 0.1,
    };

    /// A web surface's `optics={{ bezel, refraction }}`, the rest at the default.
    pub const fn with(bezel: f32, refraction: f32) -> Optics {
        Optics {
            bezel,
            refraction,
            dispersion: Optics::DEFAULT.dispersion,
        }
    }
}

const IOR: f32 = 1.5;
const SPECULAR: f32 = 0.65;
/// Degrees: 0 = light from the top.
const LIGHT_ANGLE: f32 = 0.0;

/// Which tier of the material is in effect (`GlassMode` in `mode.ts`). The lens works on every
/// Windows machine, so the web's "this browser cannot refract" does not arise: the listener's
/// settings decide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The backdrop bent through the lens, with frost, tint and rim.
    Refract,
    /// Frost, tint and rim, without the lens ("Kính mờ").
    Frost,
    /// Opaque surfaces, with the rim ("Độ trong suốt: Tắt").
    Solid,
}

/// What the compositor needs of the page's look, which the app sets as the listener changes it:
/// the scheme (its tone and ink), the clarity (`--lg-clarity`, 1 is nearly clear), the tier and
/// the accent the tinted variant carries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub scheme: Scheme,
    pub clarity: f32,
    pub mode: Mode,
    pub accent: rune::Color,
}

impl Default for Look {
    /// The owner's defaults (2026-11-28): clarity 0.95, the lens on, the dark scheme.
    fn default() -> Self {
        Self {
            scheme: Scheme::Dark,
            clarity: 0.95,
            mode: Mode::Refract,
            accent: crate::theme::accent(crate::theme::RESTING_HUE),
        }
    }
}

/// The compositor's copy of the look. It fills a pane's slot away from the state, so the poll
/// that changes the look hands it here; the resting look until then.
static LOOK: std::sync::Mutex<Option<Look>> = std::sync::Mutex::new(None);

/// The look glass is drawn in from the next frame.
pub fn set_look(look: Look) {
    if let Ok(mut l) = LOOK.lock() {
        *l = Some(look);
    }
}

pub fn current() -> Look {
    LOOK.lock().ok().and_then(|l| *l).unwrap_or_default()
}

/// The web's glass variants (`data-lg-variant` in `glass.css`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    /// The nav bar, the dock, cards.
    Regular,
    /// Menus and sheets of controls: denser, so long text reads.
    Panel,
    /// Small controls over artwork: nearly untinted.
    Clear,
    /// The one primary action in a view: carries the accent.
    Tinted,
    /// A well inside another glass surface (segmented control tracks, fields).
    Sunken,
}

/// What `glass.css` gives a variant: the tint over the filtered backdrop and the filter chain.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Material {
    /// Straight sRGB-encoded rgb, and alpha.
    tint: [f32; 4],
    /// `blur()` radius in points.
    frost: f32,
    saturate: f32,
    brightness: f32,
}

impl Variant {
    const ALL: [Variant; 5] = [
        Variant::Regular,
        Variant::Panel,
        Variant::Clear,
        Variant::Tinted,
        Variant::Sunken,
    ];

    fn index(self) -> f32 {
        Variant::ALL.iter().position(|v| *v == self).unwrap_or(0) as f32
    }

    fn from_index(i: f32) -> Variant {
        Variant::ALL
            .get(i.round().max(0.0) as usize)
            .copied()
            .unwrap_or(Variant::Regular)
    }

    /// `glass.css` and the scheme rules of `themes.css`, for this variant in `look`: the tint
    /// is the scheme's ink between its dense and thin strengths by the clarity, the frost and
    /// the backdrop's brightness follow the clarity, and a scheme of the light tone lifts the
    /// backdrop where a dark one dims it.
    fn material(self, look: &Look) -> Material {
        let c = look.clarity.clamp(0.0, 1.0);
        let scheme = look.scheme;
        let light = scheme.tone() == Tone::Light;
        let lens = look.mode == Mode::Refract;
        // The tint's ink and its two strengths (`--lg-ink`, `--lg-dense`, `--lg-thin`).
        let (ink, dense, thin) = match scheme {
            Scheme::Dark => (rune::oklch(0.22, 0.02, 265.0), 0.8, 0.04),
            Scheme::Light => (rune::oklch(1.0, 0.0, 0.0), 0.82, 0.1),
            Scheme::Oled => (rune::oklch(0.16, 0.01, 265.0), 0.84, 0.05),
            Scheme::Paper => (rune::oklch(0.99, 0.012, 85.0), 0.82, 0.1),
            Scheme::Espresso => (rune::oklch(0.22, 0.02, 55.0), 0.8, 0.04),
            Scheme::Dusk => (rune::oklch(0.24, 0.035, 258.0), 0.8, 0.04),
        };
        // A panel holds text, so it keeps more tint (`--lg-thin` of the panel variant).
        let panel_thin = match scheme {
            Scheme::Light | Scheme::Paper => 0.56,
            Scheme::Oled => 0.46,
            _ => 0.5,
        };
        let ink_at = |thin: f32| {
            let [r, g, b] = encode(ink);
            [r, g, b, dense - (dense - thin) * c]
        };
        // Blur: `--lg-frost` with the lens, `--lg-frost-solo` without it.
        let frost = |lens_frost: f32, solo: f32| if lens { lens_frost } else { solo };
        let base = Material {
            tint: ink_at(thin),
            frost: frost(14.0 - 13.5 * c, 30.0 - 29.0 * c),
            saturate: if light { 1.5 } else { 1.65 },
            brightness: if light { 1.0 + 0.14 * c } else { 1.1 - 0.3 * c },
        };
        let tinted = || {
            let [r, g, b] = encode(look.accent);
            // Light schemes and OLED let more of the accent through.
            let strength = if light || scheme == Scheme::Oled {
                0.94 - 0.36 * c
            } else {
                0.84 - 0.4 * c
            };
            Material {
                tint: [r, g, b, strength],
                frost: frost(9.0 - 8.0 * c, 30.0 - 29.0 * c),
                // The light tone's own saturation outranks the variant's.
                saturate: if light { 1.5 } else { 1.9 },
                brightness: 1.05,
            }
        };
        let m = match self {
            Variant::Regular => base,
            Variant::Panel => Material {
                tint: ink_at(panel_thin),
                frost: frost(22.0 - 20.0 * c, 32.0 - 28.0 * c),
                ..base
            },
            Variant::Clear => Material {
                tint: [1.0, 1.0, 1.0, if light { 0.28 } else { 0.07 }],
                frost: frost(3.0 - 2.5 * c, 18.0 - 17.0 * c),
                saturate: 1.5,
                ..base
            },
            Variant::Tinted => tinted(),
            Variant::Sunken => Material {
                tint: if light {
                    let [r, g, b] = encode(rune::oklch(0.2, 0.02, 265.0));
                    [r, g, b, 0.08]
                } else {
                    [0.0, 0.0, 0.0, 0.28]
                },
                ..base
            },
        };
        if look.mode != Mode::Solid {
            return m;
        }
        // No transparency: the scheme's own surface (the accent, for the primary action), with
        // nothing filtered behind it.
        let [r, g, b] = if self == Variant::Tinted {
            encode(look.accent)
        } else {
            encode(crate::settings::scheme::theme_for(scheme, look.accent).surface)
        };
        Material {
            tint: [r, g, b, 1.0],
            frost: 0.0,
            saturate: 1.0,
            brightness: 1.0,
        }
    }
}

/// The two shadows a glass surface casts (`--lg-shadow`): lighter on a light scheme, and warm on
/// paper.
pub fn shadows(scheme: Scheme) -> [rune::Shadow; 2] {
    let shadow = |y: f32, blur: f32, spread: f32, color: rune::Color| rune::Shadow {
        y,
        blur,
        spread,
        color,
        ..Default::default()
    };
    match scheme {
        Scheme::Paper => [
            shadow(1.0, 1.0, 0.0, rune::oklcha(0.3, 0.04, 60.0, 0.08)),
            shadow(14.0, 40.0, -16.0, rune::oklcha(0.3, 0.05, 60.0, 0.3)),
        ],
        Scheme::Light => [
            shadow(1.0, 1.0, 0.0, rune::oklcha(0.0, 0.0, 0.0, 0.06)),
            shadow(14.0, 40.0, -16.0, rune::oklcha(0.2, 0.03, 265.0, 0.3)),
        ],
        _ => [
            shadow(1.0, 1.0, 0.0, rune::oklcha(0.0, 0.0, 0.0, 0.25)),
            shadow(14.0, 44.0, -14.0, rune::oklcha(0.0, 0.0, 0.0, 0.6)),
        ],
    }
}

/// A sunken well's inner shade (`--lg-shadow: inset 0 1px 3px …`).
pub fn sunken_shade(scheme: Scheme) -> rune::Shadow {
    let (blur, alpha) = if scheme.tone() == Tone::Light {
        (2.0, 0.12)
    } else {
        (3.0, 0.4)
    };
    rune::Shadow {
        y: 1.0,
        blur,
        color: rune::oklcha(0.0, 0.0, 0.0, alpha),
        inset: true,
        ..Default::default()
    }
}

fn encode(c: rune::Color) -> [f32; 3] {
    let e = |v: f32| {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    };
    [e(c.r), e(c.g), e(c.b)]
}

/// Makes `surface` itself glass (see `views::glass_panel`): the lens is drawn first, over the
/// real backdrop, then the surface's own fill, border and children; the lens takes the
/// surface's rounded corners. `mark` must be unique among the glass on screen at once;
/// `optics` is `Optics::DEFAULT` unless the web passes its own.
///
/// The surface's fade is the lens's to apply (`effect_applies_opacity`). A surface that fades
/// is an isolated layer, and a pane of glass inside one saw an empty backdrop until the fade
/// ended: a popup opened as a blank slab and only then showed its glass (2026-12-11).
pub fn lens(surface: El, mark: u32, variant: Variant, optics: Optics) -> El {
    surface
        .effect(mark)
        .effect_backdrop(true)
        .effect_applies_opacity(true)
        .effect_data([
            variant.index(),
            optics.bezel,
            optics.refraction,
            optics.dispersion,
        ])
}

/// A layer that holds glass without being glass itself (a dialog's full-window layer with its
/// scrim, a popover's row), and appears on a click: it shows at once, and what it holds plays
/// its own entrance. An element that fades in is an isolated layer, and glass inside one sees
/// only what that layer has drawn, not the window: every pane in it showed black for the
/// length of the fade, then turned to glass (owner, 2026-12-11). The glass surface's own fade
/// is safe ([`lens`] applies it). Anything between such a layer and its glass that fades
/// (a plain element mounting with it gets Rune's default fade) must not hold glass either.
pub fn host(layer: El) -> El {
    layer.transition(rune::Transition::none())
}

/// [`host`] for a page (or a screen such as Conclude's): it and everything in it land whole
/// when it opens, as the web swaps pages at once. Its parts' plain fades would otherwise group
/// it, a level down, into a fading layer over its glass (stat cards, mood tiles, the search
/// field, "Phát tất cả"); entrances inside a page (track rows rising in) give way to that.
pub fn host_whole(page: El) -> El {
    host(page).instant_entrances()
}

/// Marks for the glass on screen: each surface that can show at once has its own.
///
/// Blocks kept by feature modules for their own marks: 70–79 settings, 80–89 the admin page,
/// 90–99 downloads and import, 400–409 Conclude, 410–419 notices, 420–429 Listen Together,
/// 430–439 relax mode. 100–399 are the mood and genre tiles (`GENRE_TILE` plus 0, 100 and 200
/// for the home page's and the charts page's two shelves).
pub mod mark {
    pub const DOCK: u32 = 1;
    pub const SEARCH: u32 = 2;
    pub const NAV: u32 = 3;
    pub const DIALOG: u32 = 4;
    pub const MENU: u32 = 7;
    pub const REGION_SWITCH: u32 = 8;
    pub const CHARTS_PLAY: u32 = 9;
    /// Base for the home stats strip: card i takes STAT_CARD + i.
    pub const STAT_CARD: u32 = 20;
    /// Base for mood/genre tiles: tile i takes GENRE_TILE + i.
    pub const GENRE_TILE: u32 = 100;
    /// The search field's suggestions.
    pub const SUGGEST: u32 = 40;
    /// "Phát" on an artist, playlist or album page (one page shows at a time).
    pub const PLAY_ALL: u32 = 41;
    /// The back control in the titlebar.
    pub const BACK: u32 = 42;
    /// A track's menu (the library's part of the web's `TrackMenu`).
    pub const TRACK_MENU: u32 = 31;
    /// The Now Playing sheet: its close button, play button and the sleep timer's popover.
    pub const NP_CLOSE: u32 = 50;
    pub const NP_PLAY: u32 = 51;
    pub const NP_POPOVER: u32 = 52;
    /// The equalizer's dialog, over the Now Playing sheet.
    pub const EQUALIZER: u32 = 53;
    /// The account page's one primary button (one signed-out form shows at a time).
    pub const ACCOUNT_PRIMARY: u32 = 60;
    /// "Xóa tài khoản?".
    pub const ACCOUNT_DIALOG: u32 = 61;
    /// The settings button's popover in the nav capsule.
    pub const SETTINGS_MENU: u32 = 70;
    /// The Now Playing sheet's "Hiệu ứng nền" and lyric typeface popovers.
    pub const BACKDROP_MENU: u32 = 71;
    pub const LYRIC_FONT_MENU: u32 = 72;
    /// The playlists' "Nhập playlist" panel (marks 90–99 are the downloads' and the import's).
    pub const IMPORT_PANEL: u32 = 90;
}

// ---------------------------------------------------------------- the profile

/// Squircle bezel height: 0 at the rim, 1 where the bezel meets the flat top.
fn height(t: f32) -> f32 {
    (1.0 - (1.0 - t).powi(4)).powf(0.25)
}

/// How far a vertical ray moves crossing the bezel at `t` (before normalising).
fn bend(t: f32) -> f32 {
    const SLAB_DEPTH: f32 = 0.5;
    let dt = 1e-3;
    let slope = (height((t + dt).min(1.0)) - height((t - dt).max(0.0))) / (2.0 * dt);
    let incident = slope.atan();
    let refracted = (incident.sin() / IOR).asin();
    (incident - refracted).tan() * (SLAB_DEPTH + height(t))
}

/// The profile's peak over the web's 128 samples, so the rim moves the backdrop by exactly
/// `refraction` as `refractionProfile` normalises it.
fn profile_peak() -> f32 {
    (0..128)
        .map(|i| bend((i as f32 + 0.5) / 128.0))
        .fold(0.0, f32::max)
        .max(1e-6)
}

// ---------------------------------------------------------------- GPU

const SHADER: &str = r#"
struct Slot {
    rect: vec4f,      // x, y, w, h: device px in the pass target
    surface: vec4f,   // pass target w, h; backdrop offset x, y
    shape: vec4f,     // radius pt, bezel pt, refraction pt, device px per pt
    optics: vec4f,    // dispersion, frost sigma pt, saturate, brightness
    tint: vec4f,      // straight sRGB rgb, alpha
    light: vec4f,     // light x, y (towards the light), specular strength, profile peak
    clip: vec4f,      // scissor x, y, w, h in device px
    flags: vec4f,     // x: 1 when the target stores linear light (an sRGB view); y: opacity
}
@group(0) @binding(0) var<uniform> u: Slot;
@group(0) @binding(1) var backdrop: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

struct V { @builtin(position) pos: vec4f, @location(0) px: vec2f }

@vertex
fn vs(@builtin(vertex_index) i: u32) -> V {
    var corners = array<vec2f, 6>(vec2f(0.0, 0.0), vec2f(1.0, 0.0), vec2f(0.0, 1.0), vec2f(0.0, 1.0), vec2f(1.0, 0.0), vec2f(1.0, 1.0));
    let px = u.rect.xy + corners[i] * u.rect.zw;
    var o: V;
    o.pos = vec4f(px.x / u.surface.x * 2.0 - 1.0, 1.0 - px.y / u.surface.y * 2.0, 0.0, 1.0);
    o.px = px;
    return o;
}

fn to_srgb(c: vec3f) -> vec3f {
    let lo = c * 12.92;
    let hi = 1.055 * pow(max(c, vec3f(0.0)), vec3f(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3f(0.0031308));
}
fn to_linear(c: vec3f) -> vec3f {
    let lo = c / 12.92;
    let hi = pow((max(c, vec3f(0.0)) + 0.055) / 1.055, vec3f(2.4));
    return select(hi, lo, c <= vec3f(0.04045));
}

// Distance in from the rim (pt) and the rim's outward normal, as `sampleRoundedRect`.
fn rim(p: vec2f, size: vec2f, r: f32) -> vec3f {
    let half = size * 0.5;
    let c = p - half;
    let q = abs(c) - (half - vec2f(r));
    let s = select(vec2f(1.0), vec2f(-1.0), c < vec2f(0.0));
    if (q.x > 0.0 && q.y > 0.0) {
        let len = max(length(q), 1e-6);
        return vec3f(r - len, q.x / len * s.x, q.y / len * s.y);
    }
    if (q.x > q.y) {
        return vec3f(r - q.x, s.x, 0.0);
    }
    return vec3f(r - q.y, 0.0, s.y);
}

fn height(t: f32) -> f32 {
    return pow(1.0 - pow(1.0 - t, 4.0), 0.25);
}
fn bend(t: f32) -> f32 {
    let dt = 1e-3;
    let slope = (height(min(1.0, t + dt)) - height(max(0.0, t - dt))) / (2.0 * dt);
    let incident = atan(slope);
    let refracted = asin(sin(incident) / 1.5);
    return tan(incident - refracted) * (0.5 + height(t));
}

// The backdrop at a device px of the target, sRGB-encoded.
fn tap(px: vec2f) -> vec3f {
    let size = vec2f(textureDimensions(backdrop));
    let uv = clamp((px + u.surface.zw) / size, vec2f(0.0), vec2f(1.0));
    let c = textureSampleLevel(backdrop, smp, uv, 0.0).rgb;
    return select(c, to_srgb(c), u.flags.x > 0.5);
}

// `blur(sigma)`: a 3 × 3 Gaussian at one sigma, which is what a sub-3 px CSS blur is; wider
// blurs (the listener's clarity turned down, or the lens off) take a 5 × 5 grid at 0.8 sigma,
// which spans two sigma either way.
fn frosted(px: vec2f, sigma: f32) -> vec3f {
    if (sigma < 0.35) {
        return tap(px);
    }
    var acc = vec3f(0.0);
    var total = 0.0;
    if (sigma < 3.0) {
        for (var y = -1; y <= 1; y++) {
            for (var x = -1; x <= 1; x++) {
                let o = vec2f(f32(x), f32(y)) * sigma;
                let w = exp(-0.5 * f32(x * x + y * y));
                acc += tap(px + o) * w;
                total += w;
            }
        }
    } else {
        let step = sigma * 0.8;
        for (var y = -2; y <= 2; y++) {
            for (var x = -2; x <= 2; x++) {
                let o = vec2f(f32(x), f32(y)) * step;
                let w = exp(-0.32 * f32(x * x + y * y));
                acc += tap(px + o) * w;
                total += w;
            }
        }
    }
    return acc / total;
}

@fragment
fn fs(in: V) -> @location(0) vec4f {
    let clip = u.clip;
    if (in.px.x < clip.x || in.px.y < clip.y || in.px.x > clip.x + clip.z || in.px.y > clip.y + clip.w) {
        discard;
    }
    let k = u.shape.w;
    let size = u.rect.zw / k;
    let p = (in.px - u.rect.xy) / k;
    let radius = min(u.shape.x, min(size.x, size.y) * 0.5);
    let bezel = min(u.shape.y, min(size.x, size.y) * 0.5);
    let s = rim(p, size, radius);
    let inset = s.x;
    let n = s.yz;
    let coverage = clamp(inset * k + 0.5, 0.0, 1.0);
    if (coverage <= 0.0) {
        discard;
    }

    // Refraction: read from further in across the bezel.
    var shift = vec2f(0.0);
    if (bezel > 0.0 && inset >= 0.0 && inset < bezel) {
        let magnitude = bend(clamp(inset / bezel, 0.0, 1.0)) / u.light.w;
        shift = -n * magnitude * u.shape.z * k;
    }
    let sigma = u.optics.y * k;
    let d = u.optics.x;
    var col: vec3f;
    if (sigma < 3.0) {
        col = vec3f(
            frosted(in.px + shift * (1.0 - d), sigma).r,
            frosted(in.px + shift, sigma).g,
            frosted(in.px + shift * (1.0 + d), sigma).b,
        );
    } else {
        // A wide blur hides the colour split: one pass of taps serves all three.
        col = frosted(in.px + shift, sigma);
    }

    // saturate(), then brightness(), as CSS defines them.
    let sat = u.optics.z;
    let m = mat3x3f(
        vec3f(0.213 + 0.787 * sat, 0.213 - 0.213 * sat, 0.213 - 0.213 * sat),
        vec3f(0.715 - 0.715 * sat, 0.715 + 0.285 * sat, 0.715 - 0.715 * sat),
        vec3f(0.072 - 0.072 * sat, 0.072 - 0.072 * sat, 0.072 + 0.928 * sat),
    );
    col = clamp(m * col, vec3f(0.0), vec3f(1.0)) * u.optics.w;

    // The tint, painted over the filtered backdrop.
    col = mix(col, u.tint.rgb, u.tint.a);

    // The specular layer.
    let reach = max(bezel, 6.0);
    if (inset >= 0.0 && inset <= reach) {
        let facing = dot(n, u.light.xy);
        let lit = select(0.0, pow(max(facing, 0.0), 1.4), facing > 0.0);
        let bounce = select(0.0, pow(max(-facing, 0.0), 2.6) * 0.55, facing < 0.0);
        let off = inset - 0.75;
        let line = exp(-(off * off) / (2.0 * 0.7 * 0.7));
        let glow = pow(1.0 - inset / reach, 3.0) * 0.14;
        let a = clamp(((0.1 + lit + bounce) * line * 0.9 + (0.2 + lit) * glow) * u.light.z, 0.0, 1.0);
        col = mix(col, vec3f(1.0), a);
    }

    let out = select(col, to_linear(col), u.flags.x > 0.5);
    // The surface's fade (`flags.y`): the lens fades with it, premultiplied.
    let a = coverage * u.flags.y;
    return vec4f(out * a, a);
}
"#;

const STRIDE: u64 = 256;
const MAX_SLOTS: u64 = 32;

struct Gpu {
    key: DeviceKey,
    module: wgpu::ShaderModule,
    layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    sampler: wgpu::Sampler,
    uniforms: wgpu::Buffer,
}

impl Gpu {
    fn new(device: &wgpu::Device, key: DeviceKey) -> Gpu {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("musify glass"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("musify glass"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("musify glass"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("musify glass"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("musify glass"),
            size: STRIDE * MAX_SLOTS,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Gpu {
            key,
            module,
            layout,
            pipeline_layout,
            pipelines: HashMap::new(),
            sampler,
            uniforms,
        }
    }

    fn pipeline(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
    ) -> &wgpu::RenderPipeline {
        let (module, layout) = (&self.module, &self.pipeline_layout);
        self.pipelines.entry(format).or_insert_with(|| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("musify glass"),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        })
    }
}

#[derive(Default)]
pub struct Glass {
    gpu: Option<Gpu>,
}

impl<S: 'static> Compositor<S> for Glass {
    fn release_gpu(&mut self) {
        self.gpu = None;
    }

    fn render(&mut self, f: &mut Frame<'_, S>) {
        let key = f.device_key();
        if self.gpu.as_ref().is_none_or(|g| g.key != key) {
            self.gpu = Some(Gpu::new(f.device, key));
        }
        let Some(gpu) = self.gpu.as_mut() else { return };
        let (device, queue) = (f.device, f.queue);
        let peak = profile_peak();
        let angle = LIGHT_ANGLE.to_radians();
        let light = [angle.sin(), -angle.cos()];
        let clear = f.rt.clear_color();
        let look = current();
        f.prepare_ui();
        let mut next = 0u64;
        f.ui.draw_with_backdrop(
            f.encoder,
            f.target,
            clear,
            &mut |phase, s: &EffectSite<'_>| {
                let EffectPhase::Draw(pass) = phase else {
                    return;
                };
                let Some(backdrop) = s.backdrop else { return };
                if next >= MAX_SLOTS {
                    return;
                }
                let i = s.instance;
                let k = s.scale.max(1e-3);
                let d = s.data;
                let m = Variant::from_index(d[0]).material(&look);
                // Without the lens the rim does not bend the backdrop; the rim light stays.
                let refraction = if look.mode == Mode::Refract {
                    d[2]
                } else {
                    0.0
                };
                let radius = i.radii.iter().fold(0.0f32, |a, v| a.max(v.abs())) / k;
                let origin = s.origin;
                let rect = [
                    i.rect[0] - origin[0],
                    i.rect[1] - origin[1],
                    i.rect[2],
                    i.rect[3],
                ];
                let target = [s.size[0] as f32, s.size[1] as f32, origin[0], origin[1]];
                let sc = s.scissor.map(|v| v as f32);
                let clip = [sc[0] - origin[0], sc[1] - origin[1], sc[2], sc[3]];
                let linear = if s.format.is_srgb() { 1.0 } else { 0.0 };
                let slot: [[f32; 4]; 8] = [
                    rect,
                    target,
                    [radius, d[1], refraction, k],
                    [d[3], m.frost, m.saturate, m.brightness],
                    m.tint,
                    [light[0], light[1], SPECULAR, peak],
                    clip,
                    [linear, s.opacity.clamp(0.0, 1.0), 0.0, 0.0],
                ];
                let bytes: Vec<u8> = slot
                    .iter()
                    .flatten()
                    .flat_map(|v| v.to_ne_bytes())
                    .collect();
                let offset = next * STRIDE;
                next += 1;
                queue.write_buffer(&gpu.uniforms, offset, &bytes);
                let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("musify glass"),
                    layout: &gpu.layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                buffer: &gpu.uniforms,
                                offset,
                                size: NonZeroU64::new(bytes.len() as u64),
                            }),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(backdrop),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::Sampler(&gpu.sampler),
                        },
                    ],
                });
                pass.set_pipeline(gpu.pipeline(device, s.format));
                pass.set_bind_group(0, &bind, &[]);
                pass.draw(0..6, 0..1);
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profile_matches_the_web_shape() {
        // Strongest near the rim, nothing on the flat top.
        let peak = profile_peak();
        assert!(bend(0.02) / peak > 0.5);
        assert!(bend(0.999) / peak < 0.05);
    }

    #[test]
    fn the_shader_compiles() {
        let module = naga::front::wgsl::parse_str(SHADER)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(SHADER)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .expect("valid WGSL");
    }

    #[test]
    fn variants_survive_the_slot_payload() {
        for v in Variant::ALL {
            assert_eq!(Variant::from_index(v.index()), v);
        }
        assert_eq!(Variant::from_index(-3.0), Variant::Regular);
        assert_eq!(Variant::from_index(99.0), Variant::Regular);
    }

    fn look(scheme: Scheme, clarity: f32, mode: Mode) -> Look {
        Look {
            scheme,
            clarity,
            mode,
            ..Look::default()
        }
    }

    #[test]
    fn materials_follow_glass_css_at_clarity_095() {
        let close = |a: f32, b: f32| (a - b).abs() < 1e-3;
        let look = Look::default();
        let regular = Variant::Regular.material(&look);
        assert!(close(regular.tint[3], 0.078), "8 % ink");
        assert!(close(regular.frost, 1.175));
        assert!(close(regular.brightness, 0.815));
        let panel = Variant::Panel.material(&look);
        assert!(close(panel.tint[3], 0.515));
        assert!(close(panel.frost, 3.0));
        assert!(close(Variant::Clear.material(&look).saturate, 1.5));
        let tinted = Variant::Tinted.material(&look);
        assert!(close(tinted.tint[3], 0.46));
        assert!(close(tinted.saturate, 1.9) && close(tinted.brightness, 1.05));
        assert!(close(Variant::Sunken.material(&look).tint[3], 0.28));
    }

    #[test]
    fn clarity_runs_from_dense_and_blurred_to_clear() {
        let close = |a: f32, b: f32| (a - b).abs() < 1e-3;
        // The ends of `glass.css`'s table: 0.8 tint and 14 px of blur, 0.04 and 0.5 px.
        let dense = Variant::Regular.material(&look(Scheme::Dark, 0.0, Mode::Refract));
        assert!(close(dense.tint[3], 0.8) && close(dense.frost, 14.0));
        assert!(close(dense.brightness, 1.1));
        let clear = Variant::Regular.material(&look(Scheme::Dark, 1.0, Mode::Refract));
        assert!(close(clear.tint[3], 0.04) && close(clear.frost, 0.5));
        assert!(close(clear.brightness, 0.8));
    }

    #[test]
    fn a_light_scheme_lifts_the_backdrop_where_a_dark_one_dims_it() {
        let close = |a: f32, b: f32| (a - b).abs() < 1e-3;
        let day = look(Scheme::Light, 1.0, Mode::Refract);
        let regular = Variant::Regular.material(&day);
        // White ink, `--lg-thin` 0.1 at full clarity, brightness 1 + 0.14.
        assert!(close(regular.tint[3], 0.1) && close(regular.brightness, 1.14));
        assert!(close(regular.saturate, 1.5));
        assert!(
            regular.tint[0] > 0.99 && regular.tint[2] > 0.99,
            "white ink"
        );
        // A panel keeps more tint, a clear one more white, a sunken one a faint shade.
        assert!(close(Variant::Panel.material(&day).tint[3], 0.56));
        assert!(close(Variant::Clear.material(&day).tint[3], 0.28));
        assert!(close(Variant::Sunken.material(&day).tint[3], 0.08));
        // The accent's strength at full clarity is 94 − 36 = 58 %, and the light tone's
        // saturation outranks the variant's.
        let tinted = Variant::Tinted.material(&day);
        assert!(close(tinted.tint[3], 0.58) && close(tinted.saturate, 1.5));
        // OLED: its own ink and strengths, and the light tone's accent.
        let oled = look(Scheme::Oled, 0.0, Mode::Refract);
        assert!(close(Variant::Regular.material(&oled).tint[3], 0.84));
        assert!(close(
            Variant::Panel
                .material(&look(Scheme::Oled, 1.0, Mode::Refract))
                .tint[3],
            0.46
        ));
        assert!(close(
            Variant::Tinted
                .material(&look(Scheme::Oled, 1.0, Mode::Refract))
                .tint[3],
            0.58
        ));
    }

    #[test]
    fn without_the_lens_the_frost_is_wider() {
        let close = |a: f32, b: f32| (a - b).abs() < 1e-3;
        let frost = look(Scheme::Dark, 0.95, Mode::Frost);
        // 30 − 29 × 0.95, `--lg-frost-solo`; a panel 32 − 28 × 0.95.
        assert!(close(Variant::Regular.material(&frost).frost, 2.45));
        assert!(close(Variant::Panel.material(&frost).frost, 5.4));
        assert!(close(Variant::Clear.material(&frost).frost, 1.85));
        // The tint does not change with the lens.
        assert!(close(Variant::Regular.material(&frost).tint[3], 0.078));
    }

    #[test]
    fn without_transparency_a_surface_is_opaque_and_unfiltered() {
        let solid = look(Scheme::Paper, 0.95, Mode::Solid);
        for v in Variant::ALL {
            let m = v.material(&solid);
            assert_eq!(m.tint[3], 1.0, "{v:?}");
            assert_eq!(
                (m.frost, m.saturate, m.brightness),
                (0.0, 1.0, 1.0),
                "{v:?}"
            );
        }
        // The primary action is the accent itself; the rest the scheme's surface.
        let accent = encode(solid.accent);
        let tinted = Variant::Tinted.material(&solid).tint;
        assert!((tinted[0] - accent[0]).abs() < 1e-4);
        assert_ne!(Variant::Regular.material(&solid).tint[..3], tinted[..3]);
    }

    #[test]
    fn a_light_scheme_casts_lighter_shadows() {
        let [_, dark] = shadows(Scheme::Dark);
        let [_, light] = shadows(Scheme::Light);
        assert!(light.color.a < dark.color.a);
        assert_eq!(shadows(Scheme::Espresso)[1].color.a, dark.color.a);
        assert!(sunken_shade(Scheme::Light).color.a < sunken_shade(Scheme::Dark).color.a);
    }
}
