mod query;

pub use query::find_user;

pub fn audit(user: &str) {
    if !user.is_empty() {
        retry(3);
    }
}

fn retry(attempts: u8) {
    if attempts > 0 {
        retry(attempts - 1);
    }
}
