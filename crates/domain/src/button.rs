use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Short,
    Double,
    Long,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pressed {
    pub press: Press,
    pub at: SystemTime,
}
