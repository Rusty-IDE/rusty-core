//! What [`tools`](crate::tools) shares: a tool, its calls, and what tools work with.

mod command;
mod fact;
mod job;
mod mcp;
mod page;
mod picture;
mod sub_agents;
mod tool;
mod tool_runner;

pub use command::{Command, CommandLimits, Risk};
pub use fact::{
    AppTriedBy, CaseStatus, CheckCovers, CheckRanResult, Fact, FilePart, FileVersion,
    GuidelineSeverity,
};
pub use job::{
    Job, JobId, JobInfo, JobInput, JobKind, JobResult, JobStatus, JobWork, Jobs, UnknownJob,
    LONGEST_JOB_WAIT,
};
pub use mcp::{McpConnection, McpServer, OfferedTool};
pub use page::{PageFrame, PageNews, PageView};
pub use picture::{Picture, PictureData, PictureFormat};
pub use sub_agents::{AgentAnswer, AgentNotStarted, SubAgents, START_AGENT};
pub use tool::{Access, Timeout, Tool, ToolCall, ToolOutcome, ToolProblem, ToolSpec};
pub use tool_runner::{CallDecision, CallOrder, Refusal, ToolRunner};
