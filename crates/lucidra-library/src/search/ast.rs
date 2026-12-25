// SPDX-License-Identifier: GPL-3.0-or-later
//! The query as a tree (PLAN.md §7, AC-SR-4): what the parser makes and the SQL builder reads.

/// A search query. `expr` is `None` when nothing in the text can match (blank, only marks).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Query {
    pub expr: Option<Expr>,
}

/// A term, a negation, or terms joined by AND (a space) or OR.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Text(Text),
    Filter(Filter),
    Not(Box<Expr>),
    And(Vec<Expr>),
    Or(Vec<Expr>),
}

/// Free text for the FTS5 index: a word (prefix match) or a quoted phrase (words in order, the
/// last one a prefix).
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub words: Vec<String>,
}

/// A comparison operator of a number token (`>=3440`; no operator is `=`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Lt,
    Le,
    Eq,
    Ge,
    Gt,
}

/// An operator and its number.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cmp {
    pub op: Op,
    pub value: f64,
}

/// What `type:` names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Image,
    Video,
    Audio,
    Raw,
    Gif,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orient {
    Portrait,
    Landscape,
    Square,
}

/// The long-edge classes of `res:` (name, pixels), smallest first.
pub const CLASSES: [(&str, u32); 5] = [
    ("720p", 1280),
    ("1080p", 1920),
    ("2k", 2560),
    ("4k", 3840),
    ("8k", 7680),
];

/// What `is:` names besides the shapes: a flag of the asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    Favorite,
    Screenshot,
    Selfie,
    Burst,
    Panorama,
}

/// A token of the query language.
#[derive(Debug, Clone, PartialEq)]
pub enum Filter {
    Type(Vec<Type>),
    /// Lower-case extensions, no dot.
    Ext(Vec<String>),
    /// Taken (or modified) between two instants, UTC seconds: from (inclusive), to (exclusive).
    Date {
        from: Option<i64>,
        to: Option<i64>,
    },
    Orient(Orient),
    /// Width over height: `Eq` matches within 2 %.
    Ratio(Cmp),
    /// The long edge against a class's pixels: `Eq` is the class up to the next one.
    Res(Cmp),
    Width(Cmp),
    Height(Cmp),
    Camera(String),
    Lens(String),
    /// `is:favorite`, `is:screenshot`, `is:selfie`, `is:burst`, `is:panorama`.
    Is(Flag),
    /// A smart category id (`tag:cat` -> `"cat"`).
    Tag(String),
    /// A person name (`person:Sara` -> `"Sara"`).
    Person(String),
    /// A folder or a library root, as typed (`in:`, or `folder:`).
    In(String),
    Artist(String),
    Album(String),
    /// Milliseconds.
    Duration(Cmp),
    /// Bytes.
    Size(Cmp),
}
