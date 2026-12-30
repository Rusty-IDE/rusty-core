//! What a plan of Terraform or OpenTofu would do.
//!
//! `read_plan.rs` is the tool. `plan.rs` reads the file, `values.rs` compares the settings of a resource, and `written.rs` writes the
//! answer.
//!
//! A plan can have thousands of lines, and the one that destroys a database is easy to miss. So what is lost comes first, with the
//! setting that causes it.
//!
//! Terraform marks secrets in the plan, but writes them down. They are never shown here, and neither is a setting whose name
//! sounds like one.
//!
//! Known weaknesses: a secret that is not marked and has a harmless name is shown. Whether something holds data is guessed from its
//! type.

mod plan;
mod read_plan;
#[cfg(test)]
mod tests;
mod values;
mod written;

pub use read_plan::ReadPlan;
