use std::sync::Arc;

use serde_json::{json, Value};

use super::{
    key, listed, mine, own_server, OwnServer, QwenRegion, ANTHROPIC, CODING_PLAN, DEEPSEEK, GO,
    MISTRAL, OPENAI, OPENROUTER, OWN, QWEN, TOKEN_PLAN, ZEN,
};
use crate::{
    models::{Integration, KeyPlace, KeyProvider},
    protocol::{Effort, ModelError, ModelInfo, ModelName, Tokens},
    test_support::fake_provider::{locked, FakeProvider},
};

const THREE: [Effort; 3] = [Effort::Low, Effort::Medium, Effort::High];

#[tokio::test]
async fn openrouter_tells_what_each_model_can_do() {
    let models = listed(OPENROUTER, json!({ "data": [
        { "id": "a/one", "name": "One", "context_length": 1000, "architecture": { "input_modalities": ["text", "image"], "output_modalities": ["text"] },
          "top_provider": { "max_completion_tokens": 1000 },
          "supported_parameters": ["tools", "reasoning"],
          "reasoning": { "supported_efforts": ["max", "high", "none"] } },
        { "id": "a/two", "supported_parameters": ["reasoning", "structured_outputs"], "reasoning": null },
        { "id": "a/painter", "architecture": { "output_modalities": ["image"] } },
        { "id": "a/one:batch" },
        { "name": "without an id" },
    ]})).await;
    let [one, two] = models.as_slice() else {
        panic!("{models:?}");
    };
    assert_eq!(
        (one.label.as_str(), one.context_window),
        ("One", Tokens(1000))
    );
    // Half of the window stays for the conversation.
    assert_eq!(one.max_output, Tokens(500));
    assert!(one.can.use_tools && one.can.think && !one.can.answer_in_json);
    assert_eq!(one.efforts, [Effort::Max, Effort::High]);
    assert!(!two.can.use_tools && two.can.answer_in_json);
    assert!(one.can.see_pictures && !two.can.see_pictures);
    assert_eq!(
        (two.label.as_str(), two.efforts.as_slice()),
        ("a/two", &THREE[..])
    );
}

/// A chat model of OpenCode. The last format is the recommended one.
fn at_opencode(name: &str, api: &[&str], reasoning: Value) -> Value {
    let accepted: serde_json::Map<_, _> =
        api.iter().map(|name| ((*name).into(), json!({}))).collect();
    json!({ "id": name, "type": "chat", "api": accepted, "recommended_api": api.last(),
        "capabilities": { "reasoning": reasoning }, "limit": { "context": 9000, "output": 10 } })
}

#[tokio::test]
async fn opencode_recognizes_image_modalities() {
    let models = listed(
        ZEN,
        json!({ "data": [
            { "id": "mime", "modalities": { "input": ["text", "image/jpeg", "image/png"] } },
            { "id": "generic", "modalities": { "input": ["image"] } },
            { "id": "text", "modalities": { "input": ["text", "application/pdf"] } }
        ]}),
    )
    .await;
    assert_eq!(
        models
            .iter()
            .map(|model| model.can.see_pictures)
            .collect::<Vec<_>>(),
        [true, true, false]
    );
}

#[tokio::test]
async fn opencode_tells_the_format_of_each_model() {
    let models = listed(
        ZEN,
        json!({ "data": [
            at_opencode("claude", &["messages"], json!({ "effort": ["low", "max"] })),
            at_opencode("haiku", &["messages"], json!({ "budget": {} })),
            at_opencode("muse", &["responses"], json!({})),
            at_opencode("qwen", &["chat-completions"], json!({ "supported": true })),
            at_opencode("both", &["chat-completions", "interactions"], json!({})),
        at_opencode("pair", &["chat-completions", "messages"], json!({})),
            at_opencode("gemini", &["generate-content", "interactions"], json!({})),
            { "id": "painter", "type": "image" },
        ]}),
    )
    .await;
    let read: Vec<_> = models
        .iter()
        .map(|model| {
            (
                model.name.0.as_str(),
                model.route.as_deref().unwrap_or_default(),
                model.can.think,
            )
        })
        .collect();
    let expected = [
        ("claude", "messages", true),
        ("haiku", "messages with a thinking budget", true),
        ("muse", "responses", false),
        ("qwen", "chat completions", false),
        ("both", "chat completions", false),
        ("pair", "messages", false),
    ];
    assert_eq!(read, expected);
    assert_eq!(
        (models[0].context_window, models[0].max_output),
        (Tokens(9000), Tokens(10))
    );
}

