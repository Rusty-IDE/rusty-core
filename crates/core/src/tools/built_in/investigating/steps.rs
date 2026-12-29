//! What can be done to a case, and the rules for that.

use schemars::JsonSchema;
use serde::Deserialize;

use super::case::{Case, Claim, ClaimAbout, ClaimStatus, Evidence, EvidenceKind, Shows};
use crate::protocol::CaseStatus;

/// One thing to do.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// Begin a new case. Only as the first step, and without `case`.
    Open {
        /// A few words.
        title: String,
        /// What the user wants to know.
        question: String,
    },
    /// Add something that is either true or not. The first claim of a case is H1, the next one H2.
    Claim {
        /// One sentence that could turn out to be wrong.
        statement: String,
        /// What it is about.
        about: ClaimAbout,
        /// What you would see if it is wrong.
        wrong_if: String,
    },
    /// Add something you saw.
    Evidence(NewEvidence),
    /// Close the case with the answer. Every claim must be decided or named in `undecided`.
    Finish {
        /// The answer to the question, and how sure it is.
        answer: String,
        /// Claims you leave open.
        #[serde(default)]
        undecided: Vec<Undecided>,
    },
    /// Close the case for now, because only the user can help.
    Pause {
        /// What you need from the user.
        needs: String,
    },
}

/// Something that was seen.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewEvidence {
    /// How you saw it.
    how: EvidenceKind,
    /// What you saw, in one or two sentences.
    summary: String,
    /// The claims it is about, such as `["H1"]`.
    #[serde(default)]
    claims: Vec<String>,
    /// What it says about them.
    shows: Shows,
    /// True when it settles them: they are confirmed or refuted now.
    #[serde(default)]
    decides: bool,
    /// The command that was run, or who saw it. Needed when something ran.
    #[serde(default)]
    from: String,
    /// Where it is, such as `src/main.rs:12`.
    #[serde(default)]
    place: String,
    /// The part of the output that matters, word for word. It goes into a file.
    output: Option<String>,
    /// Why nothing can be run here. Needed to confirm a claim about behaviour from reading alone.
    cannot_run: Option<String>,
}

/// A claim that is left open.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Undecided {
    /// Its id.
    claim: String,
    /// Why it could not be decided.
    why: String,
}

/// A case while steps are done to it. Nothing is saved before all of them are.
pub struct Draft {
    pub case: Case,
    /// Long outputs, each with its file.
    pub outputs: Vec<(String, String)>,
    pub now: String,
}

impl Draft {
    /// Does a step, or says what is wrong with it. A closed case is open again after that.
    pub fn apply(&mut self, step: Step) -> Result<(), String> {
        self.case.status = CaseStatus::Open;
        self.case.pause_reason = None;
        match step {
            Step::Open { .. } => {
                return Err("open can only be the first step, and without a case".into())
            }
            Step::Claim {
                statement,
                about,
                wrong_if,
            } => self.add_claim(&statement, about, &wrong_if)?,
            Step::Evidence(seen) => self.add_evidence(seen)?,
            Step::Finish { answer, undecided } => self.finish(&answer, undecided)?,
            Step::Pause { needs } => {
                self.case.pause_reason = Some(filled("needs", &needs)?);
                self.case.status = CaseStatus::Paused;
            }
        }
        self.case.updated_at.clone_from(&self.now);
        Ok(())
    }

    fn add_claim(
        &mut self,
        statement: &str,
        about: ClaimAbout,
        wrong_if: &str,
    ) -> Result<(), String> {
        self.case.claims.push(Claim {
            id: format!("H{}", self.case.claims.len() + 1),
            statement: filled("statement", statement)?,
            about,
            status: ClaimStatus::Open,
            note: format!("Wrong if: {}", filled("wrong_if", wrong_if)?),
            static_only: false,
            updated_at: self.now.clone(),
        });
        self.case.phase = "hypothesize".into();
        Ok(())
    }

