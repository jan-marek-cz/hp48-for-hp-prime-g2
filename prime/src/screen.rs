//! What the Prime's screen shows: the 48's LCD at twice its size, with the
//! annunciators above it and a short key legend below, or the help screen.

use embedded_graphics::{
    mono_font::{MonoFont, MonoTextStyle, iso_8859_1, iso_8859_7},
    pixelcolor::Rgb888,
    prelude::*,
    primitives::{Arc, Circle, Line, PrimitiveStyle, Rectangle, Triangle},
    text::{Baseline, Text},
};
use hp_prime_g2::display::Canvas;
use hp48_core::{Key, LCD_HEIGHT, LCD_WIDTH, Lcd};

use crate::keymap::LEGEND;

/// The LCD's pixels on the screen: each is 2 by 2.
const LCD_X: i32 = 29;
const LCD_Y: i32 = 28;
const SCALE: i32 = 2;
/// The glass around them, with the annunciators at its top.
const GLASS: Rectangle = Rectangle::new(Point::new(19, 4), Size::new(282, 158));
const ANNUNCIATOR_Y: i32 = 15;
const LEGEND_Y: i32 = 168;

const BODY: Rgb888 = Rgb888::new(0x2A, 0x29, 0x33);
const GLASS_COLOR: Rgb888 = Rgb888::new(0xB9, 0xC5, 0xA9);
const INK: Rgb888 = Rgb888::new(0x1C, 0x22, 0x20);
const TEXT: Rgb888 = Rgb888::new(0xC4, 0xC4, 0xCE);
const DIM: Rgb888 = Rgb888::new(0x80, 0x80, 0x8C);
const HIGHLIGHT: Rgb888 = Rgb888::new(0xF0, 0xC8, 0x48);
const WARNING: Rgb888 = Rgb888::new(0xF0, 0x70, 0x60);

/// The speeds to choose from in the help screen, with their keys. 64 is as
/// fast as the Prime can.
pub const SPEEDS: &[(hp_prime_g2::keypad::Key, u32, &str)] = {
    use hp_prime_g2::keypad::Key::*;
    &[
        (Num1, 1, "1x"),
        (Num2, 2, "2x"),
        (Num4, 4, "4x"),
        (Num8, 8, "8x"),
        (Num0, 64, "max"),
    ]
};

/// What is on the screen, to draw it again only when it changes. (There is
/// one at a time, so its size doesn't matter.)
#[allow(clippy::large_enum_variant)]
#[derive(Clone, PartialEq, Eq)]
pub enum View {
    Calculator { lcd: Lcd, speed: u32, behind: bool },
    Help { speed: u32 },
}

pub fn draw(canvas: &mut Canvas, view: &View) {
    match view {
        View::Calculator { lcd, speed, behind } => draw_calculator(canvas, lcd, *speed, *behind),
        View::Help { speed } => draw_help(canvas, *speed),
    }
}

/// The 48's menu key whose label is at this point of the screen.
pub fn menu_key_at(point: Point) -> Option<Key> {
    const KEYS: [Key; 6] = [Key::A, Key::B, Key::C, Key::D, Key::E, Key::F];
    let width = LCD_WIDTH as i32 * SCALE;
    // the menu line is the LCD's last 8 lines; be generous around it
    let menu_top = LCD_Y + (LCD_HEIGHT as i32 - 8) * SCALE;
    let inside = (LCD_X - 8..LCD_X + width + 8).contains(&point.x)
        && (menu_top - 12..GLASS.top_left.y + GLASS.size.height as i32 + 8).contains(&point.y);
    if !inside {
        return None;
    }
    let x = (point.x - LCD_X).clamp(0, width - 1);
    Some(KEYS[(x * 6 / width) as usize])
}

fn fill(canvas: &mut Canvas, x: i32, y: i32, w: u32, h: u32, color: Rgb888) {
    let Ok(()) = canvas.fill_solid(&Rectangle::new(Point::new(x, y), Size::new(w, h)), color);
}

fn text(canvas: &mut Canvas, font: &MonoFont, x: i32, y: i32, s: &str, color: Rgb888) -> i32 {
    let style = MonoTextStyle::new(font, color);
    let Ok(next) = Text::with_baseline(s, Point::new(x, y), style, Baseline::Top).draw(canvas);
    next.x
}

