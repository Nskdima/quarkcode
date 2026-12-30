use std::path::{Path, PathBuf};

use crate::{CoreError, DocumentId, TabId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    pub id: TabId,
    pub document_id: DocumentId,
    pub title: String,
    pub path: Option<PathBuf>,
    pub dirty: bool,
}

#[derive(Debug, Default)]
pub struct TabManager {
    tabs: Vec<Tab>,
    active: Option<TabId>,
}

impl TabManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    pub fn active_id(&self) -> Option<TabId> {
        self.active
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        let id = self.active?;
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn find_by_path(&self, path: &Path) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.path.as_deref() == Some(path))
    }

    pub fn open_or_focus(
        &mut self,
        document_id: DocumentId,
        title: impl Into<String>,
        path: Option<PathBuf>,
    ) -> TabId {
        if let Some(ref p) = path
            && let Some(existing) = self.tabs.iter().find(|t| t.path.as_deref() == Some(p.as_path()))
        {
            self.active = Some(existing.id);
            return existing.id;
        }
        let id = TabId::next();
        self.tabs.push(Tab {
            id,
            document_id,
            title: title.into(),
            path,
            dirty: false,
        });
        self.active = Some(id);
        id
    }

    pub fn activate(&mut self, id: TabId) -> Result<(), CoreError> {
        if self.tabs.iter().any(|t| t.id == id) {
            self.active = Some(id);
            Ok(())
        } else {
            Err(CoreError::TabNotFound(id))
        }
    }

    pub fn set_dirty(&mut self, document_id: DocumentId, dirty: bool) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.document_id == document_id) {
            tab.dirty = dirty;
        }
    }

    pub fn close(&mut self, id: TabId) -> Result<Tab, CoreError> {
        let pos = self
            .tabs
            .iter()
            .position(|t| t.id == id)
            .ok_or(CoreError::TabNotFound(id))?;
        let removed = self.tabs.remove(pos);
        if self.active == Some(id) {
            self.active = if self.tabs.is_empty() {
                None
            } else {
                Some(self.tabs[pos.min(self.tabs.len() - 1)].id)
            };
        }
        Ok(removed)
    }

    pub fn cycle_next(&mut self) {
        if self.tabs.is_empty() {
            return;
        }
        let idx = self
            .active
            .and_then(|id| self.tabs.iter().position(|t| t.id == id))
            .unwrap_or(0);
        let next = (idx + 1) % self.tabs.len();
        self.active = Some(self.tabs[next].id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_focus_close_and_cycle() {
        let mut mgr = TabManager::new();
        let t1 = mgr.open_or_focus(DocumentId(1), "a.rs", Some(PathBuf::from("a.rs")));
        let t2 = mgr.open_or_focus(DocumentId(2), "b.rs", Some(PathBuf::from("b.rs")));
        assert_eq!(mgr.active_id(), Some(t2));

        // Re-opening same path focuses existing tab instead of duplicating.
        let t1_again = mgr.open_or_focus(DocumentId(3), "a.rs", Some(PathBuf::from("a.rs")));
        assert_eq!(t1_again, t1);
        assert_eq!(mgr.tabs().len(), 2);
        assert_eq!(mgr.active_id(), Some(t1));

        mgr.cycle_next();
        assert_eq!(mgr.active_id(), Some(t2));

        mgr.close(t2).unwrap();
        assert_eq!(mgr.active_id(), Some(t1));
        assert_eq!(mgr.tabs().len(), 1);
    }
}
