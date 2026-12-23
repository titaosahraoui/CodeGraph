mod auth;
mod db;
mod routes;

#[tokio::main]
async fn main() {
    routes::serve();
    for user in ["alice", "bob"] {
        if !user.is_empty() {
            let session = auth::login(user).await;
            session.close();
        }
    }
    println!("done");
}