/// The LCD's dark pixels: darker the higher the 48's contrast.
fn ink(contrast: u8) -> Rgb888 {
    let t = (90 + 13 * u32::from(contrast)).min(256);
    let mix =
        |light: u8, dark: u8| ((u32::from(light) * (256 - t) + u32::from(dark) * t) / 256) as u8;
    Rgb888::new(
        mix(GLASS_COLOR.r(), INK.r()),
        mix(GLASS_COLOR.g(), INK.g()),
        mix(GLASS_COLOR.b(), INK.b()),
    )
}

fn draw_calculator(canvas: &mut Canvas, lcd: &Lcd, speed: u32, behind: bool) {
    let Ok(()) = canvas.clear(BODY);
    let Ok(()) = canvas.fill_solid(&GLASS, GLASS_COLOR);
    if lcd.on {
        let color = ink(lcd.contrast);
        draw_annunciators(canvas, lcd.annunciators, color);
        for (y, row) in lcd.pixels.iter().enumerate() {
            // runs of dark pixels
            let mut x = 0;
            while x < LCD_WIDTH {
                if !row[x] {
                    x += 1;
                    continue;
                }
                let start = x;
                while x < LCD_WIDTH && row[x] {
                    x += 1;
                }
                fill(
                    canvas,
                    LCD_X + start as i32 * SCALE,
                    LCD_Y + y as i32 * SCALE,
                    ((x - start) as i32 * SCALE) as u32,
                    SCALE as u32,
                    color,
                );
            }
        }
    }
    draw_legend(canvas, speed, behind);
}

/// Left shift, right shift, alpha, alert, busy, transmitting, from left to
/// right as on the 48.
fn draw_annunciators(canvas: &mut Canvas, bits: u8, color: Rgb888) {
    let width = LCD_WIDTH as i32 * SCALE;
    let y = ANNUNCIATOR_Y;
    let stroke = PrimitiveStyle::with_stroke(color, 2);
    let solid = PrimitiveStyle::with_fill(color);
    for bit in 0..6 {
        if bits & (1 << bit) == 0 {
            continue;
        }
        let x = LCD_X + width * (2 * bit + 1) / 12;
        match bit {
            0 | 1 => {
                // a bent arrow, to the left or to the right
                let d = if bit == 0 { -1 } else { 1 };
                let Ok(()) = Line::new(Point::new(x - 5 * d, y + 6), Point::new(x - 5 * d, y - 2))
                    .into_styled(stroke)
                    .draw(canvas);
                let Ok(()) = Line::new(Point::new(x - 5 * d, y - 2), Point::new(x + 3 * d, y - 2))
                    .into_styled(stroke)
                    .draw(canvas);
                let Ok(()) = Triangle::new(
                    Point::new(x + 8 * d, y - 2),
                    Point::new(x + 3 * d, y - 7),
                    Point::new(x + 3 * d, y + 3),
                )
                .into_styled(solid)
                .draw(canvas);
            }
            2 => {
                text(
                    canvas,
                    &iso_8859_7::FONT_9X15_BOLD,
                    x - 4,
                    y - 8,
                    "\u{3b1}",
                    color,
                );
            }
            3 => {
                // a bell's sound: a dot between two arcs
                let Ok(()) = Circle::with_center(Point::new(x, y), 6)
                    .into_styled(solid)
                    .draw(canvas);
                let Ok(()) = Arc::with_center(Point::new(x, y), 15, (-45.0).deg(), 90.0.deg())
                    .into_styled(stroke)
                    .draw(canvas);
                let Ok(()) = Arc::with_center(Point::new(x, y), 15, 135.0.deg(), 90.0.deg())
                    .into_styled(stroke)
                    .draw(canvas);
            }
            4 => {
                // an hourglass
                for d in [-1, 1] {
                    let Ok(()) = Triangle::new(
                        Point::new(x - 5, y + 7 * d),
                        Point::new(x + 5, y + 7 * d),
                        Point::new(x, y),
                    )
                    .into_styled(solid)
                    .draw(canvas);
                }
            }
            _ => {
                // arrows both ways
                let Ok(()) = Line::new(Point::new(x - 6, y), Point::new(x + 6, y))
                    .into_styled(stroke)
                    .draw(canvas);
                for d in [-1, 1] {
                    let Ok(()) = Triangle::new(
                        Point::new(x + 10 * d, y),
                        Point::new(x + 5 * d, y - 5),
                        Point::new(x + 5 * d, y + 5),
                    )
                    .into_styled(solid)
                    .draw(canvas);
                }
            }
        }
    }
}

