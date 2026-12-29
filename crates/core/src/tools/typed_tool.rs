//! The normal way to write a tool.

use async_trait::async_trait;
use schemars::{gen::SchemaSettings, JsonSchema};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};

use super::wrong_names::wrong_names;
use crate::protocol::{
    Access, RunScope, Timeout, Tool, ToolCall, ToolName, ToolOutcome, ToolProblem, ToolSpec,
};

/// A tool whose arguments are a normal Rust type.
///
/// The schema the model sees is made from that same type, so the two cannot differ. The rules of [`Tool`]
/// apply here as well.
#[async_trait]
pub trait TypedTool: Send + Sync {
    /// The arguments. Its field documentation is what the model reads about each one.
    ///
    /// Must have `#[serde(deny_unknown_fields)]`, so that a misspelled option is refused and not ignored.
    type Arguments: DeserializeOwned + JsonSchema + Send;

    /// Describes the tool, without its arguments.
    fn about(&self) -> ToolAbout;

    /// Does the work.
    async fn run(&self, arguments: Self::Arguments, scope: &RunScope) -> ToolOutcome;
}

/// Describes a tool, without its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolAbout {
    /// The name the model uses.
    pub name: ToolName,
    /// What it does and when to use it, for the model.
    pub description: String,
    /// Every kind of access it needs.
    pub access: Vec<Access>,
    /// Access it can use but also works without.
    pub extra_access: Vec<Access>,
    /// How long a call may take.
    pub timeout: Timeout,
    /// Names it had before.
    pub old_names: Vec<ToolName>,
}

/// Turns a [`TypedTool`] into a [`Tool`].
pub struct Typed<T> {
    tool: T,
    spec: ToolSpec,
}

impl<T: TypedTool> Typed<T> {
    /// Wraps a tool and makes its schema.
    pub fn new(tool: T) -> Self {
        let about = tool.about();
        let arguments = schema_of::<T::Arguments>();
        debug_assert_eq!(
            arguments["additionalProperties"], false,
            "the arguments of {:?} need #[serde(deny_unknown_fields)]",
            about.name
        );
        let spec = ToolSpec {
            name: about.name,
            description: about.description,
            arguments,
            access: about.access,
            extra_access: about.extra_access,
            timeout: about.timeout,
            old_names: about.old_names,
        };
        Self { tool, spec }
    }
}

#[async_trait]
impl<T: TypedTool> Tool for Typed<T> {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    fn check(&self, arguments: &Value) -> Result<(), String> {
        read::<T>(arguments, &self.spec.arguments).map(|_| ())
    }

    async fn run(&self, call: ToolCall, scope: &RunScope) -> ToolOutcome {
        match read::<T>(&call.arguments, &self.spec.arguments) {
            Ok(arguments) => self.tool.run(arguments, scope).await,
            Err(problem) => ToolOutcome::Failed {
                problem: ToolProblem::BadArguments,
                text: problem,
                facts: Vec::new(),
            },
        }
    }
}

/// The arguments, or everything that is wrong with them.
fn read<T: TypedTool>(arguments: &Value, schema: &Value) -> Result<T::Arguments, String> {
    T::Arguments::deserialize(arguments).map_err(|error| {
        let first = error.to_string();
        let mut problems = wrong_names(schema, arguments);
        let is_a_name = first.starts_with("missing field") || first.starts_with("unknown field");
        if problems.is_empty() || !is_a_name {
            problems.insert(0, first);
        }
        problems.join(", ")
    })
}

/// The schema of a type, with everything in one place because not every provider follows references.
pub(super) fn schema_of<A: JsonSchema>() -> Value {
    let settings = SchemaSettings::draft07().with(|settings| {
        settings.inline_subschemas = true;
        settings.meta_schema = None;
    });
    json!(settings.into_generator().into_root_schema_for::<A>())
}
