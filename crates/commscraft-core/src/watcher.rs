//! Maps Discord Gateway and Slack Socket Mode events onto the shared incoming-event handlers.

use serde_json::{json, Value};

use crate::adapters::discord_ws::GatewayEvent;
use crate::adapters::slack_ws::SlackSocketEvent;
use crate::error::CommsResult;
use crate::incoming::{
    handle_message, handle_reaction, IncomingCtx, IncomingMessage, IncomingReaction,
};
use crate::model::AdapterKind;

/// Process a single Discord Gateway event.
pub async fn process_gateway_event(
    ctx: IncomingCtx<'_>,
    event: &GatewayEvent,
    dry_run: bool,
) -> CommsResult<Value> {
    match event {
        GatewayEvent::MessageCreate {
            id,
            channel_id,
            author_id,
            author_name,
            content,
            is_bot,
            direct,
            mentions,
        } => {
            let msg = IncomingMessage {
                adapter: AdapterKind::Discord,
                channel_id: channel_id.clone(),
                channel_name: String::new(),
                message_id: id.clone(),
                author_id: author_id.clone(),
                author_name: author_name.clone(),
                text: content.clone(),
                is_bot: *is_bot,
                age_secs: 0,
                direct: *direct,
                mentions: mentions.clone(),
            };
            let res = handle_message(ctx, &msg, dry_run).await?;
            Ok(tagged(res, "message_create"))
        }
        GatewayEvent::ReactionAdd {
            channel_id,
            message_id,
            user_id,
            emoji,
        } => {
            let reaction = IncomingReaction {
                adapter: AdapterKind::Discord,
                channel_id: channel_id.clone(),
                message_id: message_id.clone(),
                user_id: user_id.clone(),
                emoji: emoji.clone(),
            };
            let res = handle_reaction(ctx, &reaction, dry_run).await?;
            Ok(tagged(res, "reaction_add"))
        }
        other => Ok(json!({ "success": true, "event": "ignored", "detail": other })),
    }
}

/// Process a single Slack Socket Mode event.
pub async fn process_slack_socket_event(
    ctx: IncomingCtx<'_>,
    event: &SlackSocketEvent,
    dry_run: bool,
) -> CommsResult<Value> {
    match event {
        SlackSocketEvent::Message {
            channel_id,
            user_id,
            text,
            ts,
            is_bot,
            ..
        } => {
            let msg = IncomingMessage {
                adapter: AdapterKind::Slack,
                channel_id: channel_id.clone(),
                channel_name: String::new(),
                message_id: ts.clone(),
                author_id: user_id.clone(),
                author_name: user_id.clone(),
                text: text.clone(),
                is_bot: *is_bot,
                age_secs: 0,
                // Slack direct message channels have ids that start with D.
                direct: channel_id.starts_with('D'),
                mentions: slack_mentions(text),
            };
            let res = handle_message(ctx, &msg, dry_run).await?;
            Ok(tagged(res, "slack_message"))
        }
        SlackSocketEvent::ReactionAdded {
            channel_id,
            item_ts,
            user_id,
            reaction,
            ..
        } => {
            let reaction = IncomingReaction {
                adapter: AdapterKind::Slack,
                channel_id: channel_id.clone(),
                message_id: item_ts.clone(),
                user_id: user_id.clone(),
                emoji: reaction.clone(),
            };
            let res = handle_reaction(ctx, &reaction, dry_run).await?;
            Ok(tagged(res, "slack_reaction"))
        }
        other => Ok(json!({ "success": true, "event": "ignored", "detail": other })),
    }
}

/// Account ids in Slack mention codes such as `<@U123>` or `<@U123|name>`.
fn slack_mentions(text: &str) -> Vec<String> {
    text.split("<@")
        .skip(1)
        .filter_map(|rest| rest.split(['>', '|']).next())
        .map(str::to_string)
        .collect()
}

fn tagged(mut res: Value, event: &str) -> Value {
    res["event"] = json!(event);
    res
}
