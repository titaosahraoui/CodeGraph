use crate::auth;

#[get("/")]
pub async fn index() {
    auth::login("guest").await;
}

#[tauri::command]
pub fn greet() {}

pub fn serve() {
    greet();
}
