//! From the two Touch controllers to an Xbox pad (no Windows, no OpenXR here: plain numbers).
//!
//! The Touch pair has every analog control of an Xbox pad but fewer buttons: no direction pad
//! and one menu button instead of two. The layout:
//!
//! | Xbox pad            | Touch                                                    |
//! |---------------------|----------------------------------------------------------|
//! | left / right stick  | left / right stick                                       |
//! | LT / RT             | left / right trigger                                     |
//! | LB / RB             | left / right grip                                        |
//! | A B / X Y           | A B (right hand) / X Y (left hand)                       |
//! | L3                  | press the left stick                                     |
//! | R3                  | press the right stick briefly and let go                 |
//! | Start (Menu)        | the left hand's menu button                              |
//! | direction pad       | hold the right stick pressed and push the left stick     |
//! | Back (View)         | hold the right stick pressed and press the menu button   |
//!
//! The right stick's press is the "shift" of this layout: while it is held the left stick is the
//! direction pad (and does not move the character), and only a short press with nothing else is
//! passed on as R3, when it is let go.

pub const DPAD_UP: u16 = 0x0001;
pub const DPAD_DOWN: u16 = 0x0002;
pub const DPAD_LEFT: u16 = 0x0004;
pub const DPAD_RIGHT: u16 = 0x0008;
pub const START: u16 = 0x0010;
pub const BACK: u16 = 0x0020;
pub const LEFT_THUMB: u16 = 0x0040;
pub const RIGHT_THUMB: u16 = 0x0080;
pub const LEFT_SHOULDER: u16 = 0x0100;
pub const RIGHT_SHOULDER: u16 = 0x0200;
pub const A: u16 = 0x1000;
pub const B: u16 = 0x2000;
pub const X: u16 = 0x4000;
pub const Y: u16 = 0x8000;

/// A grip counts as pressed from here, and as let go below [`GRIP_OFF`].
const GRIP_ON: f32 = 0.6;
const GRIP_OFF: f32 = 0.4;
/// The left stick counts as a direction of the direction pad from here (and no longer below
/// [`DPAD_OFF`]), while the shift is held.
const DPAD_ON: f32 = 0.55;
const DPAD_OFF: f32 = 0.35;
/// A press of the right stick shorter than this, with nothing else, is an R3 press.
const TAP_MS: u64 = 400;
/// How long that R3 press lasts for the game.
const PULSE_MS: u64 = 150;

/// What the two controllers say at one moment. Sticks: x to the right, y forward, -1 to 1.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Touch {
    pub left_stick: [f32; 2],
    pub right_stick: [f32; 2],
    pub left_trigger: f32,
    pub right_trigger: f32,
    pub left_grip: f32,
    pub right_grip: f32,
    pub a: bool,
    pub b: bool,
    pub x: bool,
    pub y: bool,
    pub menu: bool,
    pub left_click: bool,
    pub right_click: bool,
}

/// An Xbox pad as XInput gives it.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Pad {
    pub buttons: u16,
    pub lt: u8,
    pub rt: u8,
    pub lx: i16,
    pub ly: i16,
    pub rx: i16,
    pub ry: i16,
}

impl Pad {
    /// Both pads at once: every button of either, the deeper trigger, the stick pushed further.
    pub fn merged(self, other: Pad) -> Pad {
        fn further(a: (i16, i16), b: (i16, i16)) -> (i16, i16) {
            let m = |s: (i16, i16)| i64::from(s.0).pow(2) + i64::from(s.1).pow(2);
            if m(b) > m(a) {
                b
            } else {
                a
            }
        }
        let (lx, ly) = further((self.lx, self.ly), (other.lx, other.ly));
        let (rx, ry) = further((self.rx, self.ry), (other.rx, other.ry));
        Pad {
            buttons: self.buttons | other.buttons,
            lt: self.lt.max(other.lt),
            rt: self.rt.max(other.rt),
            lx,
            ly,
            rx,
            ry,
        }
    }
}

