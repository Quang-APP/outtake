//! Colours and type. The room is dark and has no colour of its own, as in a cutting room, so that nothing competes with
//! the picture; the clips are marked like cables are on a set, with strips of coloured tape.
use egui::{Color32, FontFamily, FontId, epaint::Shadow};

const fn c(r: u8, g: u8, b: u8) -> Color32 { Color32::from_rgb(r, g, b) }
/// Behind the picture.
pub const STAGE: Color32 = c(17, 18, 19);
pub const PANEL: Color32 = c(29, 31, 33);
pub const RAISED: Color32 = c(42, 45, 48);
pub const HOVER: Color32 = c(56, 60, 64);
pub const LINE: Color32 = c(45, 48, 51);
pub const TEXT: Color32 = c(238, 239, 240);
pub const DIM: Color32 = c(155, 161, 166);
pub const FAINT: Color32 = c(100, 106, 111);
/// What is chosen is paper white.
pub const ON: Color32 = c(245, 242, 235);
pub const ON_TEXT: Color32 = c(24, 25, 26);
/// The playhead, and nothing else.
pub const HEAD: Color32 = c(255, 116, 52);
pub const REC: Color32 = c(242, 72, 62);
pub const GOOD: Color32 = c(122, 204, 146);
pub const WARN: Color32 = c(240, 184, 84);

/// Tape: the face, and what is written on it.
pub const TAPES: [Color32; 8] = [c(69, 139, 131), c(217, 164, 65), c(209, 106, 84), c(148, 122, 184), c(82, 128, 178), c(122, 151, 84), c(196, 112, 148), c(126, 133, 139)];
pub const FILMS: Color32 = TAPES[0];
pub const WORDS: Color32 = TAPES[1];
pub const FIGURE: Color32 = TAPES[2];
pub const ADJUST: Color32 = TAPES[3];
pub const SOUNDS: Color32 = TAPES[4];
pub const STILL: Color32 = TAPES[5];
pub fn ink(tape: Color32) -> Color32 { tape.lerp_to_gamma(Color32::BLACK, 0.78) }
pub fn deep(tape: Color32) -> Color32 { tape.lerp_to_gamma(c(14, 15, 16), 0.52) }

pub const BOLD: &str = "bold";
pub fn font(size: f32) -> FontId { FontId::new(size, FontFamily::Proportional) }
pub fn mono(size: f32) -> FontId { FontId::new(size, FontFamily::Monospace) }
pub fn bold(size: f32) -> FontId { FontId::new(size, FontFamily::Name(BOLD.into())) }
pub fn shadow() -> Shadow { Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(120) } }

pub fn setup(ctx: &egui::Context) {
    use egui::{FontData, FontDefinitions, Stroke, TextStyle as S};
    let mut f = FontDefinitions::empty();
    let mut add = |name: &str, data: &'static [u8]| { let mut d = FontData::from_static(data); d.tweak.hinting = Some(false); f.font_data.insert(name.into(), std::sync::Arc::new(d)); };
    add("text", include_bytes!("../../../assets/fonts/ui-400.ttf"));
    add("mono", include_bytes!("../../../assets/fonts/mono.ttf"));
    add("bold", include_bytes!("../../../assets/fonts/ui-600.ttf"));
    f.families.insert(FontFamily::Proportional, vec!["text".into()]);
    f.families.insert(FontFamily::Monospace, vec!["mono".into(), "text".into()]);
    f.families.insert(FontFamily::Name(BOLD.into()), vec!["bold".into()]);
    ctx.set_fonts(f);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.text_styles = [(S::Small, font(11.0)), (S::Body, font(13.0)), (S::Button, font(13.0)), (S::Heading, bold(17.0)), (S::Monospace, font(12.0))].into();
        s.spacing.item_spacing = egui::vec2(6.0, 6.0);
        s.spacing.scroll.floating = true;
        s.spacing.scroll.bar_width = 6.0;
        s.interaction.selectable_labels = false;
        s.interaction.tooltip_delay = 0.45;
        s.animation_time = 0.12;
        let v = &mut s.visuals;
        v.dark_mode = true;
        v.override_text_color = Some(TEXT);
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.extreme_bg_color = RAISED;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.window_shadow = shadow();
        v.popup_shadow = shadow();
        v.window_corner_radius = 12.into();
        v.menu_corner_radius = 12.into();
        v.selection.bg_fill = ON.gamma_multiply(0.28);
        v.selection.stroke = Stroke::new(1.0, TEXT);
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.bg_fill = RAISED; w.weak_bg_fill = RAISED; w.corner_radius = 7.into(); w.expansion = 0.0;
            w.bg_stroke = Stroke::NONE; w.fg_stroke = Stroke::new(1.0, TEXT);
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    });
}
