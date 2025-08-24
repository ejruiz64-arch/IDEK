use anyhow::Result;
use reqwest::Client;
use serde::Serialize;

#[derive(Clone)]
pub struct Telegram {
    token: String,
    client: Client,
    enabled: bool,
}

impl Telegram {
    pub fn new(token: String, enabled: bool) -> Self {
        Self { token, client: Client::new(), enabled }
    }

    pub async fn send(&self, chat_id: i64, text: impl AsRef<str>) -> Result<()> {
        if !self.enabled { return Ok(()); }

        #[derive(Serialize)]
        struct Payload<'a> {
            chat_id: i64,
            text: &'a str,
            disable_web_page_preview: bool,
        }

        let url = format!("https://api.telegram.org/bot{}/sendMessage", self.token);
        let body = Payload { chat_id, text: text.as_ref(), disable_web_page_preview: true };
        self.client.post(url).json(&body).send().await?;
        Ok(())
    }

    pub async fn send_text(&self, text: impl AsRef<str>) -> Result<()> {
        // Optional default chat id via env; no-op if not provided.
        if !self.enabled { return Ok(()); }
        if let Ok(id_str) = std::env::var("TELEGRAM_DEFAULT_CHAT_ID") {
            if let Ok(chat_id) = id_str.parse::<i64>() {
                return self.send(chat_id, text).await;
            }
        }
        Ok(())
    }
}