fn unit(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

fn trigger(v: f32) -> u8 {
    (unit(v).max(0.0) * 255.0).round() as u8
}

/// A stick as XInput counts it, with a round dead zone of `dead` taken out of the middle (what
/// is left is stretched over the whole range, so there is no jump at its edge).
fn stick(v: [f32; 2], dead: f32) -> (i16, i16) {
    let (x, y) = (unit(v[0]), unit(v[1]));
    let len = (x * x + y * y).sqrt();
    let dead = dead.clamp(0.0, 0.9);
    if len <= dead || len <= f32::EPSILON {
        return (0, 0);
    }
    let scale = ((len - dead) / (1.0 - dead)).min(1.0) / len;
    let to = |v: f32| (v * scale * 32767.0).round().clamp(-32767.0, 32767.0) as i16;
    (to(x), to(y))
}

/// What is remembered from one moment to the next.
#[derive(Default)]
pub struct Mapper {
    lb: bool,
    rb: bool,
    /// The direction pad's four directions, each with its own hysteresis.
    dpad: u16,
    /// Since when the right stick is pressed (milliseconds).
    shift_since: Option<u64>,
    /// Something else was done while it was pressed: letting go is then no R3 press.
    chord: bool,
    /// The R3 press of a short press lasts until then.
    pulse_until: u64,
}

impl Mapper {
    /// The pad for what the controllers say at `now_ms` (any clock that only goes forward).
    pub fn map(&mut self, t: &Touch, now_ms: u64, dead_zone: f32) -> Pad {
        let mut buttons = 0u16;
        let mut set = |on: bool, bit: u16| {
            if on {
                buttons |= bit;
            }
        };
        set(t.a, A);
        set(t.b, B);
        set(t.x, X);
        set(t.y, Y);
        set(t.left_click, LEFT_THUMB);

        self.lb = unit(t.left_grip) >= if self.lb { GRIP_OFF } else { GRIP_ON };
        self.rb = unit(t.right_grip) >= if self.rb { GRIP_OFF } else { GRIP_ON };
        set(self.lb, LEFT_SHOULDER);
        set(self.rb, RIGHT_SHOULDER);

        let (mut lx, mut ly) = stick(t.left_stick, dead_zone);
        let (rx, ry) = stick(t.right_stick, dead_zone);

        if t.right_click {
            self.shift_since.get_or_insert(now_ms);
            // The left stick is the direction pad, and the character stands still meanwhile.
            let (x, y) = (unit(t.left_stick[0]), unit(t.left_stick[1]));
            for (value, bit) in [
                (y, DPAD_UP),
                (-y, DPAD_DOWN),
                (-x, DPAD_LEFT),
                (x, DPAD_RIGHT),
            ] {
                let on = value
                    >= if self.dpad & bit != 0 {
                        DPAD_OFF
                    } else {
                        DPAD_ON
                    };
                self.dpad = if on {
                    self.dpad | bit
                } else {
                    self.dpad & !bit
                };
            }
            (lx, ly) = (0, 0);
            set(t.menu, BACK);
            if self.dpad != 0 || t.menu {
                self.chord = true;
            }
            buttons |= self.dpad;
        } else {
            if let Some(since) = self.shift_since.take() {
                if !self.chord && now_ms.saturating_sub(since) < TAP_MS {
                    self.pulse_until = now_ms + PULSE_MS;
                }
            }
            self.chord = false;
            self.dpad = 0;
            set(t.menu, START);
        }
        if now_ms < self.pulse_until {
            buttons |= RIGHT_THUMB;
        }

        Pad {
            buttons,
            lt: trigger(t.left_trigger),
            rt: trigger(t.right_trigger),
            lx,
            ly,
            rx,
            ry,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEAD: f32 = 0.1;

    #[test]
    fn plain_controls_map_one_to_one() {
        let mut m = Mapper::default();
        let t = Touch {
            left_stick: [0.0, 1.0],
            right_stick: [-1.0, 0.0],
            left_trigger: 1.0,
            right_trigger: 0.5,
            a: true,
            y: true,
            menu: true,
            left_click: true,
            ..Touch::default()
        };
        let p = m.map(&t, 0, DEAD);
        assert_eq!(p.buttons, A | Y | START | LEFT_THUMB);
        assert_eq!((p.lx, p.ly), (0, 32767));
        assert_eq!((p.rx, p.ry), (-32767, 0));
        assert_eq!((p.lt, p.rt), (255, 128));
    }

    #[test]
    fn dead_zone_and_bad_numbers() {
        assert_eq!(stick([0.05, -0.05], DEAD), (0, 0));
        assert_eq!(stick([f32::NAN, 0.0], DEAD), (0, 0));
        assert_eq!(stick([2.0, 0.0], DEAD), (32767, 0));
        // Just past the dead zone: small, no jump.
        let (x, _) = stick([0.11, 0.0], DEAD);
        assert!(x > 0 && x < 1000, "{x}");
        // A diagonal pushed to the corner does not overflow.
        let (x, y) = stick([1.0, 1.0], DEAD);
        assert!(x > 20000 && y > 20000, "{x} {y}");
        assert_eq!(trigger(f32::NAN), 0);
        assert_eq!(trigger(-1.0), 0);
    }

    #[test]
    fn grips_have_hysteresis() {
        let mut m = Mapper::default();
        let grip = |m: &mut Mapper, v: f32| {
            m.map(
                &Touch {
                    left_grip: v,
                    ..Touch::default()
                },
                0,
                DEAD,
            )
            .buttons
                & LEFT_SHOULDER
                != 0
        };
        assert!(!grip(&mut m, 0.5));
        assert!(grip(&mut m, 0.7));
        assert!(grip(&mut m, 0.5));
        assert!(!grip(&mut m, 0.3));
    }

    #[test]
    fn short_press_of_the_right_stick_is_r3_when_let_go() {
        let mut m = Mapper::default();
        let down = Touch {
            right_click: true,
            ..Touch::default()
        };
        let up = Touch::default();
        assert_eq!(m.map(&down, 1000, DEAD).buttons, 0);
        assert_eq!(m.map(&down, 1100, DEAD).buttons, 0);
        assert_eq!(m.map(&up, 1200, DEAD).buttons, RIGHT_THUMB);
        assert_eq!(m.map(&up, 1300, DEAD).buttons, RIGHT_THUMB);
        assert_eq!(m.map(&up, 1351, DEAD).buttons, 0);
    }

    #[test]
    fn long_press_alone_is_nothing() {
        let mut m = Mapper::default();
        let down = Touch {
            right_click: true,
            ..Touch::default()
        };
        m.map(&down, 0, DEAD);
        assert_eq!(m.map(&Touch::default(), 500, DEAD).buttons, 0);
    }

    #[test]
    fn shift_turns_the_left_stick_into_the_direction_pad() {
        let mut m = Mapper::default();
        let hold = |x: f32, y: f32| Touch {
            right_click: true,
            left_stick: [x, y],
            ..Touch::default()
        };
        let p = m.map(&hold(0.0, 1.0), 0, DEAD);
        assert_eq!(p.buttons, DPAD_UP);
        assert_eq!((p.lx, p.ly), (0, 0));
        // Hysteresis: still up at 0.4, gone at 0.3.
        assert_eq!(m.map(&hold(0.0, 0.4), 10, DEAD).buttons, DPAD_UP);
        assert_eq!(m.map(&hold(0.0, 0.3), 20, DEAD).buttons, 0);
        assert_eq!(m.map(&hold(-1.0, 0.0), 30, DEAD).buttons, DPAD_LEFT);
        assert_eq!(
            m.map(&hold(0.8, -0.8), 40, DEAD).buttons,
            DPAD_RIGHT | DPAD_DOWN
        );
        // Let go quickly after a chord: no R3 press, and the stick moves the character again.
        let p = m.map(
            &Touch {
                left_stick: [0.0, 1.0],
                ..Touch::default()
            },
            50,
            DEAD,
        );
        assert_eq!(p.buttons, 0);
        assert_eq!(p.ly, 32767);
    }

    #[test]
    fn shift_and_menu_is_back() {
        let mut m = Mapper::default();
        let p = m.map(
            &Touch {
                right_click: true,
                menu: true,
                ..Touch::default()
            },
            0,
            DEAD,
        );
        assert_eq!(p.buttons, BACK);
        assert_eq!(m.map(&Touch::default(), 100, DEAD).buttons, 0);
    }

    #[test]
    fn merged_takes_the_most_of_both() {
        let a = Pad {
            buttons: A,
            lt: 10,
            rt: 200,
            lx: 100,
            ly: 0,
            rx: 0,
            ry: -30000,
        };
        let b = Pad {
            buttons: START,
            lt: 50,
            rt: 0,
            lx: 0,
            ly: -20000,
            rx: 10,
            ry: 10,
        };
        let m = a.merged(b);
        assert_eq!(m.buttons, A | START);
        assert_eq!((m.lt, m.rt), (50, 200));
        assert_eq!((m.lx, m.ly), (0, -20000));
        assert_eq!((m.rx, m.ry), (0, -30000));
        assert_eq!(a.merged(Pad::default()), a);
    }
}
