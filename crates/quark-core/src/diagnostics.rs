use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Severity {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub uri: String,
    pub range: Range,
    pub severity: Severity,
    pub message: String,
    pub source: Option<String>,
}

#[derive(Debug, Default)]
pub struct DiagnosticStore {
    by_uri: HashMap<String, Vec<Diagnostic>>,
}

impl DiagnosticStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, uri: impl Into<String>, items: Vec<Diagnostic>) {
        let uri = uri.into();
        if items.is_empty() {
            self.by_uri.remove(&uri);
        } else {
            self.by_uri.insert(uri, items);
        }
    }

    pub fn clear(&mut self, uri: &str) {
        self.by_uri.remove(uri);
    }

    pub fn for_uri(&self, uri: &str) -> &[Diagnostic] {
        self.by_uri.get(uri).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn all(&self) -> impl Iterator<Item = &Diagnostic> {
        self.by_uri.values().flat_map(|v| v.iter())
    }

    pub fn counts(&self) -> (usize, usize) {
        let mut errors = 0;
        let mut warnings = 0;
        for list in self.by_uri.values() {
            for d in list {
                match d.severity {
                    Severity::Error => errors += 1,
                    Severity::Warning => warnings += 1,
                    Severity::Info => {}
                }
            }
        }
        (errors, warnings)
    }
}
