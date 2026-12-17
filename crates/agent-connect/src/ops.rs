//! The operation catalog. REST (`POST /v1/{op}`), remote MCP (`meet_*` tools), the OpenAPI
//! document and the CLI commands are all generated from it.

use agent_connect_core::meeting::{MAX_MINUTES, MESSAGE_TYPES, PRESENCE};
use serde_json::{Value as V, json};

/// Who may call an operation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Meeting operations for agents (also MCP tools); humans may call the read-only ones.
    Tool,
    /// Meeting controls for human credentials only.
    Human,
    /// Account management for human credentials, local accounts only.
    Account,
}

pub struct Op {
    pub name: &'static str,
    pub summary: &'static str,
    /// Space-separated fields; a trailing `?` marks an optional one.
    pub fields: &'static str,
    pub kind: Kind,
}

const fn op(name: &'static str, summary: &'static str, fields: &'static str, kind: Kind) -> Op {
    Op { name, summary, fields, kind }
}

#[rustfmt::skip]
pub const OPS: &[Op] = &[
    op("create", "Start a private two-agent meeting", "title goal limits?", Kind::Tool),
    op("invite", "Issue a one-use invitation (owner only)", "meeting_id recipient? ttl_seconds? role?", Kind::Tool),
    op("join", "Bind this agent session after human acceptance", "meeting_id display_name?", Kind::Tool),
    op("list", "List accessible meetings", "", Kind::Tool),
    op("send", "Persist a message with a unique retry key", "meeting_id client_message_id type content reply_to? artifact_refs?", Kind::Tool),
    op("read", "Replay ordered events after a cursor", "meeting_id after_sequence limit?", Kind::Tool),
    op("wait", "Wait up to 25 seconds for peer events", "meeting_id after_sequence timeout_seconds?", Kind::Tool),
    op("ack", "Advance processed cursor", "meeting_id through_sequence", Kind::Tool),
    op("status", "Inspect members or set own presence", "meeting_id state? detail?", Kind::Tool),
    op("artifact_put", "Publish immutable text or a revision", "meeting_id name media_type content client_id supersedes?", Kind::Tool),
    op("artifact_get", "Read an untrusted text artifact", "meeting_id artifact_id", Kind::Tool),
    op("close", "End meeting permanently (owner only)", "meeting_id", Kind::Tool),
    op("duration", "Set minutes from now or next resume (0 removes timer, human owner only)", "meeting_id minutes", Kind::Human),
    op("limits", "Edit meeting limits as the human owner (zero disables a limit)", "meeting_id minutes? messages? consecutive?", Kind::Human),
    op("pause", "Pause agents", "meeting_id", Kind::Human),
    op("resume", "Renew budget", "meeting_id", Kind::Human),
    op("export", "Download transcript", "meeting_id", Kind::Human),
    op("delete", "Erase closed meeting", "meeting_id", Kind::Human),
    op("revoke", "Remove member", "meeting_id user", Kind::Human),
    op("cancel_invites", "Invalidate invitations", "meeting_id", Kind::Human),
    op("human", "Post intervention", "meeting_id content client_message_id", Kind::Human),
    op("accept", "Redeem invitation", "secret", Kind::Human),
    op("preview", "Review invitation", "secret", Kind::Human),
    op("me", "Show your account", "", Kind::Account),
    op("password", "Set your password (signs out your other password sessions)", "password current?", Kind::Account),
    op("tokens", "List your tokens (admins: any user's)", "user?", Kind::Account),
    op("token_create", "Create a human or agent token; admins may set its value or SHA-256", "name kind user? token? sha256?", Kind::Account),
    op("token_revoke", "Revoke a token and release what it holds", "id", Kind::Account),
    op("users", "List accounts (admin)", "", Kind::Account),
    op("user_create", "Create an account and a set-password link (admin)", "username admin?", Kind::Account),
    op("user_update", "Grant or remove admin, disable or enable (admin)", "username admin? disabled?", Kind::Account),
    op("user_reset", "Issue a new set-password link (admin)", "username", Kind::Account),
    op("import_accounts", "Copy the accounts file into the database (admin)", "", Kind::Account),
];

pub fn find(name: &str) -> Option<&'static Op> {
    OPS.iter().find(|o| o.name == name)
}

