use std::collections::HashMap;

use tokio::sync::mpsc;

use crate::{LspClient, LspError, LspEvent, LspServerSpec};

/// Manages registered LSP server specs and active child-process clients.
#[derive(Default)]
pub struct LspManager {
    specs: Vec<LspServerSpec>,
    clients: HashMap<String, LspClient>,
}

impl LspManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_spec(&mut self, spec: LspServerSpec) {
        self.specs.retain(|s| s.id != spec.id);
        self.specs.push(spec);
    }

    pub fn specs(&self) -> &[LspServerSpec] {
        &self.specs
    }

    pub fn spec_for_language(&self, language_id: &str) -> Option<&LspServerSpec> {
        self.specs
            .iter()
            .find(|s| s.matches_language(language_id))
    }

    pub fn active_client(&self, server_id: &str) -> Option<&LspClient> {
        self.clients.get(server_id)
    }

    pub async fn ensure_started(
        &mut self,
        language_id: &str,
        root_uri: Option<&str>,
    ) -> Result<Option<(&LspClient, Option<mpsc::UnboundedReceiver<LspEvent>>)>, LspError> {
        let Some(spec) = self.spec_for_language(language_id).cloned() else {
            return Ok(None);
        };

        if !self.clients.contains_key(&spec.id) {
            let (client, events) = LspClient::spawn(&spec)?;
            client.initialize(root_uri).await?;
            self.clients.insert(spec.id.clone(), client);
            return Ok(self.clients.get(&spec.id).map(|c| (c, Some(events))));
        }

        Ok(self.clients.get(&spec.id).map(|c| (c, None)))
    }

    pub async fn stop_all(&mut self) {
        for (_, client) in self.clients.drain() {
            let _ = client.shutdown().await;
        }
    }
}
