// report.rs
use std::fmt::{self, Display};

pub struct Row { pub title: String }
pub struct Csv { pub line: String }
pub struct Report { pub title: String }

impl Report {
    pub fn new(title: String) -> Self { Self { title } }
    fn fmt(&self) -> String { normalize(&self.title) }
}
impl Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}", Report::fmt(self)) }
}
impl From<Row> for Report { fn from(row: Row) -> Self { Report::new(row.title) } }
impl From<Csv> for Report { fn from(csv: Csv) -> Self { Report::new(csv.line) } }

fn normalize(s: &str) -> String { s.trim().to_string() }