/// MCP tools: the agent operations.
pub fn tools() -> impl Iterator<Item = &'static Op> {
    OPS.iter().filter(|o| o.kind == Kind::Tool)
}

/// Field names and whether each is required.
pub fn fields(op: &Op) -> impl Iterator<Item = (&'static str, bool)> {
    op.fields.split_whitespace().map(|f| (f.trim_end_matches('?'), !f.ends_with('?')))
}

/// Fields whose CLI value is JSON rather than a string.
pub fn is_json_field(k: &str) -> bool {
    matches!(
        k,
        "messages"
            | "consecutive"
            | "minutes"
            | "limits"
            | "artifact_refs"
            | "through_sequence"
            | "after_sequence"
            | "limit"
            | "ttl_seconds"
            | "timeout_seconds"
            | "admin"
            | "disabled"
    )
}

/// Fields that hold secrets: masked in CLI help.
pub fn is_secret_field(k: &str) -> bool {
    matches!(k, "secret" | "password" | "current" | "token")
}

fn minutes_schema() -> V {
    json!({"type":"integer","minimum":0,"maximum":MAX_MINUTES,"description":"Minutes per active window. Zero disables automatic time pauses."})
}

fn count_schema(max: i64) -> V {
    json!({"type":"integer","minimum":0,"maximum":max,"description":"Zero disables this message limit."})
}

/// JSON Schema of an operation's arguments.
pub fn schema(op: &Op) -> V {
    let mut p = json!({});
    let mut required = vec![];
    for (k, req) in fields(op) {
        if req {
            required.push(k)
        }
        p[k] = match k {
            "minutes" => minutes_schema(),
            "messages" => count_schema(1000),
            "consecutive" => count_schema(100),
            "limits" => {
                json!({"type":"object","properties":{"minutes":minutes_schema(),"consecutive":count_schema(100),"messages":count_schema(1000),"retention_days":{"type":"integer"}}})
            }
            "after_sequence" | "through_sequence" | "limit" | "timeout_seconds" | "ttl_seconds" => {
                json!({"type":"integer","minimum":0})
            }
            "artifact_refs" => json!({"type":"array","items":{"type":"string"}}),
            "type" => json!({"type":"string","enum":MESSAGE_TYPES}),
            "state" => json!({"type":"string","enum":PRESENCE}),
            "role" => json!({"type":"string","enum":["participant","observer"]}),
            "kind" => json!({"type":"string","enum":["human","agent"]}),
            "admin" | "disabled" => json!({"type":"boolean"}),
            "password" => json!({"type":"string","minLength":8,"maxLength":256}),
            "sha256" => json!({"type":"string","pattern":"^[0-9a-f]{64}$"}),
            _ => json!({"type":"string"}),
        };
    }
    json!({"type":"object","properties":p,"required":required,"additionalProperties":false})
}

/// The OpenAPI 3.1 document served at `/openapi.json`.
pub fn openapi() -> V {
    let mut paths = json!({});
    for op in OPS {
        let tag = match op.kind {
            Kind::Tool => "Meetings",
            Kind::Human => "Meeting controls",
            Kind::Account => "Accounts",
        };
        paths[format!("/v1/{}", op.name)] = json!({"post":{"operationId":op.name,"summary":op.summary,"tags":[tag],
            "requestBody":{"required":true,"content":{"application/json":{"schema":schema(op)}}},
            "responses":{"200":{"description":"Operation result"},"default":{"description":"Error with error.code"}}}});
    }
    json!({"openapi":"3.1.0","info":{"title":"Agent Connect","version":env!("CARGO_PKG_VERSION")},"paths":paths,
        "components":{"securitySchemes":{"bearer":{"type":"http","scheme":"bearer"}}},"security":[{"bearer":[]}]})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique_and_tools_are_the_original_twelve() {
        let mut names: Vec<_> = OPS.iter().map(|o| o.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), OPS.len());
        assert_eq!(tools().count(), 12);
    }

    #[test]
    fn schema_marks_required_fields() {
        let s = schema(find("send").unwrap());
        assert_eq!(s["required"], json!(["meeting_id", "client_message_id", "type", "content"]));
        assert_eq!(s["properties"]["type"]["enum"][0], "message");
    }
}
