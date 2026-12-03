use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    thread,
    time::Duration,
};

use killall_agent::{config::Config, models};
use rig_agent::AgentBuilder;
use serde_json::{Value, json};

async fn exchange(api: &str, response: Value) -> (String, String, Value) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let config: Config = serde_json::from_value(json!({
        "providers": {
            "proxy": {
                "baseUrl": format!("http://{}/v1", listener.local_addr().unwrap()),
                "api": api,
                "apiKey": "test-key",
                "models": [{"id": "org/model", "maxTokens": 8192}]
            }
        }
    }))
    .unwrap();
    let model = models::load(&config, "proxy/org/model".parse().unwrap()).unwrap();
    let server = thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(&socket);
        let mut request_line = String::new();
        reader.read_line(&mut request_line).unwrap();
        let mut headers = String::new();
        let mut length = 0;
        loop {
            let mut line = String::new();
            assert_ne!(reader.read_line(&mut line).unwrap(), 0);
            if line == "\r\n" {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap();
            }
            headers.push_str(&line);
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap();
        let response = response.to_string();
        write!(
            socket,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            response.len(), response
        )
        .unwrap();
        (request_line, headers, body)
    });

    let agent = AgentBuilder::new(model).default_max_turns(1).build();
    let result = agent.prompt("Hello").await.unwrap();
    assert_eq!(result.to_string(), "Hello back");
    server.join().unwrap()
}

#[tokio::test]
async fn completions_uses_the_configured_endpoint_credentials_and_model() {
    let (request, headers, body) = exchange(
        "openai-completions",
        json!({
            "id": "chat-1", "object": "chat.completion", "created": 0,
            "model": "org/model",
            "choices": [{"index": 0, "finish_reason": "stop",
                "message": {"role": "assistant", "content": "Hello back"}}]
        }),
    )
    .await;

    assert_eq!(request, "POST /v1/chat/completions HTTP/1.1\r\n");
    assert!(
        headers
            .to_ascii_lowercase()
            .contains("authorization: bearer test-key\r\n")
    );
    assert_eq!(body["model"], "org/model");
    assert_eq!(body["messages"][0]["content"], "Hello");
}

#[tokio::test]
async fn messages_uses_the_configured_endpoint_credentials_and_model() {
    let (request, headers, body) = exchange(
        "anthropic-messages",
        json!({
            "id": "msg-1", "type": "message", "role": "assistant", "model": "org/model",
            "content": [{"type": "text", "text": "Hello back"}],
            "stop_reason": "end_turn", "stop_sequence": null,
            "usage": {"input_tokens": 1, "output_tokens": 2}
        }),
    )
    .await;

    assert_eq!(request, "POST /v1/messages HTTP/1.1\r\n");
    let headers = headers.to_ascii_lowercase();
    assert!(headers.contains("x-api-key: test-key\r\n"));
    assert!(headers.contains("anthropic-version: 2023-06-01\r\n"));
    assert_eq!(body["model"], "org/model");
    assert_eq!(body["messages"][0]["content"][0]["text"], "Hello");
    assert_eq!(body["max_tokens"], 8192);
}

#[tokio::test]
async fn responses_uses_the_configured_endpoint_credentials_and_model() {
    let (request, headers, body) = exchange(
        "openai-responses",
        json!({
            "id": "resp-1", "object": "response", "created_at": 0,
            "status": "completed", "model": "org/model", "tools": [],
            "output": [{"type": "message", "id": "msg-1", "status": "completed",
                "role": "assistant", "content": [{"type": "output_text",
                    "annotations": [], "text": "Hello back"}]}]
        }),
    )
    .await;

    assert_eq!(request, "POST /v1/responses HTTP/1.1\r\n");
    assert!(
        headers
            .to_ascii_lowercase()
            .contains("authorization: bearer test-key\r\n")
    );
    assert_eq!(body["model"], "org/model");
    assert_eq!(body["input"][0]["content"][0]["text"], "Hello");
}
