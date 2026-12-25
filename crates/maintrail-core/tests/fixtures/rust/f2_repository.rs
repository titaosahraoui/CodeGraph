pub trait Repository {
    fn save(&self, id: u32);
    fn save_all(&self, ids: &[u32]) { for id in ids { self.save(*id); } }
}
pub struct Database {}
impl Repository for Database { fn save(&self, id: u32) { write_row(id); } }
pub struct CachedRepo { inner: Box<dyn Repository> }
impl Repository for CachedRepo { fn save(&self, id: u32) { self.inner.save(id); } }

fn write_row(_id: u32) {}
pub fn store(repo: &dyn Repository) { repo.save(1); }
pub fn store_local() { let db = Database {}; db.save(2); }
