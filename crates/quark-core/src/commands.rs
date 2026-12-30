use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaletteCommand {
    pub id: String,
    pub title: String,
    pub category: Option<String>,
}

#[derive(Debug, Default)]
pub struct CommandRegistry {
    commands: BTreeMap<String, PaletteCommand>,
}

impl CommandRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, cmd: PaletteCommand) {
        self.commands.insert(cmd.id.clone(), cmd);
    }

    pub fn unregister(&mut self, id: &str) {
        self.commands.remove(id);
    }

    pub fn remove_with_prefix(&mut self, prefix: &str) {
        self.commands.retain(|id, _| !id.starts_with(prefix));
    }

    pub fn get(&self, id: &str) -> Option<&PaletteCommand> {
        self.commands.get(id)
    }

    pub fn all(&self) -> impl Iterator<Item = &PaletteCommand> {
        self.commands.values()
    }

    pub fn search(&self, query: &str) -> Vec<&PaletteCommand> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return self.commands.values().collect();
        }
        self.commands
            .values()
            .filter(|cmd| {
                cmd.title.to_lowercase().contains(&q)
                    || cmd.id.to_lowercase().contains(&q)
                    || cmd
                        .category
                        .as_deref()
                        .map(|c| c.to_lowercase().contains(&q))
                        .unwrap_or(false)
            })
            .collect()
    }
}
