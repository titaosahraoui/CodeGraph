use crate::store::{Store, memory::Memory as Mem};

fn helper() -> u32 {
    42
}

pub struct Foo {
    count: u32,
}

pub enum Mode {
    Fast,
    Safe,
}

impl Foo {
    pub fn new() -> Self {
        Foo { count: helper() }
    }

    fn run(&self) {
        fn local() {}
        local();
        let _cb = |x: u32| x + 1;
    }
}

impl std::fmt::Display for Foo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.count)
    }
}

impl Foo {
    fn run(&self) {}
}

pub trait Repo {
    fn save(&self);
    fn save_twice(&self) {
        self.save();
        self.save();
    }
}

mod inner {
    pub fn deep() {}

    fn main() {}
}

#[tokio::main]
async fn main() {
    helper();
}

#[cfg(test)]
mod tests {
    #[test]
    fn it_works() {}
}