/// The keys that are not what they say, in short.
fn draw_legend(canvas: &mut Canvas, speed: u32, behind: bool) {
    let font = &iso_8859_1::FONT_6X10;
    let lines = [
        "Vars Toolbox Template x,t,n a b/c LOG: A to F",
        "Apps MTH  Symb PRG  Plot CST  Home VAR  Menu NXT",
        "Num '  View STO  CAS EVAL  ( ) DEL  LN 1/x  x\u{b2} \u{221a}",
        "Shift: left shift  \",\": right shift  Esc: ON",
    ];
    for (i, line) in lines.iter().enumerate() {
        let y = LEGEND_Y + 12 * i as i32;
        // the 48's key after each Prime key in another colour
        let mut x = 6;
        for (j, word) in line.split("  ").enumerate() {
            if j > 0 {
                x += 12;
            }
            x = legend_entry(canvas, font, x, y, word);
        }
    }
    let y = LEGEND_Y + 12 * 4 + 4;
    text(
        canvas,
        font,
        6,
        y,
        "Help: all keys, speed, turning off",
        DIM,
    );
    let label = SPEEDS.iter().find(|s| s.1 == speed).map_or("", |s| s.2);
    let status_color = if behind { WARNING } else { DIM };
    let status = if behind { "too slow" } else { label };
    if speed != 1 || behind {
        text(
            canvas,
            font,
            314 - 6 * status.len() as i32,
            y,
            status,
            status_color,
        );
    }
}

/// "Prime 48" with the 48's part in the highlight colour; a colon separates
/// them where the 48's part has blanks.
fn legend_entry(canvas: &mut Canvas, font: &MonoFont, x: i32, y: i32, entry: &str) -> i32 {
    let (prime, key) = match entry.split_once(": ") {
        Some((prime, key)) => (prime, key),
        None => entry.rsplit_once(' ').unwrap_or((entry, "")),
    };
    let mut x = text(canvas, font, x, y, prime, TEXT);
    x += 6;
    // the square root sign is not in the font
    if key == "\u{221a}" {
        let style = PrimitiveStyle::with_stroke(HIGHLIGHT, 1);
        let points = [(0, 5), (2, 8), (5, 0), (9, 0)];
        for w in points.windows(2) {
            let Ok(()) = Line::new(
                Point::new(x + w[0].0, y + w[0].1),
                Point::new(x + w[1].0, y + w[1].1),
            )
            .into_styled(style)
            .draw(canvas);
        }
        return x + 10;
    }
    text(canvas, font, x, y, key, HIGHLIGHT)
}

fn draw_help(canvas: &mut Canvas, speed: u32) {
    let Ok(()) = canvas.clear(BODY);
    let font = &iso_8859_1::FONT_6X10;
    text(
        canvas,
        &iso_8859_1::FONT_7X13_BOLD,
        6,
        4,
        "HP 48G+ on the Prime: the keys",
        TEXT,
    );
    let rows = LEGEND.len().div_ceil(2);
    for (i, (prime, key)) in LEGEND.iter().enumerate() {
        let x = if i < rows { 6 } else { 166 };
        let y = 23 + 11 * (i % rows) as i32;
        text(canvas, font, x, y, prime, TEXT);
        text(canvas, font, x + 60, y, key, HIGHLIGHT);
    }
    let mut y = 23 + 11 * rows as i32 + 4;
    text(
        canvas,
        font,
        6,
        y,
        "The rest: the same label. A to F: touch the menu",
        TEXT,
    );
    y += 12;
    text(canvas, font, 6, y, "labels on the screen, too.", TEXT);
    y += 12;
    text(
        canvas,
        font,
        6,
        y,
        "The 48 off: \",\" (right shift), then On.",
        TEXT,
    );
    y += 14;
    let mut x = text(canvas, font, 6, y, "Speed:", TEXT) + 6;
    for (key, factor, label) in SPEEDS {
        let color = if *factor == speed { HIGHLIGHT } else { DIM };
        x = text(canvas, font, x, y, label, color);
        x = text(canvas, font, x, y, "(", DIM);
        x = text(canvas, font, x, y, key.label(), DIM);
        x = text(canvas, font, x, y, ")", DIM) + 6;
    }
    y += 14;
    text(
        canvas,
        font,
        6,
        y,
        "Shift, then On: turn the Prime off. The 48's",
        TEXT,
    );
    y += 12;
    text(canvas, font, 6, y, "memory is lost then.", TEXT);
    y += 14;
    text(canvas, font, 6, y, "Help or Esc: back to the 48", TEXT);
}
