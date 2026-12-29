//! When a request is refused, and what the user is warned about.

use serde_json::json;

use super::requests::{change_info, everything, known_model, model, only, request, PARENT, RUN};
use crate::{
    gate::{let_in, Available},
    protocol::{
        AutoChoice, CheckName, Cost, Effort, FoundModel, LevelModels, Limits, ModelChoice,
        ModelInfo, ModelRef, Reason, ReplyFormat, RunPass, Tokens,
    },
    recipe::{Recipe, WantedTools},
};

fn usual() -> Recipe {
    request(WantedTools::Usual).build()
}

fn reasons(recipe: Recipe, available: &Available) -> Vec<String> {
    let rejection = let_in(RUN, recipe, available).expect_err("the request is refused");
    texts(rejection.reasons)
}

fn pass(recipe: Recipe, available: &Available) -> RunPass {
    let_in(RUN, recipe, available).expect("the request is let in")
}

fn texts(reasons: Vec<Reason>) -> Vec<String> {
    reasons.into_iter().map(|reason| reason.0).collect()
}

fn with_model(change: impl FnOnce(&mut ModelInfo)) -> Available {
    let mut available = everything();
    change_info(&mut available.models[0], change);
    available
}

fn same_model_for_every_level() -> ModelChoice {
    let thinking = |effort| ModelRef {
        effort: Some(effort),
        ..model("big")
    };
    ModelChoice::Auto(Box::new(LevelModels {
        light: thinking(Effort::Low),
        standard: thinking(Effort::Medium),
        heavy: thinking(Effort::High),
        rated_by: model("jev"),
    }))
}

#[test]
fn a_model_that_cannot_do_the_work_is_refused() {
    let format = ReplyFormat::Json {
        name: "result".into(),
        schema: json!({}),
    };
    let json = request(WantedTools::Usual).answer(format).build();
    let table = [
        (
            usual(),
            with_model(|info| info.can.use_tools = false),
            "big cannot use tools.",
        ),
        (
            json,
            with_model(|info| info.can.answer_in_json = false),
            "big cannot answer in the wanted form.",
        ),
        (
            usual(),
            with_model(|info| info.can.run_own_tools = true),
            "big runs tools of its own that cannot be controlled.",
        ),
        (
            usual(),
            Available {
                models: Vec::new(),
                ..everything()
            },
            "The model \"big\" is not known.",
        ),
    ];
    for (recipe, available, expected) in table {
        assert_eq!(reasons(recipe, &available), [expected]);
    }
}

#[test]
fn a_model_without_tools_is_fine_for_a_request_without_tools() {
    let available = with_model(|info| info.can.use_tools = false);
    pass(request(WantedTools::None).build(), &available);
}

#[test]
fn a_missing_sign_in_is_named_once_for_a_model_used_at_every_level() {
    let mut available = Available {
        auto: AutoChoice::Possible,
        ..everything()
    };
    available.models[0].signed_in = false;
    let recipe = Recipe {
        models: same_model_for_every_level(),
        ..usual()
    };
    assert_eq!(reasons(recipe, &available), ["Sign in to use big."]);
}

#[test]
fn auto_needs_a_chooser() {
    let recipe = Recipe {
        models: same_model_for_every_level(),
        ..usual()
    };
    let expected = ["Automatic model selection is not set up. Pick a model."];
    assert_eq!(reasons(recipe, &everything()), expected);
}

#[test]
fn a_tool_asked_for_by_name_must_exist_and_be_allowed() {
    let recipe = request(only(&["read_file", "missing", "save_plan"])).build();
    let expected = [
        "There is no tool \"missing\".",
        "The tool \"save_plan\" cannot be used: Execute mode does not allow it.",
    ];
    assert_eq!(reasons(recipe, &everything()), expected);
}

#[test]
fn every_reason_is_given_and_not_only_the_first() {
    let mut available = everything();
    available.models[0].signed_in = false;
    available.skills = Err(Reason::new("The skill \"old\" does not exist."));
    let checks = vec![CheckName("tests".into())];
    let recipe = request(only(&["missing"])).finish_checks(checks).build();
    let expected = [
        "The skill \"old\" does not exist.",
        "Sign in to use big.",
        "There is no tool \"missing\".",
        "There is no finish check \"tests\".",
    ];
    assert_eq!(reasons(recipe, &available), expected);
}

#[test]
fn a_request_from_an_unknown_run_is_refused() {
    let recipe = request(WantedTools::Usual).parent(PARENT).build();
    assert_eq!(
        reasons(recipe, &everything()),
        ["The run that asks for this one is not known."]
    );
}

#[test]
fn a_model_that_may_not_work_is_a_warning() {
    let mut available = everything();
    let known = known_model("big");
    available.models[0].found = FoundModel::Assumed(known.found.info().clone());
    available.models[0].cost_known = false;
    let limits = Limits {
        cost: Some(Cost(1)),
        ..Limits::default()
    };
    let recipe = request(WantedTools::Usual).limits(limits).build();
    let expected = [
        "big is not on its provider's list. It may not work.",
        "The cost of big is not known, so the cost limit does not work.",
    ];
    assert_eq!(texts(pass(recipe, &available).warnings), expected);
}

#[test]
fn a_model_that_can_read_only_a_little_is_a_warning() {
    let warned = |window| {
        let mut available = everything();
        let mut info = known_model("big").found.info().clone();
        info.context_window = Tokens(window);
        available.models[0].found = FoundModel::Listed(info);
        texts(pass(request(WantedTools::Usual).build(), &available).warnings)
    };
    let why = "big can read only 15999 tokens at once. That is too little to work with tools well.";
    assert_eq!(warned(15_999), [why]);
    assert!(warned(16_000).is_empty());
}

#[test]
fn a_small_model_that_cannot_be_used_is_left_out_with_a_warning() {
    let recipe = request(WantedTools::Usual)
        .small_model(model("small"))
        .build();
    let mut available = everything();
    available.models.push(known_model("small"));
    let good = pass(recipe.clone(), &available);
    assert_eq!(
        (good.small_model, good.warnings),
        (Some(model("small")), Vec::new())
    );

    available.models[1].signed_in = false;
    let bad = pass(recipe, &available);
    assert_eq!(bad.small_model, None);
    let expected = ["The small model \"small\" cannot be used. The run works without it."];
    assert_eq!(texts(bad.warnings), expected);
}