#[tokio::test]
async fn openai_tells_only_names_so_we_know_the_rest() {
    let entry = |name: &str, created: u64| json!({ "id": name, "created": created });
    let models = listed(OPENAI, json!({ "data": [
        entry("gpt-4.1", 1), entry("gpt-5.6-sol", 9), entry("gpt-5.4-mini", 5), entry("gpt-5.1", 3), entry("o3", 2),
        entry("gpt-4o", 0), entry("gpt-image-2", 8), entry("gpt-4o-mini-tts", 8), entry("text-embedding-3", 8),
        entry("gpt-4-turbo", 8), entry("gpt-4", 8), entry("omni-moderation", 8), entry("gpt-daybreak", 0),
    ]})).await;
    let read: Vec<_> = models
        .iter()
        .map(|model| {
            (
                model.name.0.as_str(),
                model.context_window.0,
                model.efforts.len(),
            )
        })
        .collect();
    let newest_first = [
        ("gpt-5.6-sol", 1_050_000, 5),
        ("gpt-5.4-mini", 400_000, 4),
        ("gpt-5.1", 400_000, 3),
        ("o3", 200_000, 3),
        ("gpt-4.1", 1_047_576, 0),
        ("gpt-4o", 128_000, 0),
        ("gpt-daybreak", 400_000, 3),
    ];
    assert_eq!(read, newest_first);
    assert!(models[0].can.think && !models[4].can.think);
}

#[tokio::test]
async fn anthropic_tells_how_a_model_thinks() {
    let yes = json!({ "supported": true });
    let no = json!({ "supported": false });
    let models = listed(ANTHROPIC, json!({ "data": [
        { "id": "new", "display_name": "New", "max_input_tokens": 900_000, "max_tokens": 9_000, "capabilities": {
            "effort": { "supported": true, "low": yes, "xhigh": yes, "max": no }, "structured_outputs": yes, "image_input": yes,
            "thinking": { "supported": true, "types": { "adaptive": yes, "enabled": yes } } } },
        { "id": "old", "capabilities": { "effort": no, "structured_outputs": no,
            "thinking": { "supported": true, "types": { "adaptive": no, "enabled": yes } } } },
    ]})).await;
    let [new, old] = models.as_slice() else {
        panic!("{models:?}");
    };
    assert_eq!(
        (new.label.as_str(), new.context_window, new.max_output),
        ("New", Tokens(900_000), Tokens(9_000))
    );
    assert_eq!(
        (new.route.as_deref(), new.efforts.as_slice()),
        (Some("messages"), &[Effort::Low, Effort::ExtraHigh][..])
    );
    assert_eq!(
        old.route.as_deref(),
        Some("messages with a thinking budget")
    );
    assert_eq!(old.efforts, THREE);
    assert!(new.can.answer_in_json && !old.can.answer_in_json);
    assert!(new.can.see_pictures && !old.can.see_pictures);
}

#[tokio::test]
async fn mistral_and_own_servers_tell_a_little() {
    let models = listed(MISTRAL, json!({ "data": [
        { "id": "large", "max_context_length": 7000, "capabilities": { "completion_chat": true, "reasoning": true, "vision": true } },
        { "id": "code", "capabilities": { "completion_chat": true, "function_calling": false } },
        { "id": "embed", "capabilities": { "completion_chat": false } },
    ]})).await;
    let read: Vec<_> = models
        .iter()
        .map(|model| {
            (
                model.name.0.as_str(),
                model.efforts.as_slice(),
                model.can.use_tools,
            )
        })
        .collect();
    assert_eq!(
        read,
        [
            ("large", &[Effort::High][..], true),
            ("code", &[][..], false)
        ]
    );
    assert_eq!(models[0].context_window, Tokens(7000));
    assert!(models[0].can.see_pictures && !models[1].can.see_pictures);

    // Without anything around the entries.
    let models = listed(
        OWN,
        json!([{ "id": "a", "max_model_len": 5000 }, { "id": "b" }]),
    )
    .await;
    let windows: Vec<_> = models.iter().map(|model| model.context_window.0).collect();
    assert_eq!(windows, [5000, 32_000]);
    assert!(models
        .iter()
        .all(|model| !model.can.think && model.can.use_tools));
}

