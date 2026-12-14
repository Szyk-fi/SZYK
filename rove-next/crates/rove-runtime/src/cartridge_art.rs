//! Small, bounded renderer-independent vector scene. No external resources.
use rove_sdk::app::Descriptor;

pub const MAX_SHAPES: usize = 32;
pub const EXTENT: u16 = 1000;
pub const MAX_BITMAPS: usize = 2;
pub const BITMAP_HEX: usize = 16 * 16 * 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Rect,
    Ellipse,
    Line,
    Bar,
    Meter,
    Pulse,
    Bitmap,
}

impl Kind {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "rect" => Some(Self::Rect),
            "ellipse" => Some(Self::Ellipse),
            "line" => Some(Self::Line),
            "bar" => Some(Self::Bar),
            "meter" => Some(Self::Meter),
            "pulse" => Some(Self::Pulse),
            "bitmap" => Some(Self::Bitmap),
            _ => None,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Rect => "rect",
            Self::Ellipse => "ellipse",
            Self::Line => "line",
            Self::Bar => "bar",
            Self::Meter => "meter",
            Self::Pulse => "pulse",
            Self::Bitmap => "bitmap",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    kind: Kind,
    coordinates: [u16; 4],
    rgb: u32,
    control: Option<String>,
}

impl Shape {
    /// Four integer coordinates in a square 1000-unit design space.
    /// Rect/ellipse/bar use x, y, width, height; line uses two endpoints.
    /// Bar binds a control; meter binds protected preview audio telemetry.
    pub fn parse(descriptor: &Descriptor, text: &str) -> Option<Self> {
        let mut fields = text.split(' ');
        let kind = Kind::parse(fields.next()?)?;
        let mut coordinates = [0; 4];
        for value in &mut coordinates {
            let field = fields.next()?;
            if field.is_empty() || !field.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            *value = field.parse().ok()?;
            if *value > EXTENT {
                return None;
            }
        }
        let [x, y, a, b] = coordinates;
        if kind == Kind::Line {
            if x == a && y == b {
                return None;
            }
        } else if a == 0 || b == 0 || x + a > EXTENT || y + b > EXTENT {
            return None;
        }
        let color = fields.next()?;
        if kind == Kind::Bitmap {
            if color.len() != BITMAP_HEX
                || !color.bytes().all(|b| b.is_ascii_hexdigit())
                || fields.next().is_some()
            {
                return None;
            }
            return Some(Self {
                kind,
                coordinates,
                rgb: 0,
                control: Some(color.to_ascii_lowercase()),
            });
        }
        if color.len() != 6 || !color.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let rgb = u32::from_str_radix(color, 16).ok()?;
        let control = if kind == Kind::Bar {
            let key = fields.next()?;
            descriptor.control(key)?;
            Some(key.to_owned())
        } else if kind == Kind::Meter {
            let key = fields.next()?;
            if !valid_meter(key) {
                return None;
            }
            Some(key.to_owned())
        } else if kind == Kind::Pulse {
            let period = fields.next()?;
            if !period.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let period: u16 = period.parse().ok()?;
            if !(1000..=10000).contains(&period) {
                return None;
            }
            Some(period.to_string())
        } else {
            None
        };
        if fields.next().is_some() {
            return None;
        }
        Some(Self {
            kind,
            coordinates,
            rgb,
            control,
        })
    }

    pub fn reactive(&self) -> bool {
        self.kind == Kind::Meter
    }

    pub fn animated(&self) -> bool {
        self.kind == Kind::Pulse
    }

    pub fn bitmap(&self) -> bool {
        self.kind == Kind::Bitmap
    }

    pub fn encode(&self) -> String {
        let [x, y, a, b] = self.coordinates;
        if self.bitmap() {
            return format!(
                "bitmap {x} {y} {a} {b} {}",
                self.control.as_deref().unwrap_or_default()
            );
        }
        let mut text = format!("{} {x} {y} {a} {b} {:06x}", self.kind.key(), self.rgb);
        if let Some(key) = &self.control {
            text.push(' ');
            text.push_str(key);
        }
        text
    }
}

fn valid_meter(value: &str) -> bool {
    if matches!(value, "peak" | "rms") {
        return true;
    }
    value.strip_prefix("fft:").is_some_and(|bin| {
        !bin.is_empty()
            && bin.bytes().all(|b| b.is_ascii_digit())
            && bin.parse::<usize>().is_ok_and(|index| index <= 512)
    })
}

/// Renderer-independent, host-owned visual tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Mint,
    Amber,
    Ice,
    Magenta,
    Mono,
}

impl Theme {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "mint" => Some(Self::Mint),
            "amber" => Some(Self::Amber),
            "ice" => Some(Self::Ice),
            "magenta" => Some(Self::Magenta),
            "mono" => Some(Self::Mono),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Mint => "mint",
            Self::Amber => "amber",
            Self::Ice => "ice",
            Self::Magenta => "magenta",
            Self::Mono => "mono",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widget {
    Slider,
    Knob,
}

impl Widget {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "slider" => Some(Self::Slider),
            "knob" => Some(Self::Knob),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Slider => "slider",
            Self::Knob => "knob",
        }
    }
}
