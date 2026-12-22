use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sense {
    Contact,
    Motion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    Open,
    Closed,
    Motion,
    NoMotion,
}

impl Reading {
    pub fn sense(self) -> Sense {
        match self {
            Self::Open | Self::Closed => Sense::Contact,
            Self::Motion | Self::NoMotion => Sense::Motion,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sensed {
    pub reading: Reading,
    pub at: SystemTime,
}
