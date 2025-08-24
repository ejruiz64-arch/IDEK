
use crate::rpc::{make_client, quick_ping};
use anyhow::{anyhow, Result};
use solana_client::rpc_client::RpcClient;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct RpcPool {
    endpoints: Vec<String>,
    idx: Arc<Mutex<usize>>,
}

impl RpcPool {
    pub fn new(endpoints: Vec<String>) -> Self {
        Self { endpoints, idx: Arc::new(Mutex::new(0)) }
    }
    pub fn client(&self) -> RpcClient {
        let i = *self.idx.lock().unwrap();
        let url = &self.endpoints[i % self.endpoints.len()];
        make_client(url)
    }
    pub fn rotate(&self) {
        let mut i = self.idx.lock().unwrap();
        *i = (*i + 1) % self.endpoints.len();
    }
    pub fn best_effort_ping(&self) -> Result<(String, u64)> {
        for _ in 0..self.endpoints.len() {
            let client = self.client();
            let url = self.endpoints[*self.idx.lock().unwrap()].clone();
            match quick_ping(&client) {
                Ok(slot) => return Ok((url, slot)),
                Err(_) => self.rotate(),
            }
        }
        Err(anyhow!("all RPC endpoints failed ping"))
    }
}
