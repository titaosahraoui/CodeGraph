use std::sync::LazyLock;

macro_rules! double { ($x:expr) => { $x * 2 }; }

pub struct Pool { pub size: usize }
pub const MAX: usize = 5;
pub static POOL: LazyLock<Pool> = LazyLock::new(|| make_pool(MAX));
fn make_pool(size: usize) -> Pool { Pool { size } }

pub enum Mode { Idle, Fast(u32), Slow { delay: u32 } }
pub fn pick(fast: bool) -> Mode { if fast { Mode::Fast(1) } else { Mode::Idle } }
pub fn twice(n: u32) -> u32 { double!(n) }
