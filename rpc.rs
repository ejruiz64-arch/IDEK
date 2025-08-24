
use anyhow::Result;
use solana_client::rpc_client::RpcClient;

pub fn make_client(url: &str) -> RpcClient { RpcClient::new(url.to_string()) }

pub fn quick_ping(client: &RpcClient) -> Result<u64> {
    let slot = client.get_slot()?;
    Ok(slot)
}
