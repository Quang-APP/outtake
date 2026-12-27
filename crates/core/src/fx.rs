//! The effects, transitions and sound effects that exist, with everything that can be set on them.
//! How a picture effect looks is written in render/src/shaders/fx.wgsl under the same name.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Num, /// 0 to 1, shown as percent.
    Part, Angle, Switch, /// This one and the next two are red, green and blue.
    Color, /// A place in the picture: this one and the next, 0 to 1.
    Point, /// Belongs to the entry before.
    Rest, /// A choice between the names, split by |.
    Pick(&'static str) }
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Param { pub name: &'static str, pub min: f32, pub max: f32, pub def: f32, pub kind: Kind }
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Def { pub id: &'static str, pub name: &'static str, pub group: &'static str, pub params: &'static [Param] }

const fn n(name: &'static str, min: f32, max: f32, def: f32) -> Param { Param { name, min, max, def, kind: Kind::Num } }
const fn p(name: &'static str, def: f32) -> Param { Param { name, min: 0.0, max: 1.0, def, kind: Kind::Part } }
const fn pm(name: &'static str, def: f32) -> Param { Param { name, min: -1.0, max: 1.0, def, kind: Kind::Part } }
const fn a(name: &'static str, def: f32) -> Param { Param { name, min: -180.0, max: 180.0, def, kind: Kind::Angle } }
const fn s(name: &'static str, def: f32) -> Param { Param { name, min: 0.0, max: 1.0, def, kind: Kind::Switch } }
const fn k(name: &'static str, max: f32, names: &'static str) -> Param { Param { name, min: 0.0, max, def: 0.0, kind: Kind::Pick(names) } }
const fn c(name: &'static str, r: f32) -> Param { Param { name, min: 0.0, max: 1.0, def: r, kind: Kind::Color } }
const fn at(name: &'static str) -> Param { Param { name, min: 0.0, max: 1.0, def: 0.5, kind: Kind::Point } }
const fn r(def: f32) -> Param { Param { name: "", min: 0.0, max: 1.0, def, kind: Kind::Rest } }
const fn d(id: &'static str, name: &'static str, group: &'static str, params: &'static [Param]) -> Def { Def { id, name, group, params } }

/// At most 16 numbers each: that is what one effect hands to the card.
pub const EFFECTS: &[Def] = &[
    d("color", "Colour", "Colour", &[pm("Exposure", 0.0), pm("Contrast", 0.0), pm("Saturation", 0.0), pm("Warmth", 0.0), pm("Tint", 0.0), pm("Highlights", 0.0), pm("Shadows", 0.0), pm("Vibrance", 0.0), pm("Fade", 0.0)]),
    d("lut", "LUT file", "Colour", &[p("Strength", 1.0)]),
    d("hue", "Hue", "Colour", &[a("Turn", 60.0)]),
    d("mono", "Black and white", "Colour", &[p("Strength", 1.0), pm("Contrast", 0.15)]),
    d("duo", "Two colours", "Colour", &[c("Dark", 0.10), r(0.08), r(0.28), c("Light", 1.0), r(0.78), r(0.42), p("Strength", 1.0)]),
    d("invert", "Negative", "Colour", &[p("Strength", 1.0)]),
    d("poster", "Few colours", "Colour", &[n("Steps", 2.0, 16.0, 5.0)]),
    d("blur", "Blur", "Light and focus", &[n("Amount", 0.0, 100.0, 20.0)]),
    d("motion", "Blur along a line", "Light and focus", &[n("Amount", 0.0, 200.0, 40.0), a("Direction", 0.0)]),
    d("rush", "Blur from a point", "Light and focus", &[p("Amount", 0.25), at("Centre"), r(0.5)]),
    d("tilt", "Toy town", "Light and focus", &[n("Blur", 0.0, 60.0, 24.0), p("Middle", 0.5), p("Sharp part", 0.25)]),
    d("sharp", "Sharpen", "Light and focus", &[n("Amount", 0.0, 3.0, 0.8)]),
    d("glow", "Glow", "Light and focus", &[n("Strength", 0.0, 3.0, 0.55), n("Size", 1.0, 120.0, 36.0), p("From brightness", 0.7)]),
    d("vignette", "Dark corners", "Light and focus", &[p("Strength", 0.5), p("Size", 0.55), p("Softness", 0.6)]),
    d("leak", "Light leak", "Light and focus", &[p("Strength", 0.6), n("Speed", 0.0, 3.0, 0.6), c("Colour", 1.0), r(0.45), r(0.2)]),
    d("flash", "Flash", "Light and focus", &[p("Strength", 1.0), n("Times a second", 0.0, 12.0, 0.0), c("Colour", 1.0), r(1.0), r(1.0)]),
    d("shake", "Shake", "Movement", &[n("Distance", 0.0, 200.0, 24.0), n("Speed", 0.5, 30.0, 12.0), n("Turn", 0.0, 20.0, 1.5), p("Smooth", 0.3)]),
    d("pulse", "Zoom to the beat", "Movement", &[p("Zoom", 0.12), n("Beats a minute", 40.0, 240.0, 120.0), n("Fall-off", 1.0, 12.0, 5.0)]),
    d("sway", "Hand-held", "Movement", &[n("Distance", 0.0, 80.0, 14.0), n("Speed", 0.1, 4.0, 0.7)]),
    d("jelly", "Jelly", "Movement", &[p("Strength", 0.25), n("Speed", 0.5, 12.0, 4.0)]),
    d("wave", "Wave", "Bend", &[n("Height", 0.0, 100.0, 14.0), n("Length", 10.0, 800.0, 220.0), n("Speed", 0.0, 10.0, 2.0)]),
    d("bulge", "Big head", "Bend", &[pm("Strength", 0.6), p("Size", 0.4), at("Centre"), r(0.5)]),
    d("swirl", "Swirl", "Bend", &[a("Turn", 90.0), p("Size", 0.5), at("Centre"), r(0.5)]),
    d("fisheye", "Fisheye", "Bend", &[pm("Strength", 0.5)]),
    d("mirror", "Mirror", "Bend", &[k("Side", 3.0, "Left|Right|Top|Bottom")]),
    d("kaleido", "Kaleidoscope", "Bend", &[n("Pieces", 2.0, 16.0, 6.0), a("Turn", 0.0)]),
    d("tile", "Tiles", "Bend", &[n("Count", 1.0, 8.0, 3.0), s("Mirrored", 0.0)]),
    d("split", "Colour split", "Retro and glitch", &[n("Distance", 0.0, 80.0, 10.0), a("Direction", 0.0)]),
    d("glitch", "Glitch", "Retro and glitch", &[p("Strength", 0.5), n("Speed", 1.0, 30.0, 10.0), p("Blocks", 0.5)]),
    d("vhs", "Video tape", "Retro and glitch", &[p("Strength", 0.7), p("Noise", 0.4), p("Tearing", 0.3)]),
    d("crt", "Old screen", "Retro and glitch", &[p("Lines", 0.5), p("Curve", 0.3), p("Mask", 0.4)]),
    d("grain", "Film grain", "Retro and glitch", &[p("Strength", 0.25), n("Size", 1.0, 6.0, 1.6)]),
    d("pixel", "Big pixels", "Retro and glitch", &[n("Size", 1.0, 120.0, 12.0)]),
    d("handheld", "Pocket console", "Retro and glitch", &[n("Size", 1.0, 16.0, 5.0), k("Palette", 3.0, "Green|Grey|Dusk|Ice"), p("Dots", 0.6)]),
    d("halftone", "Comic dots", "Retro and glitch", &[n("Size", 3.0, 40.0, 9.0), a("Turn", 30.0), p("Strength", 0.8)]),
    d("ink", "Ink lines", "Style", &[p("Strength", 0.8), n("Width", 0.5, 6.0, 1.4), n("Steps", 2.0, 12.0, 6.0)]),
    d("manga", "Speed lines", "Style", &[p("Strength", 0.9), p("Open middle", 0.45), n("Speed", 0.0, 30.0, 12.0), at("Centre"), r(0.5), c("Colour", 1.0), r(1.0), r(1.0)]),
    d("outline", "Sticker edge", "Style", &[n("Width", 0.0, 60.0, 10.0), c("Colour", 1.0), r(1.0), r(1.0)]),
    d("shadow", "Shadow", "Style", &[n("Distance", 0.0, 120.0, 14.0), a("Direction", 60.0), n("Blur", 0.0, 80.0, 18.0), p("Strength", 0.55), c("Colour", 0.0), r(0.0), r(0.0)]),
    d("spot", "Look here", "Style", &[at("Centre"), r(0.5), p("Size", 0.22), p("Softness", 0.25), p("Dim the rest", 0.65)]),
    d("censor", "Censor", "Style", &[at("Centre"), r(0.5), p("Width", 0.2), p("Height", 0.14), n("Pixels", 4.0, 80.0, 24.0), k("Shape", 1.0, "Box|Oval")]),
    d("green", "Green screen", "Cut out", &[c("Colour", 0.05), r(0.72), r(0.15), p("Reach", 0.32), p("Softness", 0.12), p("Clean edges", 0.6)]),
    d("luma", "Cut out by brightness", "Cut out", &[p("Level", 0.15), p("Softness", 0.1), s("Cut the bright part", 0.0)]),
    d("shader", "Your own shader", "Cut out", &[]),
];
pub fn effect(id: &str) -> Option<&'static Def> { EFFECTS.iter().find(|d| d.id == id) }

/// What a shader of one's own starts with, and the values of its two uniforms.
pub const OWN: &str = "shader_type canvas_item;

uniform float strength : hint_range(0.0, 1.0) = 0.4;
uniform vec3 light : source_color = vec3(1.0, 0.75, 0.4);

void fragment() {
	vec2 uv = UV;
	uv.x += sin(uv.y * 20.0 + TIME * 3.0) * 0.01 * strength;
	vec4 c = texture(TEXTURE, uv);
	c.rgb = mix(c.rgb, c.rgb * light, strength);
	COLOR = c;
}
";
pub const OWN_SET: [f32; 4] = [0.4, 1.0, 0.75, 0.4];

pub const TRANSITIONS: &[Def] = &[
    d("fade", "Fade", "Soft", &[]),
    d("dip", "Through a colour", "Soft", &[c("Colour", 0.0), r(0.0), r(0.0)]),
    d("melt", "Melt", "Soft", &[]),
    d("push", "Push", "Move", &[k("Side", 3.0, "Left|Right|Up|Down")]),
    d("slide", "Slide over", "Move", &[k("Side", 3.0, "Left|Right|Up|Down")]),
    d("whip", "Whip", "Move", &[k("Side", 3.0, "Left|Right|Up|Down")]),
    d("zoom", "Zoom through", "Move", &[]),
    d("spin", "Spin", "Move", &[]),
    d("iris", "Closing circle", "Shapes", &[at("Centre"), r(0.5)]),
    d("wipe", "Wipe", "Shapes", &[a("Direction", 0.0), p("Softness", 0.05)]),
    d("clock", "Clock hand", "Shapes", &[]),
    d("blinds", "Blinds", "Shapes", &[n("Count", 2.0, 24.0, 8.0)]),
    d("glitchcut", "Glitch", "Loud", &[]),
    d("pixelcut", "Pixels", "Loud", &[]),
    d("flashcut", "Flash", "Loud", &[]),
    d("burn", "Burn", "Loud", &[]),
];
pub fn transition(id: &str) -> Option<&'static Def> { TRANSITIONS.iter().find(|d| d.id == id) }

pub const SOUND_EFFECTS: &[Def] = &[
    d("denoise", "Remove noise", "Voice", &[p("Strength", 0.85)]),
    d("voice", "Clear voice", "Voice", &[p("Strength", 0.6)]),
    d("level", "Even loudness", "Voice", &[p("Strength", 0.6)]),
    d("gate", "Silence the quiet parts", "Voice", &[n("Below, dB", -70.0, -15.0, -45.0)]),
    d("eq", "Tone", "Tone", &[n("Low, dB", -18.0, 18.0, 0.0), n("Middle, dB", -18.0, 18.0, 0.0), n("High, dB", -18.0, 18.0, 0.0)]),
    d("lowpass", "Muffled", "Tone", &[n("Up to, Hz", 150.0, 16000.0, 700.0)]),
    d("highpass", "Thin", "Tone", &[n("From, Hz", 20.0, 6000.0, 400.0)]),
    d("radio", "Radio", "Tone", &[p("Strength", 0.8)]),
    d("pitch", "Pitch", "Funny", &[n("Half steps", -12.0, 12.0, 5.0)]),
    d("robot", "Robot", "Funny", &[p("Strength", 0.8), n("Hz", 20.0, 200.0, 55.0)]),
    d("crush", "Loud and broken", "Funny", &[p("Strength", 0.5)]),
    d("echo", "Echo", "Rooms and echo", &[n("Delay, ms", 40.0, 900.0, 260.0), p("Again", 0.4), p("Strength", 0.4)]),
    d("reverb", "Room", "Rooms and echo", &[p("Size", 0.5), p("Strength", 0.3)]),
];
pub fn sound_effect(id: &str) -> Option<&'static Def> { SOUND_EFFECTS.iter().find(|d| d.id == id) }
