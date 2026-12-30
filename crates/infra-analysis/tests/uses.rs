//! Who uses which module, unit and file.
use rusty_infra_analysis::{classify, is_candidate, InfraGraph, InfraKind};

fn graph(files: &[(&str, &str)]) -> InfraGraph {
    let all: Vec<String> = files.iter().map(|file| file.0.to_owned()).collect();
    InfraGraph::build(files, &all)
}

fn used<'a>(graph: &'a InfraGraph, user: &str) -> Vec<&'a str> {
    let all = graph.file_uses();
    let mut used: Vec<_> = all.into_iter().filter(|one| one.0 == user).collect();
    used.sort_unstable();
    used.into_iter().map(|one| one.1).collect()
}

#[test]
fn a_module_is_used_with_all_its_files() {
    let live = "terraform {\n  backend \"s3\" {}\n}\nprovider \"aws\" {}\nmodule \"net\" {\n  source = \"../modules/net\"\n}\nmodule \"far\" {\n  source  = \"acme/far/aws\"\n  version = \"1.2\"\n}\nmodule \"git\" {\n  source = \"git::https://a.b/c.git//x\"\n}\n";
    let net = "variable \"range\" {}\nvariable \"name\" {\n  default = \"a\"\n}\nresource \"aws_vpc\" \"main\" {}\noutput \"id\" {}\n";
    let graph = graph(&[
        ("live/main.tf", live),
        ("modules/net/main.tf", net),
        ("modules/net/more.tf", ""),
        ("modules/net/README.md", ""),
        ("modules/net/sub/main.tf", ""),
    ]);
    let wanted = ["modules/net/main.tf", "modules/net/more.tf"];
    assert_eq!(used(&graph, "live/main.tf"), wanted);

    let live = &graph.modules["live"];
    assert_eq!(live.state.as_deref(), Some("s3"));
    assert!(live.providers.contains("aws"));
    let calls: Vec<_> = live
        .calls
        .iter()
        .map(|call| (&*call.name, call.version.as_deref(), call.line))
        .collect();
    assert_eq!(
        calls,
        [("net", None, 5), ("far", Some("1.2"), 8), ("git", None, 12)]
    );
    let net = &graph.modules["modules/net"];
    assert!(net.required.contains("range") && !net.required.contains("name"));
    assert_eq!(net.resources[0].name, "aws_vpc.main");
    assert_eq!(net.outputs[0].name, "id");
}

#[test]
fn a_unit_uses_what_it_and_its_included_files_name() {
    let unit = "include \"root\" {\n  path = find_in_parent_folders(\"root.hcl\")\n}\ninclude \"env\" {\n  path = \"../../../shared/app.hcl\"\n}\ndependency \"db\" {\n  config_path = \"../db\"\n}\n";
    let root = "locals {\n  region = read_terragrunt_config(find_in_parent_folders(\"region.hcl\"))\n  # read_terragrunt_config(\"${get_repo_root()}/old.hcl\")\n}\n";
    let shared = "terraform {\n  source = \"${dirname(find_in_parent_folders(\"root.hcl\"))}/../modules//app\"\n}\ndependencies {\n  paths = [\"../vpc\", \"${get_env(\"X\")}/no\"]\n}\n";
    let graph = graph(&[
        ("live/root.hcl", root),
        ("live/eu/region.hcl", "locals {}\n"),
        ("live/eu/app/terragrunt.hcl", unit),
        ("live/eu/db/terragrunt.hcl", ""),
        ("live/eu/vpc/terragrunt.hcl", ""),
        ("modules/app/main.tf", ""),
        ("shared/app.hcl", shared),
        ("old.hcl", ""),
    ]);
    let wanted = [
        "live/eu/db/terragrunt.hcl",
        "live/eu/region.hcl",
        "live/eu/vpc/terragrunt.hcl",
        "live/root.hcl",
        "modules/app/main.tf",
        "shared/app.hcl",
    ];
    assert_eq!(used(&graph, "live/eu/app/terragrunt.hcl"), wanted);
}

#[test]
fn paths_from_the_repository_and_the_included_file_are_understood() {
    let source = |path: &str| {
        format!("include \"root\" {{\n  path = find_in_parent_folders()\n}}\nterraform {{\n  source = \"{path}\"\n}}\n")
    };
    for path in [
        "${get_repo_root()}/modules/a",
        "${get_repo_root()}//modules/a",
        "${get_parent_terragrunt_dir()}/../modules/a",
        "${get_terragrunt_dir()}/../../modules/a",
        "../../modules/a",
    ] {
        let text = source(path);
        let graph = graph(&[
            ("live/terragrunt.hcl", ""),
            ("live/a/terragrunt.hcl", &text),
            ("modules/a/main.tf", ""),
        ]);
        let wanted = ["live/terragrunt.hcl", "modules/a/main.tf"];
        assert_eq!(used(&graph, "live/a/terragrunt.hcl"), wanted, "{path}");
    }
}

#[test]
fn a_shared_file_is_known_by_its_content() {
    let shared = "# Europe\nlocals {\n  region = \"eu\"\n}\n";
    assert_eq!(
        classify("live/region.hcl", shared),
        Some(InfraKind::Terragrunt)
    );
    let policy = "path \"secret/*\" {\n  capabilities = [\"read\"]\n}\n";
    assert_eq!(classify("vault/policy.hcl", policy), None);
    assert!(is_candidate("live/region.hcl") && !is_candidate("live/.terraform.lock.hcl"));
    assert_eq!(classify("a/main.tofu", ""), Some(InfraKind::Terraform));
}
