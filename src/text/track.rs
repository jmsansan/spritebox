//! Values that go from key to key: `1:0 5:-110 7:80:hit`.

use super::figure::{number, point, whole_number};
use super::lex::Token;
use super::{ErrorCode, Parsed};
use crate::figure::Point;

/// How a value gets to a key from the one before.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum How {
    /// Slow at both ends.
    Ease,
    /// Slow, then all at once: a blow.
    Hit,
    /// At once, then slower and slower.
    Settle,
    /// Past it, and back.
    Over,
    /// The same speed all the way.
    Even,
    /// Still until then.
    Hold,
}

const HOWS: [(&str, How); 6] = [
    ("ease", How::Ease),
    ("hit", How::Hit),
    ("settle", How::Settle),
    ("over", How::Over),
    ("even", How::Even),
    ("hold", How::Hold),
];

impl How {
    /// How much of the way is done, when `t` of the time is.
    fn part(self, t: f64) -> f64 {
        let left = 1.0 - t;
        match self {
            How::Ease => t * t * (3.0 - 2.0 * t),
            How::Hit => t * t * t,
            How::Settle => 1.0 - left * left * left,
            How::Over => 1.0 - left * left * (2.7 * left - 1.7),
            How::Even => t,
            How::Hold => 0.0,
        }
    }
}

/// A value, or two, over the frames of a motion.
#[derive(Clone, Debug)]
pub(super) struct Track(Vec<(f64, Point, How)>);

/// Whether a word is a key of a track.
pub(super) fn is_key(token: &Token) -> bool {
    token.text.contains(':')
}

impl Track {
    /// `FRAME:VALUE[:HOW] ...`, with `X,Y` for values when `pair`.
    pub fn parse(tokens: &[Token], pair: bool, last: u32) -> Parsed<Track> {
        let mut keys: Vec<(f64, Point, How)> = Vec::new();
        for &t in tokens {
            let mut fields = Vec::new();
            let mut start = 0;
            for text in t.text.split(':') {
                fields.push(Token {
                    text,
                    pos: t.at(start),
                });
                start += text.chars().count() + 1;
            }
            let (frame, value, how) = match fields[..] {
                [frame, value] => (frame, value, How::Ease),
                [frame, value, how] => {
                    let known = HOWS.iter().find(|h| h.0 == how.text);
                    let known = known.ok_or_else(|| {
                        let names: Vec<_> = HOWS.iter().map(|h| h.0).collect();
                        how.error(
                            ErrorCode::Syntax,
                            format!(
                                "Unknown way `{}` to get to a key; expected {}",
                                how.text,
                                names.join(", ")
                            ),
                        )
                    })?;
                    (frame, value, known.1)
                }
                _ => {
                    return Err(t.error(
                        ErrorCode::Syntax,
                        format!(
                            "Expected a key `FRAME:{}`, not `{}`",
                            if pair { "X,Y[:HOW]" } else { "DEGREES[:HOW]" },
                            t.text
                        ),
                    ));
                }
            };
            let at = whole_number(frame, 1, last as i64)? as f64;
            if keys.last().is_some_and(|k| k.0 >= at) {
                return Err(frame.error(
                    ErrorCode::InvalidArgument,
                    "Keys go in the order of their frames, one for each",
                ));
            }
            let value = if pair {
                point(value)?
            } else {
                (number(value)?, 0.0)
            };
            keys.push((at, value, how));
        }
        Ok(Track(keys))
    }

    /// The values of its keys, in order.
    pub fn values(&self) -> impl Iterator<Item = Point> + '_ {
        self.0.iter().map(|k| k.1)
    }

    /// The value at a frame, counted from 1.
    pub fn at(&self, frame: f64) -> Point {
        let next = self.0.iter().position(|k| k.0 > frame);
        let Some(next) = next else {
            return self.0.last().map_or((0.0, 0.0), |k| k.1);
        };
        let (b, to, how) = self.0[next];
        if next == 0 {
            return to;
        }
        let (a, from, _) = self.0[next - 1];
        let part = how.part((frame - a) / (b - a));
        (
            from.0 + (to.0 - from.0) * part,
            from.1 + (to.1 - from.1) * part,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Position;

    fn track(words: &str) -> Parsed<Track> {
        let pos = Position::new(1, 1);
        let all: Vec<Token> = words.split(' ').map(|text| Token { text, pos }).collect();
        Track::parse(&all, false, 12)
    }

    #[test]
    fn values_go_from_key_to_key() {
        let t = track("2:0 4:10:even 6:20:hold 8:0:hit").unwrap();
        let at = |f: f64| t.at(f).0;
        assert_eq!((at(0.0), at(2.0), at(3.0), at(4.0)), (0.0, 0.0, 5.0, 10.0));
        assert_eq!(
            (at(5.9), at(6.0), at(8.0), at(20.0)),
            (10.0, 20.0, 0.0, 0.0)
        );
        assert!(at(7.0) > 15.0, "a blow starts slow");
        let over = track("1:0 11:10:over").unwrap();
        assert!((1..11).any(|f| over.at(f as f64).0 > 10.0));
    }

    #[test]
    fn keys_are_checked() {
        for bad in [
            "1:0 1:4",
            "3:0 2:4",
            "0:1",
            "13:1",
            "1:x",
            "1:2:fast",
            "1:2:hit:3",
            "1:",
        ] {
            assert!(track(bad).is_err(), "{bad}");
        }
    }
}
