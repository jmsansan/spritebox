//! Where isometric things stand: what a game needs to put them on its tiles.

/// The way an isometric thing faces, on the screen: `x` runs to the south east and `y`
/// to the south west.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Facing {
    SouthEast,
    SouthWest,
    NorthWest,
    NorthEast,
}

impl Facing {
    /// In the order that clockwise quarter turns take them.
    pub const ALL: [Facing; 4] = [
        Facing::SouthEast,
        Facing::SouthWest,
        Facing::NorthWest,
        Facing::NorthEast,
    ];

    /// `se`, `sw`, `nw` or `ne`, as sprites are named: `chair.se`.
    pub fn name(self) -> &'static str {
        match self {
            Facing::SouthEast => "se",
            Facing::SouthWest => "sw",
            Facing::NorthWest => "nw",
            Facing::NorthEast => "ne",
        }
    }

    pub fn named(name: &str) -> Option<Facing> {
        Facing::ALL.into_iter().find(|f| f.name() == name)
    }

    /// After some clockwise quarter turns, seen from above.
    pub fn turned(self, quarters: usize) -> Facing {
        Facing::ALL[(self as usize + quarters % 4) % 4]
    }
}

/// Where an iso with a `footprint=` stands.
///
/// A game with the far corner of tile `(0, 0)` at `(x, y)` on the screen puts it on tile
/// `(column, row)` by drawing its sprite with its top left corner at
/// `x + (column - row) * tile - origin.0`, `y + (column + row) * tile / 2 - origin.1`.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Placement {
    /// The sprite, or the animation when the iso has frames: `chair.se`.
    pub name: String,
    /// The pixel of the sprite where the far corner of its ground is.
    pub origin: (i32, i32),
    /// The tiles it stands on: columns along `x`, rows along `y`, as it is turned.
    pub footprint: (u32, u32),
    /// The side of a tile: on the screen it is twice as wide, and as tall.
    pub tile: u32,
    /// The way it faces, when it is drawn from its four sides.
    pub facing: Option<Facing>,
}

impl Placement {
    /// Whether this, on tile `at`, is drawn before `other`, on tile `there`: it is
    /// farther from the viewer. Neither is before the other when they do not meet on the
    /// screen; two that share tiles, such as a cup on a table, are the game's to order.
    ///
    /// ```
    /// let document: spritebox::Document = "
    /// palette p
    ///   ramp wood abcd base=#a87556
    /// iso stool footprint=1x1 height=10
    ///   box seat at=2,2,0 size=12x12x10 ramp=wood
    /// ".parse()?;
    /// let stool = document.placement("stool").unwrap();
    /// assert!(stool.behind((0, 0), stool, (1, 0)));
    /// assert!(!stool.behind((1, 0), stool, (0, 0)));
    /// # Ok::<(), spritebox::Error>(())
    /// ```
    pub fn behind(&self, at: (i32, i32), other: &Placement, there: (i32, i32)) -> bool {
        let end = |a: i32, n: u32| a.saturating_add(n as i32);
        let far = |a: (i32, i32), p: &Placement, b: (i32, i32)| {
            (
                end(a.0, p.footprint.0) <= b.0,
                end(a.1, p.footprint.1) <= b.1,
            )
        };
        let (x, y) = far(at, self, there);
        let (other_x, other_y) = far(there, other, at);
        (x || y) && !other_x && !other_y
    }
}