/// The first entry is from DeepSeek's documentation.
#[tokio::test]
async fn deepseek_tells_everything_but_may_leave_it_out() {
    let models = listed(
        DEEPSEEK,
        json!({ "object": "list", "data": [
            { "id": "deepseek-v4-pro", "object": "model", "owned_by": "deepseek", "name": "DeepSeek-V4-Pro",
              "context_window": 1_048_576, "max_output_tokens": 393_216, "input_modalities": ["text"],
              "output_modalities": ["text"],
              "effort": { "supported_levels": ["low", "high"], "default_level": "high" } },
            { "id": "deepseek-next" },
            { "id": "deepseek-painter", "output_modalities": ["image"] },
        ]}),
    )
    .await;
    let [pro, next] = models.as_slice() else {
        panic!("{models:?}");
    };
    assert_eq!(pro.label, "DeepSeek-V4-Pro");
    assert_eq!(pro.efforts, [Effort::Low, Effort::High]);
    assert_eq!(next.efforts, [Effort::Low, Effort::High, Effort::Max]);
    for model in [pro, next] {
        assert_eq!(
            (model.context_window, model.max_output),
            (Tokens(1_048_576), Tokens(393_216))
        );
        assert!(model.can.think && model.can.use_tools);
    }
}

/// Names as Alibaba lists them.
async fn at_qwen(names: &[&str]) -> Vec<ModelInfo> {
    let entry = |name: &&str| json!({ "id": name, "object": "model", "ownedBy": "system" });
    let list: Vec<_> = names.iter().map(entry).collect();
    listed(TOKEN_PLAN, json!({ "data": list })).await
}

#[tokio::test]
async fn qwen_tells_only_names_so_we_know_the_rest() {
    let expected = [
        ("auto", 1_000_000, 65_536, 0),
        ("qwen4-max", 1_000_000, 262_144, 3),
        ("qwen4-35b-a3b", 1_000_000, 262_144, 3),
        ("qwen3.8-flash", 1_000_000, 131_072, 3),
        ("qwen3.7-plus-2026-05-26", 1_000_000, 65_536, 0),
        ("deepseek-v4-pro", 1_000_000, 65_536, 2),
        ("deepseek-v4-pro-0813", 1_000_000, 65_536, 3),
        ("glm-5.4", 1_048_576, 131_072, 3),
        ("glm-5", 202_752, 16_384, 2),
        ("kimi-k2.5", 262_144, 98_304, 0),
        ("MiniMax-M2.5", 196_608, 32_768, 0),
        ("qwen-plus", 128_000, 16_000, 0),
    ];
    let models = at_qwen(&expected.map(|(name, ..)| name)).await;
    assert_eq!(models.len(), expected.len());
    for (model, (name, window, longest, efforts)) in models.iter().zip(expected) {
        assert_eq!(model.name.0, name);
        assert_eq!(model.context_window, Tokens(window), "{name}");
        assert_eq!(model.max_output, Tokens(longest), "{name}");
        assert_eq!(model.efforts.len(), efforts, "{name}");
        assert_eq!(model.can.think, efforts > 0, "{name}");
    }
}

#[tokio::test]
async fn models_with_only_a_name_are_known_to_see_or_not() {
    let names = [
        "qwen4-max",
        "kimi-k2.5",
        "glm-5.4",
        "glm-5",
        "deepseek-v4-pro",
    ];
    let seeing = at_qwen(&names).await.into_iter();
    let seeing: Vec<_> = seeing.map(|model| model.can.see_pictures).collect();
    assert_eq!(seeing, [true, true, true, false, false]);
    let openai = KeyProvider::openai(Arc::new(FakeProvider::default()), key());
    for (name, sees) in [("gpt-5.6-sol", true), ("o3", true), ("o3-mini", false)] {
        let info = openai.unlisted(&ModelName(name.into()));
        assert_eq!(info.can.see_pictures, sees, "{name}");
    }
}

#[tokio::test]
async fn models_of_qwen_that_do_not_chat_are_left_out() {
    let names = [
        "qwen-image-3.5",
        "qwen-audio-3.0-tts-plus",
        "qwen3.8-omni-flash",
        "qwen3-vl-plus",
        "wan3.0-video",
        "text-embedding-v4",
        "decision-model",
        "qwen-mt-plus",
    ];
    assert!(at_qwen(&names).await.is_empty());
}

