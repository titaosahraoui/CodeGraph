fn main() {
    greet(name());
}

fn greet(who: String) {
    shout(who);
}

fn name() -> String {
    String::from("world")
}

fn shout(_s: String) {}
