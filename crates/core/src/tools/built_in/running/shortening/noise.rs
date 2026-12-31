//! Lines that say that all is well, or nothing, for programs that need no rule of their own.

use std::sync::LazyLock;

use regex::RegexSet;

use crate::tools::built_in::patterns::any_of;

/// The programs that print the same, and what is left out of their output.
type Known = (&'static [&'static str], RegexSet);

static NOISE: LazyLock<Vec<Known>> = LazyLock::new(|| {
    vec![
        (&["mvn", "mvnw"], any_of(MAVEN)),
        (&["gradle", "gradlew"], any_of(GRADLE)),
        (&["dotnet"], any_of(DOTNET)),
        (&["go"], any_of(&[r"^go: downloading \S+ \S+$"])),
        (&["bun", "npm", "pnpm", "yarn"], any_of(JAVASCRIPT_INSTALL)),
        (&["pip", "pip3", "uv"], any_of(PYTHON_INSTALL)),
        (
            &["bundle", "composer", "poetry"],
            any_of(&[
                r"^(Using|Fetching) \S+ \(?[\d.]+",
                r"^\s*- Downloading \S+ \(",
            ]),
        ),
        (&["docker", "podman"], any_of(CONTAINERS)),
        (&["terraform", "tofu"], any_of(TERRAFORM)),
        (&["git"], any_of(GIT)),
    ]
});

const MAVEN: &[&str] = &[
    r"^(\[INFO\] )?Download(ing|ed) from \S+: ",
    r"^Progress \(\d+\):",
    r"^\[INFO\]\s*$",
    r"^\[INFO\] -{20,}\s*$",
    r"^\[INFO\] Scanning for projects\.\.\.$",
    r"^\[INFO\] Running \S+$",
    r"^\[INFO\] Tests run: \d+, Failures: 0, Errors: 0, Skipped: \d+, Time elapsed: .* --? in ",
];

const GRADLE: &[&str] = &[
    r"^> Task \S+( (UP-TO-DATE|NO-SOURCE|FROM-CACHE|SKIPPED))?$",
    r"^> Configure project ",
    r"^<[-=]+> \d+% ",
    r"^(Download https?://|Starting a Gradle Daemon|Daemon will be stopped)",
];

const DOTNET: &[&str] = &[
    r"^\s+Determining projects to restore\.\.\.$",
    r"^\s+All projects are up-to-date for restore\.$",
    r"^\s+Restored \S+ \(in ",
    r"^(MSBuild version |Welcome to \.NET)",
];

const JAVASCRIPT_INSTALL: &[&str] = &[
    r"^npm (warn|WARN) deprecated ",
    r"^npm (notice|NOTICE)\b",
    r"^\d+ packages? (is|are) looking for funding$",
    r"^\s+run `npm fund` for details$",
    r"^\s*WARN\s+deprecated ",
    r"^Progress: resolved \d+",
    r"^\[\d/\d\] ",
    r"^warning .* has (unmet|incorrect) peer dependency",
];

const PYTHON_INSTALL: &[&str] = &[
    r"^\s*(Collecting|Downloading|Using cached|Obtaining|Preparing metadata|Building wheel|Created wheel) ",
    r"^\s*(Stored in directory|Installing build dependencies|Getting requirements to build)",
    r"^Requirement already satisfied: ",
    r"^\s*━+",
    r"^\[notice\] ",
];

const CONTAINERS: &[&str] = &[
    r"^#\d+ (sha256:|transferring |extracting |resolve |DONE |CACHED$|exporting |\[internal\] |\[auth\] )",
    r"^\W*[0-9a-f]{12}:? (Pulling fs layer|Waiting|Downloading|Verifying Checksum|Download complete|Extracting|Pull complete|Already exists)",
    r"^ ---> ([0-9a-f]{6,}$|Running in |Using cache)",
    r"^Removing intermediate container ",
];

const TERRAFORM: &[&str] = &[
    r"^\S+: (Refreshing state|Reading)\.\.\.",
    r"^\S+: Read complete after ",
    r"^\S+: Still \w+\.\.\. \[",
    r"^\s*# \(\d+ unchanged \w+ hidden\)$",
    r"^(Acquiring|Releasing) state lock\.",
    r"^- (Finding|Installing|Installed|Reusing previous version|Using previously-installed)\b",
];

/// Not for output with changes in it, where such a line can be code.
const GIT: &[&str] = &[
    r"^(remote: )?(Enumerating|Counting|Compressing|Writing|Receiving|Resolving|Updating files).*(\d+%|done\.?)",
    r"^(remote: )?Total \d+ \(delta \d+\)",
    r"^remote:\s*$",
    r"^Delta compression using ",
    // What could be done next.
    r"^  \(.*\)$",
];

/// Leaves out the noise of a program. Other output stays as it is.
pub(super) fn shorten(program: &str, output: &str) -> String {
    let known = NOISE
        .iter()
        .find(|(programs, _)| programs.contains(&program));
    let Some((_, noise)) = known else {
        return output.into();
    };
    let lines = output.lines().filter(|line| !noise.is_match(line));
    lines.collect::<Vec<_>>().join("\n")
}
