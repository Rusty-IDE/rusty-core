//! The commands that files such as a Makefile name.

use super::technologies::checks;

#[tokio::test]
async fn task_files_are_read_and_only_fill_gaps() {
    let make =
        "CC := gcc\n.PHONY: test\nall: main.o\n\tcc main.o\ntest: all\n\t./test\nlint :\n\tx\n";
    let expected = ["lint: make lint", "test: make test", "build: make all"];
    assert_eq!(checks(&[("Makefile", make)]).await, expected);
    let just = "version := \"1\"\n@check target='a': build\n  x\nbuild:\n  y\n";
    let expected = ["compile: just check", "build: just build"];
    assert_eq!(checks(&[("justfile", just)]).await, expected);
    let task = "version: '3'\ntasks:\n  # all\n  test:\n    cmds:\n      - go\n  'format-check':\n    cmd: x\nvars:\n  build:\n";
    let expected = ["test: task test", "format: task format-check"];
    assert_eq!(checks(&[("Taskfile.yml", task)]).await, expected);
    let both = checks(&[
        ("go.mod", ""),
        ("Makefile", "test:\n\tx\nformat-check:\n\ty\n"),
    ])
    .await;
    assert_eq!(
        both[2..],
        [
            "test: go test ./...",
            "build: go build ./...",
            "format: make format-check"
        ]
    );
}