#[tokio::test]
async fn a_key_for_qwen_is_used_in_its_region() {
    let regions = [
        (QwenRegion::Singapore, "dashscope-intl.aliyuncs.com"),
        (QwenRegion::Virginia, "dashscope-us.aliyuncs.com"),
        (QwenRegion::Beijing, "dashscope.aliyuncs.com"),
        (QwenRegion::HongKong, "cn-hongkong.dashscope.aliyuncs.com"),
    ];
    for (region, host) in regions {
        let fake = Arc::new(FakeProvider::giving(vec![Ok(json!([]))]));
        let provider = KeyProvider::qwen(region, fake.clone(), key());
        assert!(provider.list_models(&mine()).await.is_ok());
        let address = format!("https://{host}/compatible-mode/v1/models");
        assert_eq!(locked(&fake.asked)[0].url, address);
    }
}

#[tokio::test]
async fn a_list_is_asked_with_the_key() {
    let all = [
        (OPENROUTER, "https://openrouter.ai/api/v1/models"),
        (ZEN, "https://opencode.ai/zen/v1/models"),
        (GO, "https://opencode.ai/zen/go/v1/models"),
        (OPENAI, "https://api.openai.com/v1/models"),
        (ANTHROPIC, "https://api.anthropic.com/v1/models?limit=1000"),
        (MISTRAL, "https://api.mistral.ai/v1/models"),
        (DEEPSEEK, "https://api.deepseek.com/models"),
        (
            QWEN,
            "https://dashscope-intl.aliyuncs.com/compatible-mode/v1/models",
        ),
        (
            TOKEN_PLAN,
            "https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1/models",
        ),
        (
            CODING_PLAN,
            "https://coding-intl.dashscope.aliyuncs.com/v1/models",
        ),
        (OWN, "http://localhost:1/v1/models"),
    ];
    for (create, address) in all {
        let provider = Arc::new(FakeProvider::giving(vec![Ok(json!({ "nothing": 1 }))]));
        let answer = create(provider.clone()).list_models(&mine()).await;
        assert!(matches!(answer, Err(ModelError::BadReply(_))), "{address}");
        assert_eq!(locked(&provider.asked)[0].url, address);
        let signed = locked(&provider.signed).clone();
        if address.contains("anthropic") {
            assert_eq!(signed, [("x-api-key".into(), "my-key".into())]);
            let version = ("anthropic-version".into(), "2023-06-01".into());
            assert_eq!(locked(&provider.asked)[0].headers, [version]);
        } else {
            assert_eq!(signed, [("authorization".into(), "Bearer my-key".into())]);
        }
    }
}

#[test]
fn a_model_that_is_not_listed_can_still_be_used() {
    let unlisted = |create: super::Create, name: &str| {
        let info = create(Arc::default()).unlisted(&ModelName(name.into()));
        assert_eq!(info.name.0, name);
        (info.route.unwrap_or_default(), info.can.think)
    };
    let expected = |format: &str, thinks: bool| (format.to_owned(), thinks);
    assert_eq!(unlisted(ZEN, "claude-x"), expected("messages", false));
    assert_eq!(unlisted(ZEN, "gpt-9"), expected("responses", false));
    assert_eq!(unlisted(GO, "glm-9"), expected("chat completions", false));
    assert_eq!(unlisted(OPENAI, "gpt-9"), expected("responses", true));
    // One that we leave out of the list.
    assert_eq!(
        unlisted(OPENAI, "gpt-4-turbo"),
        expected("chat completions", false)
    );
    assert_eq!(unlisted(ANTHROPIC, "claude-x"), expected("messages", true));
    assert_eq!(
        unlisted(DEEPSEEK, "deepseek-v9"),
        expected("chat completions", true)
    );
    assert_eq!(
        unlisted(TOKEN_PLAN, "qwen4-max"),
        expected("chat completions", true)
    );
    for create in [OPENROUTER, MISTRAL, DEEPSEEK, QWEN, OWN] {
        assert_eq!(unlisted(create, "x"), expected("chat completions", false));
    }
}

#[test]
fn only_openrouter_tells_the_cost_and_only_an_own_server_needs_no_key() {
    let transport = || Arc::new(FakeProvider::default());
    let without_key = OwnServer {
        key: KeyPlace::Nowhere,
        ..own_server()
    };
    let openrouter = KeyProvider::openrouter(transport(), key());
    let openai = KeyProvider::openai(transport(), key());
    let own = KeyProvider::own_server("lab", without_key, transport(), key());
    let table = [
        (openrouter, true, true),
        (openai, false, true),
        (own, false, false),
    ];
    for (provider, tells_cost, needs_credential) in table {
        assert_eq!(provider.tells_cost(), tells_cost);
        assert_eq!(provider.needs_credential(), needs_credential);
    }
}
