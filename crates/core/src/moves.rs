//! Ready-made ways for a clip to come in and leave, and for letters to appear.
use crate::Ease;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Move { Fade, Left, Right, Up, Down, Grow, Shrink, Pop, Spin, Drop, Swing, Slam, Blur, Roll, Flicker, /// Letters only: one after another, as if typed.
    Type }
impl Move {
    pub const CLIP: [Move; 15] = [Move::Fade, Move::Pop, Move::Grow, Move::Shrink, Move::Left, Move::Right, Move::Up, Move::Down, Move::Drop, Move::Slam, Move::Swing, Move::Spin, Move::Roll, Move::Blur, Move::Flicker];
    pub fn name(self) -> &'static str { match self { Move::Fade => "Fade", Move::Left => "From the left", Move::Right => "From the right", Move::Up => "From below", Move::Down => "From above", Move::Grow => "Grow", Move::Shrink => "Shrink", Move::Pop => "Pop", Move::Spin => "Spin", Move::Drop => "Drop", Move::Swing => "Swing", Move::Slam => "Slam", Move::Blur => "Blur", Move::Roll => "Roll", Move::Flicker => "Flicker", Move::Type => "Type" } }
}
/// What is added to a thing while it comes or goes. Distances count in heights of the picture.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shift { pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub turn: f32, pub see: f32, pub blur: f32 }
impl Shift {
    pub const STILL: Shift = Shift { x: 0.0, y: 0.0, w: 1.0, h: 1.0, turn: 0.0, see: 1.0, blur: 0.0 };
    pub fn and(self, o: Shift) -> Shift { Shift { x: self.x + o.x, y: self.y + o.y, w: self.w * o.w, h: self.h * o.h, turn: self.turn + o.turn, see: self.see * o.see, blur: self.blur + o.blur } }
}
/// `u` goes from 0, not there yet, to 1, all there. Leaving is the same way back.
pub fn shift(m: Move, u: f32, coming: bool) -> Shift {
    let s = Shift::STILL;
    if u >= 1.0 { return s; }
    let u = u.max(0.0);
    let out = |u: f32| 1.0 - (1.0 - u).powi(3);
    let soft = if coming { out(u) } else { 1.0 - (1.0 - u) * (1.0 - u) };
    let see = (u * 3.0).min(1.0);
    match m {
        Move::Fade | Move::Type => Shift { see: u, ..s },
        Move::Left => Shift { x: -(1.0 - soft) * 0.6, see, ..s },
        Move::Right => Shift { x: (1.0 - soft) * 0.6, see, ..s },
        Move::Up => Shift { y: (1.0 - soft) * 0.4, see, ..s },
        Move::Down => Shift { y: -(1.0 - soft) * 0.4, see, ..s },
        Move::Grow => Shift { w: soft.max(1e-3), h: soft.max(1e-3), see, ..s },
        Move::Shrink => { let k = 1.0 + (1.0 - soft) * 1.2; Shift { w: k, h: k, see: u, ..s } }
        Move::Pop => { let k = if coming { Ease::Over.at(u).max(1e-3) } else { soft.max(1e-3) }; Shift { w: k, h: k, see: (u * 5.0).min(1.0), ..s } }
        Move::Spin => Shift { w: soft.max(1e-3), h: soft.max(1e-3), turn: (1.0 - soft) * -360.0, see, ..s },
        Move::Drop => Shift { y: -(1.0 - if coming { Ease::Bounce.at(u) } else { soft }) * 1.1, ..s },
        Move::Swing => Shift { turn: if coming { (1.0 - Ease::Spring.at(u)) * -55.0 } else { (1.0 - soft) * 40.0 }, see, ..s },
        Move::Slam => { let k = 1.0 + (1.0 - (u * 1.6).min(1.0).powi(3)) * 3.0; let j = if u > 0.62 && coming { (1.0 - u) * (u * 90.0).sin() * 0.05 } else { 0.0 }; Shift { w: k, h: k, x: j, y: j * 0.6, see: (u * 4.0).min(1.0), ..s } }
        Move::Blur => Shift { blur: (1.0 - soft) * 60.0, see: u, ..s },
        Move::Roll => Shift { h: soft.max(1e-3), see, ..s },
        Move::Flicker => Shift { see: if (u * 13.0) as i32 % 3 == 1 { 0.15 } else { (u * 2.0).min(1.0) }, ..s },
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum By { #[default] Letter, Word, Line, All }