    fn add_evidence(&mut self, seen: NewEvidence) -> Result<(), String> {
        for claim in &seen.claims {
            self.claim(claim)?;
        }
        if seen.how.ran() {
            filled("from", &seen.from)?;
        }
        if seen.claims.is_empty() && seen.shows != Shows::Context {
            return Err("name the claims it is about, or use \"shows\": \"context\"".into());
        }
        let id = format!("E{}", self.case.evidence.len() + 1);
        let detail_file = seen.output.map(|output| {
            let file = format!("evidence/{id}.txt");
            self.outputs.push((file.clone(), output));
            file
        });
        self.case.evidence.push(Evidence {
            id,
            kind: seen.how,
            summary: filled("summary", &seen.summary)?,
            location: seen.place,
            source: seen.from,
            detail_file,
            claims: seen.claims.clone(),
            shows: seen.shows,
            by: "lead".into(),
            at: self.now.clone(),
        });
        self.case.phase = "trace".into();
        for claim in &seen.claims {
            match (seen.shows, seen.decides) {
                (Shows::Supports, true) => self.confirm(claim, seen.cannot_run.as_deref())?,
                (Shows::Refutes, true) => self.claim(claim)?.status = ClaimStatus::Refuted,
                (Shows::Refutes, false) => self.doubt(claim)?,
                (Shows::Context, true) => {
                    return Err("what is only context cannot decide a claim".into())
                }
                (Shows::Supports | Shows::Context, false) => {}
            }
        }
        Ok(())
    }

    /// A claim about behaviour needs something that ran, or a reason why nothing can.
    fn confirm(&mut self, id: &str, cannot_run: Option<&str>) -> Result<(), String> {
        let case = &self.case;
        let ran = case
            .evidence_for(id, Shows::Supports)
            .any(|seen| seen.kind.ran());
        let claim = self.claim(id)?;
        claim.static_only = claim.about == ClaimAbout::Behaviour && !ran;
        if claim.static_only {
            let why = cannot_run.filter(|why| !why.trim().is_empty()).ok_or(format!(
                "{id} says what happens when it runs, and nothing was run yet. Run something that shows it, or say in \
                 cannot_run why that is not possible"
            ))?;
            claim.note = format!("{} Nothing was run: {why}", claim.note);
        }
        claim.status = ClaimStatus::Confirmed;
        Ok(())
    }

    /// What was confirmed is open again when something speaks against it.
    fn doubt(&mut self, id: &str) -> Result<(), String> {
        let claim = self.claim(id)?;
        if claim.status == ClaimStatus::Confirmed {
            claim.status = ClaimStatus::Open;
        }
        Ok(())
    }

    fn finish(&mut self, answer: &str, undecided: Vec<Undecided>) -> Result<(), String> {
        for Undecided { claim, why } in undecided {
            let why = filled("why", &why)?;
            let claim = self.claim(&claim)?;
            claim.status = ClaimStatus::Dropped;
            claim.note = format!("{} Undecided: {why}", claim.note);
        }
        let claims = self.case.claims.iter();
        let open = claims.filter(|claim| claim.status == ClaimStatus::Open);
        let open: Vec<_> = open.map(|claim| claim.id.as_str()).collect();
        if !open.is_empty() {
            return Err(format!(
                "these claims are not decided: {}. Add evidence that decides them, or name them in undecided",
                open.join(", ")
            ));
        }
        if self.case.evidence.is_empty() {
            return Err("there is no evidence yet".into());
        }
        self.case.answer = Some(filled("answer", answer)?);
        self.case.status = CaseStatus::Concluded;
        self.case.phase = "model".into();
        Ok(())
    }

    /// The claim with this id. Whoever asks for it changes it.
    fn claim(&mut self, id: &str) -> Result<&mut Claim, String> {
        let claims = self.case.claims.iter();
        let known: Vec<_> = claims.map(|claim| claim.id.clone()).collect();
        let mut claims = self.case.claims.iter_mut();
        let found = claims.find(|claim| claim.id == id);
        let claim = found.ok_or_else(|| {
            let known = known.join(", ");
            format!("there is no claim \"{id}\". The case has: {known}")
        })?;
        claim.updated_at.clone_from(&self.now);
        Ok(claim)
    }
}

/// The text, or that it is missing.
pub fn filled(name: &str, text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(format!("{name} is missing"));
    }
    Ok(text.into())
}
