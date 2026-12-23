use crate::db::{self, find_user};

pub struct Session {
    user: String,
}

impl Session {
    pub fn new(user: String) -> Self {
        Self { user }
    }

    pub fn close(&self) {
        self.flush();
    }

    fn flush(&self) {
        let _ = &self.user;
    }
}

pub async fn login(name: &str) -> Session {
    let user = find_user(name);
    db::audit(&user);
    Session::new(user)
}
