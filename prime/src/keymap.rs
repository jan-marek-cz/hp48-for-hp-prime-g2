//! Which key of the Prime is which key of the 48.
//!
//! Keys with the same label are the same key. The 48's menu keys A to F are
//! the five keys of the Prime's top row below the arrows and LOG, and its
//! menu labels on the screen can be touched as well. The others go by place
//! (Apps, Symb, ... for the 48's second row) or by meaning (Esc is ON).

use hp_prime_g2::keypad::Key as P;
use hp48_core::Key as K;

/// The 48's key for a key of the Prime. `None` for Help, which opens the
/// emulator's own screen.
pub fn key_48(key: P) -> Option<K> {
    Some(match key {
        P::Vars => K::A,
        P::Toolbox => K::B,
        P::Template => K::C,
        P::Variable => K::D,
        P::Fraction => K::E,
        P::Log => K::F,

        P::Apps => K::Mth,
        P::Symb => K::Prg,
        P::Plot => K::Cst,
        P::Home => K::Var,
        P::Up => K::Up,
        P::Menu => K::Nxt,

        P::Num => K::Quote,
        P::View => K::Sto,
        P::Cas => K::Eval,
        P::Left => K::Left,
        P::Down => K::Down,
        P::Right => K::Right,

        P::Sin => K::Sin,
        P::Cos => K::Cos,
        P::Tan => K::Tan,
        P::Square => K::Sqrt,
        P::Power => K::Power,
        P::Ln => K::Inverse,

        P::Enter => K::Enter,
        P::PlusMinus => K::Neg,
        P::Eex => K::Eex,
        P::Parentheses => K::Del,
        P::Backspace => K::Backspace,

        P::Alpha => K::Alpha,
        P::Num7 => K::Num7,
        P::Num8 => K::Num8,
        P::Num9 => K::Num9,
        P::Divide => K::Divide,

        P::Shift => K::LeftShift,
        P::Num4 => K::Num4,
        P::Num5 => K::Num5,
        P::Num6 => K::Num6,
        P::Multiply => K::Multiply,

        P::Comma => K::RightShift,
        P::Num1 => K::Num1,
        P::Num2 => K::Num2,
        P::Num3 => K::Num3,
        P::Minus => K::Minus,

        P::Esc => K::On,
        P::Num0 => K::Num0,
        P::Dot => K::Dot,
        P::Space => K::Space,
        P::Plus => K::Plus,

        P::Help => return None,
    })
}

/// The keys of the Prime that don't say what they are on the 48, for the
/// help screen: Prime label, 48 label (ISO 8859-1, as the font).
pub const LEGEND: &[(&str, &str)] = &[
    ("Vars", "A"),
    ("Toolbox", "B"),
    ("Template", "C"),
    ("x,t,n", "D"),
    ("a b/c", "E"),
    ("LOG", "F"),
    ("Apps", "MTH"),
    ("Symb", "PRG"),
    ("Plot", "CST"),
    ("Home", "VAR"),
    ("Menu", "NXT"),
    ("Num", "'"),
    ("View", "STO"),
    ("CAS", "EVAL"),
    ("x\u{b2}", "square root"),
    ("x^y", "y^x"),
    ("LN", "1/x"),
    ("( )", "DEL"),
    ("Shift", "left shift"),
    (",", "right shift"),
    ("On, Esc", "ON"),
];
