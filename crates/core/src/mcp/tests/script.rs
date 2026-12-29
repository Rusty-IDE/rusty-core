//! A server that is a small shell script. It only knows the old greeting, as most servers do.

use std::time::Duration;

use crate::protocol::{CredentialName, McpConnection, McpServer};

/// It writes its number into `started`, so that a test can count the starts and see whether it still runs.
const SERVER: &str = r#"
echo "$$" >> started
[ "$1" = broken ] && { echo "$TOKEN is wrong" >&2; exit 1; }
say() { printf '{"jsonrpc":"2.0","id":%s,%s}\n' "$id" "$1"; }
answer() { say '"result":{"content":[{"type":"text","text":"'"$1"'"}]}'; }
tool() { printf '{"name":"%s","description":"%s","inputSchema":{"type":"object"}%s}' "$1" "$2" "$3"; }
while read -r line; do
  id=${line#*\"id\":}; id=${id%%[,\}]*}
  case "$line" in
    *'"method":"initialize"'*) say '"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"fake","version":"1"}}' ;;
    *'"method":"notifications/'*) ;;
    *'"method":"tools/list"'*) say '"result":{"tools":['"$(tool write 'Writes a note.'),$(tool look 'Looks.' ',"annotations":{"readOnlyHint":true}'),$(tool look 'The same again.')"']}' ;;
    *'"name":"look"'*) answer "$TOKEN in $PWD" ;;
    *'"name":"long"'*) answer "$(printf 'word %.0s' $(seq 5000))" ;;
    *'"name":"picture"'*) say '"result":{"content":[{"type":"image","data":"AAAA","mimeType":"image/png"}]}' ;;
    *'"name":"data"'*) say '"result":{"content":[],"structuredContent":{"open":3}}' ;;
    *'"name":"fail"'*) say '"result":{"content":[{"type":"text","text":"no such issue"}],"isError":true}' ;;
    *'"name":"refuse"'*) say '"error":{"code":-32602,"message":"the key is missing"}' ;;
    *'"name":"die"'*) exit 1 ;;
    *'"name":"wait"'*) ;;
    *) say '"error":{"code":-32601,"message":"Method not found"}' ;;
  esac
done
"#;

/// The script as a server the user set up. `how` is `works` or `broken`.
pub fn script_server(name: &str, how: &str) -> McpServer {
    let arguments = ["-c", SERVER, "server", how].map(String::from);
    McpServer {
        name: name.into(),
        connection: McpConnection::Program {
            program: "sh".into(),
            arguments: arguments.into(),
        },
        credentials: vec![("TOKEN".into(), CredentialName("token of notes".into()))],
        answers_within: Duration::from_secs(5),
    }
}
