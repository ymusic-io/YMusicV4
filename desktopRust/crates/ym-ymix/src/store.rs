use std::sync::Arc;

use sha2::{Digest, Sha256};
use ym_ymusic_account::YmusicAccounts;

use crate::api::{HttpYmixApi, YmixApi, YmixError, YmixRefusal, YmixResult};
use crate::models::{YmixPage, YmixProduct, YmixPurchaseEntry, YmixPurchaseResult, YmixTicketEntry};
use crate::room::YmixRoom;

/// The store's service half (the JVM `YmixStore`): what is for sale, and handing a Google Play purchase
/// over to be verified and credited. The account the service answers with lands in the room's state at
/// once, while the session that made the call is still the current one.
pub struct YmixStore<Api = HttpYmixApi> {
    api: Api,
    accounts: Option<Arc<YmusicAccounts>>,
    room: Arc<YmixRoom<Api>>,
}

impl<Api: YmixApi + 'static> YmixStore<Api> {
    pub fn new(api: Api, accounts: Option<Arc<YmusicAccounts>>, room: Arc<YmixRoom<Api>>) -> Self {
        Self { api, accounts, room }
    }

    pub async fn products(&self) -> YmixResult<Vec<YmixProduct>> {
        self.api.products().await
    }

    pub async fn verify_google_purchase(
        &self,
        purchase_token: &str,
        product_id: &str,
        reattach: bool,
        replaces: Option<&str>,
    ) -> YmixResult<YmixPurchaseResult> {
        let Some(token) = self.accounts.as_ref().and_then(|accounts| accounts.session_token()) else {
            return Err(YmixError::Refusal(YmixRefusal::new("unauthorized", 401)));
        };
        let result = self.api.verify_google_purchase(&token, purchase_token, product_id, reattach, replaces).await;
        match &result {
            Err(YmixError::Refusal(refusal)) if refusal.reason == "unauthorized" => {
                if let Some(accounts) = &self.accounts {
                    accounts.session_ended(&token).await;
                }
            }
            Ok(purchase) if self.accounts.as_ref().and_then(|accounts| accounts.session_token()) == Some(token) => {
                self.room.apply_account(&purchase.me);
            }
            _ => {}
        }
        result
    }

    /// The `obfuscatedAccountId` every Play purchase carries: lowercase hex sha256 of the account id (64
    /// chars).
    pub fn obfuscated_account_id(account_id: i64) -> String {
        Sha256::digest(account_id.to_string().as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
    }

    pub async fn ticket_history(&self, before: Option<&str>) -> YmixResult<YmixPage<YmixTicketEntry>> {
        let token = self.history_token()?;
        let result = self.api.ticket_history(&token, before).await;
        self.end_unauthorized(&token, &result).await;
        result
    }

    pub async fn purchases(&self, before: Option<&str>) -> YmixResult<YmixPage<YmixPurchaseEntry>> {
        let token = self.history_token()?;
        let result = self.api.purchases(&token, before).await;
        self.end_unauthorized(&token, &result).await;
        result
    }

    fn history_token(&self) -> YmixResult<String> {
        self.accounts
            .as_ref()
            .and_then(|accounts| accounts.session_token())
            .ok_or_else(|| YmixError::Refusal(YmixRefusal::new("unauthorized", 401)))
    }

    /// An `unauthorized` answer ends the session `token` belongs to, when it is still the current one.
    async fn end_unauthorized<T>(&self, token: &str, result: &YmixResult<T>) {
        if let (Err(YmixError::Refusal(refusal)), Some(accounts)) = (result, &self.accounts)
            && refusal.reason == "unauthorized"
        {
            accounts.session_ended(token).await;
        }
    }
}
