//! How commands are rated, and what "allow for session" covers.

use crate::{
    protocol::{Grant, Risk},
    test_support::command,
    tools::{offered_grant, rate},
};

/// Splits a command line at its spaces.
fn rated(line: &str) -> Risk {
    let words: Vec<_> = line.split(' ').collect();
    rate(&command(words[0], &words[1..]))
}

#[test]
fn looking_building_and_testing_are_normal() {
    let lines = [
        "grep -r deploy src",
        "find . -name delete",
        "git status",
        "git ls-remote --tags origin",
        "git tag --list v1",
        "git log --grep=remove",
        "cargo test deploy",
        "./mvnw -q test",
        "python3 -m pytest deploy/test_runtime.py",
        "tsc --noEmit",
        "terraform -chdir=live validate",
        "helm template .",
    ];
    for line in lines {
        assert_eq!(rated(line), Risk::Normal, "{line}");
    }
}

#[test]
fn deleting_publishing_and_losing_work_are_destructive() {
    let lines = [
        "rm notes.txt",
        "/bin/rm notes.txt",
        "find . -delete",
        "git push origin main",
        "git reset --hard",
        "git branch -D old",
        "git stash drop",
        "npm publish",
        "bash scripts/deploy.sh",
        "kubectl delete pod web",
        "terraform apply plan",
        "terragrunt run --all destroy",
        "terraform state rm aws_vpc.main",
        "curl -X DELETE https://example.com/items/1",
    ];
    for line in lines {
        assert_eq!(rated(line), Risk::Destructive, "{line}");
    }
}

#[test]
fn harm_inside_a_script_is_seen() {
    let script = command("sh", &["-c", "cd /tmp/build && rm -rf /tmp/build/out"]);
    assert_eq!(rate(&script), Risk::Destructive);
}

#[test]
fn what_we_do_not_know_is_elevated() {
    let lines = [
        "mv a b",
        "chmod -R 777 .",
        "kill 1",
        "docker exec db sh",
        "npm run build",
        "git commit -m x",
        "git remote add other url",
        "git -C other status",
        "find . -exec cat {} +",
        "python3 deploy/run_all.py",
        "./ls",
    ];
    for line in lines {
        assert_eq!(rated(line), Risk::Elevated, "{line}");
    }
}

#[test]
fn only_a_program_that_looks_is_allowed_as_a_whole() {
    let looks = command("git", &["status"]);
    assert_eq!(offered_grant(&looks), Grant::Program("git".into()));
    for (program, argument) in [("git", "commit"), ("cargo", "test"), ("./ls", "src")] {
        let grant = offered_grant(&command(program, &[argument]));
        assert!(
            matches!(grant, Grant::ExactCommand { .. }),
            "{program} {argument}"
        );
    }
}

#[test]
fn correcting_code_is_asked_about_but_not_destructive() {
    for line in ["dart fix --apply", "./mvnw spotless:apply", "npm install"] {
        assert_eq!(rated(line), Risk::Elevated, "{line}");
    }
}
