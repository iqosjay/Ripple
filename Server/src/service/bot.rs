//! The service owns the contact and the message transaction. Providers only decide what to reply.
use ripple_wire::pb::{ErrorCode, MessageBody};

pub(crate) const ID: i32 = 1;
pub(crate) const NAME: &str = "Ripple Bot";

// The sender and stable client message ID identify a logical request across transport retries.
pub(crate) trait ReplyProvider: Send + Sync {
    fn reply(
        &self,
        sender: i32,
        client_message_id: &[u8],
        input: &MessageBody,
    ) -> Result<MessageBody, ErrorCode>;
}

pub(crate) struct Echo;

impl ReplyProvider for Echo {
    fn reply(
        &self,
        _sender: i32,
        _client_message_id: &[u8],
        input: &MessageBody,
    ) -> Result<MessageBody, ErrorCode> {
        Ok(input.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ripple_wire::pb::{message_body::Content, TextContent};

    #[test]
    fn echo_preserves_unicode_and_newlines() {
        let body = MessageBody {
            content: Some(Content::Text(TextContent {
                text: "🌊\n涟音".into(),
                ..Default::default()
            })),
        };
        assert_eq!(Echo.reply(10001, &[1; 16], &body), Ok(body));
    }
}
