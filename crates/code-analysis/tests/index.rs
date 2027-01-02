//! Clicking on a method: the same small shop in each language, and what makes it harder.

use rusty_code_analysis::CodeIndex;

fn index(files: &[(&str, &str)]) -> CodeIndex {
    let mut index = CodeIndex::default();
    for (path, text) in files {
        let facts = index.read(path, text).unwrap();
        index.insert((*path).to_owned(), facts);
    }
    index
}

/// Where a click leads to, as `Type.method`, `Type.method!` when a framework uses it, or `(Type.method)` when it has no body. `place` is a text that is there once, and
/// the click is on the last name in it.
fn click(files: &[(&str, &str)], path: &str, place: &str) -> Vec<String> {
    let text = files.iter().find(|(one, _)| *one == path).unwrap().1;
    assert_eq!(text.matches(place).count(), 1, "`{place}` in {path}");
    let offset = text.find(place).unwrap() + place.len();
    let is_part = |ch: char| !ch.is_alphanumeric() && ch != '_';
    let word = place.rsplit(is_part).next().unwrap();
    let found = index(files).destinations(path, u32::try_from(offset).unwrap(), word);
    let named = found.into_iter().map(|one| {
        let file = files.iter().find(|(path, _)| *path == one.path).unwrap().1;
        let (before, after) = file.split_at(one.start_byte as usize);
        // `name = () => {}` begins at the function.
        let is_value = before.ends_with(&format!("{} = ", one.name));
        assert!(after.starts_with(&one.name) || is_value);
        let name = match &one.container {
            Some(container) => format!("{container}.{}", one.name),
            None => one.name.clone(),
        };
        if one.wired {
            format!("{name}!")
        } else if one.declared_only {
            format!("({name})")
        } else {
            name
        }
    });
    named.collect()
}

/// An interface with two implementations, an unrelated type with the same method, and a type that uses the interface.
const SHOPS: [(&str, &str); 9] = [
    (
        "a.java",
        "package a;\ninterface Svc { void pay(); }\nclass Card implements Svc { public void pay() {} }\nclass Cash implements Svc { public void pay() {} }\nclass Other { public void pay() {} }\nclass Use {\n  private final Svc svc;\n  void bare() { /*bare*/svc.pay(); }\n  void own() { /*own*/this.svc.pay(); }\n  void given(Svc p) { /*given*/p.pay(); }\n}\n",
    ),
    (
        "a.kt",
        "package a\n\ninterface Svc {\n  fun pay()\n}\n\nclass Card : Svc {\n  override fun pay() {\n  }\n}\n\nclass Cash : Svc {\n  override fun pay() {\n  }\n}\n\nclass Other {\n  fun pay() {\n  }\n}\n\nclass Use(private val svc: Svc) {\n  fun bare() {\n    /*bare*/svc.pay()\n  }\n\n  fun own() {\n    /*own*/this.svc.pay()\n  }\n\n  fun given(p: Svc) {\n    /*given*/p.pay()\n  }\n}\n",
    ),
    (
        "a.cs",
        "namespace A;\ninterface Svc { void pay(); }\nclass Card : Svc { public void pay() {} }\nclass Cash : Svc { public void pay() {} }\nclass Other { public void pay() {} }\nclass Use {\n  private readonly Svc svc;\n  void bare() { /*bare*/svc.pay(); }\n  void own() { /*own*/this.svc.pay(); }\n  void given(Svc p) { /*given*/p.pay(); }\n}\n",
    ),
    (
        "a.cpp",
        "class Svc { public: virtual void pay() = 0; };\nclass Card : public Svc { public: void pay() override {} };\nclass Cash : public Svc { public: void pay() override {} };\nclass Other { public: void pay() {} };\nclass Use {\n  Svc* svc;\n  void bare() { /*bare*/svc->pay(); }\n  void own() { /*own*/this->svc->pay(); }\n  void given(const Svc& p) { /*given*/p.pay(); }\n};\n",
    ),
    (
        "a.php",
        "<?php\nnamespace A;\ninterface Svc { public function pay(); }\nclass Card implements Svc { public function pay() {} }\nclass Cash implements Svc { public function pay() {} }\nclass Other { public function pay() {} }\nclass User {\n  function __construct(private Svc $svc) {}\n  function own() { /*own*/$this->svc->pay(); }\n  function given(?Svc $p) { /*given*/$p->pay(); }\n}\n",
    ),
    (
        "a.py",
        "class Svc:\n    def pay(self): ...\nclass Card(Svc):\n    def pay(self): pass\nclass Cash(Svc):\n    def pay(self): pass\nclass Other:\n    def pay(self): pass\nclass Use:\n    def __init__(self, svc: Svc):\n        self.svc = svc\n    def own(self):\n        '/*own*/'; self.svc.pay()\n    def given(self, p: \"Svc | None\"):\n        '/*given*/'; p.pay()\n",
    ),
    (
        "a.ts",
        "export interface Svc { pay(): void }\nclass Card implements Svc { pay() {} }\nclass Cash implements Svc { pay() {} }\nclass Other { pay() {} }\nclass Use {\n  constructor(private readonly svc: Svc) {}\n  own() { /*own*/this.svc.pay(); }\n  given(p: Svc | null) { /*given*/p?.pay(); }\n}\n",
    ),
    (
        "a.go",
        "package a\ntype Svc interface { pay(int) error }\ntype Card struct{}\nfunc (c *Card) pay(sum int) error { return nil }\ntype Cash struct{}\nfunc (Cash) pay(sum int) error { return nil }\ntype Other struct{}\nfunc (Other) pay() {}\ntype Use struct { svc Svc }\nfunc (u *Use) own() { /*own*/u.svc.pay(1) }\nfunc given(p Svc) { /*given*/p.pay(1) }\n",
    ),
    (
        "a.rs",
        "trait Svc { fn pay(&self); }\nstruct Card;\nimpl Svc for Card { fn pay(&self) {} }\nstruct Cash;\nimpl Svc for Cash { fn pay(&self) {} }\nstruct Other;\nimpl Other { fn pay(&self) {} }\nstruct Use { svc: std::sync::Arc<dyn Svc + Send> }\nimpl Use {\n  fn own(&self) { /*own*/self.svc.pay(); }\n  fn given(p: &impl Svc) { /*given*/p.pay(); }\n}\n",
    ),
];

#[test]
fn a_call_leads_to_every_implementation_and_then_to_the_interface() {
    for shop in SHOPS {
        let (path, text) = shop;
        for mark in ["/*bare*/", "/*own*/", "/*given*/"] {
            let Some(start) = text.find(mark) else {
                assert_eq!(mark, "/*bare*/", "{path}");
                continue;
            };
            let end = start + text[start..].find("pay").unwrap() + "pay".len();
            let mut found = click(&[shop], path, &text[start..end]);
            // In Python the interface is a class like any other.
            if path == "a.py" {
                assert!(found.contains(&"Svc.pay".to_owned()), "{found:?}");
                found.retain(|one| one != "Svc.pay");
                found.push("(Svc.pay)".into());
            }
            assert_eq!(
                found,
                ["Card.pay", "Cash.pay", "(Svc.pay)"],
                "{path} {mark}"
            );
        }
    }
}

#[test]
fn a_method_of_an_interface_leads_to_its_implementations() {
    for shop in SHOPS {
        let (path, text) = shop;
        let end = text.find("pay").unwrap() + "pay".len();
        let found = click(&[shop], path, &text[..end]);
        assert_eq!(found, ["Card.pay", "Cash.pay"], "{path}");
    }
}

#[test]
fn nothing_is_said_about_what_is_not_known() {
    let text = "class A {\n  void only() {}\n  void use() { Missing.call(); var x = 1; }\n}\n";
    let files = [("A.java", text)];
    for place in ["void only", "Missing.call", "var x"] {
        assert!(click(&files, "A.java", place).is_empty(), "{place}");
    }
    assert!(index(&files).destinations("Other.java", 0, "A").is_empty());
    for (path, is_covered) in [
        ("a.kt", true),
        ("a.h", true),
        ("a.ts", true),
        ("a.rb", false),
        ("a.md", false),
    ] {
        assert_eq!(CodeIndex::covers(path), is_covered, "{path}");
    }
}

#[test]
fn java_and_kotlin_implement_the_same_interfaces() {
    let files = [
        ("api/Svc.java", "package api;\npublic interface Svc { void pay(); }\n"),
        ("j/Card.java", "package j;\nimport api.Svc;\nclass Card implements Svc { public void pay() {} }\n"),
        ("k/Cash.kt", "package k\n\nimport api.Svc\n\nclass Cash : Svc {\n  override fun pay() {\n  }\n}\n"),
        ("k/Use.kt", "package k\n\nimport api.Svc\n\nclass Use(val svc: Svc) {\n  fun go() {\n    svc.pay()\n  }\n}\n"),
    ];
    assert_eq!(
        click(&files, "k/Use.kt", "svc.pay"),
        ["Card.pay", "Cash.pay", "(Svc.pay)"]
    );
    assert_eq!(
        click(&files, "api/Svc.java", "void pay"),
        ["Card.pay", "Cash.pay"]
    );
}

#[test]
fn another_interface_with_the_same_name_is_not_meant() {
    let files = [
        ("a/Svc.java", "package a;\npublic interface Svc { void pay(); }\n"),
        ("b/Svc.java", "package b;\npublic interface Svc { void pay(); }\n"),
        ("a/Right.java", "package a;\nclass Right implements Svc { public void pay() {} }\n"),
        ("b/Wrong.java", "package b;\nclass Wrong implements Svc { public void pay() {} }\n"),
        ("c/Foreign.java", "package c;\nimport org.other.Svc;\nclass Foreign implements Svc { public void pay() {} }\n"),
    ];
    assert_eq!(click(&files, "a/Svc.java", "void pay"), ["Right.pay"]);
}

#[test]
fn types_are_followed_through_fields_bases_and_overloads() {
    let files = [
        ("a/Base.java", "package a;\npublic interface Base { void pay(); void pay(int sum); }\n"),
        ("a/Svc.java", "package a;\npublic interface Svc extends Base {}\n"),
        ("a/Card.java", "package a;\npublic abstract class Card implements Svc { public void pay() {} public void pay(int s) {} }\n"),
        ("a/Gold.java", "package a;\npublic class Gold extends Card { public void pay(int s) {} }\n"),
        ("a/Shop.java", "package a;\npublic class Shop { protected Svc svc; }\n"),
        // It sees `Svc` only through the field that it inherits.
        ("b/Use.java", "package b;\nimport a.Shop;\nclass Use extends Shop {\n  void go() { svc.pay(); }\n  void far(Use other) { other.svc.pay(1); }\n}\n"),
    ];
    let all = [
        "Card.pay",
        "Card.pay",
        "Gold.pay",
        "(Base.pay)",
        "(Base.pay)",
    ];
    assert_eq!(click(&files, "b/Use.java", "go() { svc.pay"), all);
    assert_eq!(click(&files, "b/Use.java", "other.svc.pay"), all);
    assert_eq!(click(&files, "a/Base.java", "{ void pay"), ["Card.pay"]);
    assert_eq!(
        click(&files, "a/Base.java", "(); void pay"),
        ["Card.pay", "Gold.pay"]
    );
}

#[test]
fn a_circle_of_bases_ends() {
    let text = "class A extends B { void f() {} }\nclass B extends A { void f() {} }\nclass C { A a; void g() { a.f(); a.none(); } }\n";
    assert_eq!(click(&[("A.java", text)], "A.java", "a.f"), ["A.f", "B.f"]);
    assert!(click(&[("A.java", text)], "A.java", "a.none").is_empty());
}

#[test]
fn a_method_can_be_in_another_file_than_its_type() {
    let files = [
        (
            "svc.h",
            "class Svc { public: virtual void pay(int) = 0; void (*done)(int) = 0; };\n",
        ),
        (
            "card.h",
            "#include \"svc.h\"\nclass Card : public Svc { public: void pay(int) override; };\n",
        ),
        (
            "card.cpp",
            "#include \"card.h\"\nvoid Card::pay(int sum) {}\n",
        ),
        (
            "use.h",
            "#include \"svc.h\"\nclass Use { Svc* svc; Svc* make(); void go(); };\n",
        ),
        (
            "use.cpp",
            "#include \"use.h\"\nvoid Use::go() { svc->pay(1); }\n",
        ),
    ];
    assert_eq!(
        click(&files, "use.cpp", "svc->pay"),
        ["Card.pay", "(Svc.pay)"]
    );
    assert_eq!(click(&files, "svc.h", "virtual void pay"), ["Card.pay"]);
}

#[test]
fn fields_are_found_however_they_are_written() {
    let kinds = [
        ("a.java", "interface S { void f(); }\nrecord R(S s) { void g() { s.f(); } }\n", "s.f"),
        ("a.cs", "interface S { void f(); }\nclass R(S s) { void g() { s?.f(); } }\n", "s?.f"),
        ("b.cs", "interface S { void f(); }\nclass R { public S? P { get; set; } void g() { P.f(); } }\n", "P.f"),
        ("a.kt", "interface S {\n  fun f()\n}\n\nclass R {\n  lateinit var s: S\n\n  fun g() {\n    s.f()\n  }\n}\n", "s.f"),
        ("a.php", "<?php\ninterface S { function f(); }\nclass R { private $s; function __construct(S $s) { $this->s = $s; } function g() { $this->s->f(); } }\n", "$this->s->f"),
        ("b.php", "<?php\ninterface S { function f(); }\nclass R { private ?S $s; function g() { $this->s?->f(); } }\n", "$this->s?->f"),
    ];
    for (path, text, place) in kinds {
        assert_eq!(click(&[(path, text)], path, place), ["(S.f)"], "{path}");
    }
    let python = "class S:\n    def f(self): pass\nclass R:\n    a: S\n    def __init__(self, b: Optional[S]):\n        self.b = b\n        self.c = S()\n    def g(self):\n        self.a.f()\n        self.b.f()\n        self.c.f()\n";
    for place in ["self.a.f", "self.b.f", "self.c.f"] {
        assert_eq!(
            click(&[("a.py", python)], "a.py", place),
            ["S.f"],
            "{place}"
        );
    }
}

#[test]
fn what_a_call_gives_back_has_a_type() {
    let java = "class S { void f() {} }\nclass M {\n  S one() { return null; }\n  java.util.Optional<S> maybe() { return null; }\n  static M make() { return null; }\n  void go() {\n    one().f();\n    maybe().get().f();\n    M.make().one().f();\n    new S().f();\n    var held = this.one();\n    held.f();\n    nothing().f();\n  }\n}\n";
    for place in ["    one().f", "get().f", ".one().f", "new S().f", "held.f"] {
        assert_eq!(
            click(&[("M.java", java)], "M.java", place),
            ["S.f"],
            "{place}"
        );
    }
    assert!(click(&[("M.java", java)], "M.java", "nothing().f").is_empty());

    let kinds = [
        ("a.kt", "class S {\n  fun f() {\n  }\n}\n\nclass M {\n  fun one(): S? = null\n\n  fun go() {\n    val held = one()\n    held?.f()\n  }\n}\n", "held?.f"),
        ("a.cs", "class S { void f() {} }\nclass M { async Task<S> One() { } async void Go() { var held = await One(); held.f(); } }\n", "held.f"),
        ("a.php", "<?php\nclass S { function f() {} }\nclass M { function one(): ?S {} static function make(): static {} function go() { $held = M::make()->one(); $held->f(); } }\n", "$held->f"),
        ("a.py", "class S:\n    def f(self): pass\ndef one() -> \"S\": pass\nasync def go():\n    held = await one()\n    held.f()\n", "held.f"),
        ("a.cpp", "class S { public: void f() {} };\nstd::unique_ptr<S> one() { return nullptr; }\nvoid go() { auto held = one(); held->f(); }\n", "held->f"),
        ("a.ts", "class S { f() {} }\nclass M { async one(): Promise<S | null> { return null }\n async go() { const held = (await this.one())!; held.f(); } }\n", "held.f"),
        ("a.go", "package a\ntype S struct{}\nfunc (S) f() {}\nfunc one() (*S, error) { return nil, nil }\nfunc run() { held, err := one(); held.f() }\n", "held.f"),
        ("a.rs", "struct S;\nimpl S { fn make() -> Result<Self, ()> { Ok(S) } fn f(&self) {} }\nfn run() { let held = std::sync::Arc::new(S::make().unwrap()); held.clone().f(); }\n", "held.clone().f"),
    ];
    for (path, text, place) in kinds {
        assert_eq!(click(&[(path, text)], path, place), ["S.f"], "{path}");
    }
}

#[test]
fn values_that_need_each_other_end() {
    let text = "class A { void f() { var a = b.x(); var b = a.x(); a.g(); } }\n";
    assert!(click(&[("A.java", text)], "A.java", "a.g").is_empty());
    let text = format!(
        "class A {{ void f() {{ make(){}.pay(); }} }}\n",
        ".get()".repeat(200)
    );
    assert!(click(&[("A.java", &text)], "A.java", ".get().pay").is_empty());
    let text = "function f() { let a = b; let b = a; a.g(); }\n";
    assert!(click(&[("a.ts", text)], "a.ts", "a.g").is_empty());
}

#[test]
fn pointers_and_parts_of_types_are_seen_through() {
    let cpp = "class Svc { public: virtual void pay() = 0; };\nclass Card : public Svc { public: void pay() override {} };\nclass Use { std::shared_ptr<Svc> svc; void go() { svc->pay(); Svc* raw = svc.get(); raw->pay(); auto own = std::make_unique<Card>(); own->pay(); } };\n";
    assert_eq!(
        click(&[("a.cpp", cpp)], "a.cpp", "svc->pay"),
        ["Card.pay", "(Svc.pay)"]
    );
    assert_eq!(
        click(&[("a.cpp", cpp)], "a.cpp", "raw->pay"),
        ["Card.pay", "(Svc.pay)"]
    );
    assert_eq!(click(&[("a.cpp", cpp)], "a.cpp", "own->pay"), ["Card.pay"]);
    let cs = [
        ("Svc.cs", "namespace A;\ninterface ISvc { void Pay(); }\n"),
        (
            "Use.cs",
            "namespace A;\npartial class Use { void Go() { _svc.Pay(); Help(); } }\n",
        ),
        (
            "Use.Fields.cs",
            "namespace A;\npartial class Use : Base { private ISvc _svc; void Help() {} }\n",
        ),
        ("Base.cs", "namespace A;\npartial class Base { }\n"),
    ];
    assert_eq!(click(&cs, "Use.cs", "_svc.Pay"), ["(ISvc.Pay)"]);
    assert_eq!(click(&cs, "Use.cs", "Help"), ["Use.Help"]);
}

#[test]
fn typescript_finds_types_in_other_files() {
    let files = [
        ("web/src/svc.ts", "export interface Base { stop(): void }\nexport interface Svc extends Base { pay: (sum: number) => void; x: number }\nexport type Alias = { go(): void }\n"),
        ("web/src/index.ts", "export * from './svc';\n"),
        ("web/src/card.ts", "import type { Svc } from '@/svc';\nexport class Card implements Svc { pay = (sum: number) => {}; stop() {} x = 1 }\n"),
        ("web/src/a/gold.ts", "import { Card } from '../card';\nexport class Gold extends Card { stop() {} }\nclass Far { stop() {} }\n"),
        ("web/src/a/use.tsx", "import type { Svc } from '..';\nimport { Card } from 'src/card';\nclass Use { private svc = inject(Card); constructor(readonly b: Svc) {}\n go() { this.b.pay(1); this.b.stop(); this.svc.stop(); } }\n"),
    ];
    assert_eq!(
        click(&files, "web/src/a/use.tsx", "this.b.pay"),
        ["Card.pay", "(Svc.pay)"]
    );
    assert_eq!(
        click(&files, "web/src/a/use.tsx", "this.b.stop"),
        ["Gold.stop", "Card.stop", "(Base.stop)"]
    );
    assert_eq!(
        click(&files, "web/src/a/use.tsx", "this.svc.stop"),
        ["Gold.stop", "Card.stop"]
    );
    assert_eq!(
        click(&files, "web/src/svc.ts", "stop"),
        ["Gold.stop", "Card.stop"]
    );
}

#[test]
fn go_types_implement_what_they_have_all_methods_of() {
    let files = [
        ("pay/svc.go", "package pay\ntype Closer interface { Close() error }\ntype Svc interface {\n  Closer\n  Pay(sum int) error\n}\n"),
        ("card/card.go", "package card\ntype Card struct{}\nfunc (c *Card) Pay(sum int) error { return nil }\n"),
        ("card/close.go", "package card\nfunc (c *Card) Close() error { return nil }\n"),
        ("card/gold.go", "package card\ntype Gold struct { *Card }\nfunc (g *Gold) Pay(sum int) error { return nil }\ntype Half struct{}\nfunc (h Half) Pay(sum int) error { return nil }\ntype Wide struct{ Card }\nfunc (w Wide) Pay() {}\n"),
        ("use/use.go", "package use\nimport \"shop.com/x/pay\"\nimport \"shop.com/x/card\"\ntype Use struct { svc pay.Svc; own *card.Card }\nfunc (u *Use) Go() { u.svc.Pay(1); u.svc.Close(); u.own.Pay(1) }\n"),
    ];
    assert_eq!(
        click(&files, "use/use.go", "svc.Pay"),
        ["Card.Pay", "Gold.Pay", "(Svc.Pay)"]
    );
    assert_eq!(
        click(&files, "use/use.go", "svc.Close"),
        ["Card.Close", "(Closer.Close)"]
    );
    assert_eq!(click(&files, "use/use.go", "own.Pay"), ["Card.Pay"]);
    assert_eq!(
        click(&files, "pay/svc.go", "  Pay"),
        ["Card.Pay", "Gold.Pay"]
    );
    assert_eq!(click(&files, "pay/svc.go", "type Svc"), ["Card", "Gold"]);
}

#[test]
fn rust_finds_impls_anywhere_in_the_workspace() {
    let files = [
        ("crates/core/src/lib.rs", "mod svc;\npub mod card;\npub use svc::*;\n"),
        ("crates/core/src/svc.rs", "pub trait Named { fn name(&self) -> String { String::new() } }\npub trait Svc: Named { fn pay(&self); }\n"),
        ("crates/core/src/card.rs", "use super::*;\npub struct Card;\nimpl Svc for Card { fn pay(&self) {} }\nimpl Named for Card {}\n"),
        ("crates/core/src/card/more.rs", "use super::Card;\nimpl Card { pub fn only(&self) {} }\n"),
        ("crates/app/src/main.rs", "use shop_core::{card::Card, Svc};\nstruct Fake;\nimpl Svc for Fake { fn pay(&self) {} }\nimpl Svc for Vec<u8> { fn pay(&self) {} }\nimpl shop_core::Named for Fake { fn name(&self) -> String { String::new() } }\nstruct Use<S> where S: Svc { svc: S, card: Card }\nimpl<S: Svc> Use<S> {\n  fn go<T: Svc>(&self, t: &T) { self.svc.pay(); t.name(); self.card.pay(); self.card.only(); self.card.name(); }\n}\n"),
    ];
    let main = "crates/app/src/main.rs";
    assert_eq!(
        click(&files, main, "self.svc.pay"),
        ["Fake.pay", "Vec.pay", "Card.pay", "(Svc.pay)"]
    );
    assert_eq!(click(&files, main, "t.name"), ["Fake.name", "Named.name"]);
    assert_eq!(click(&files, main, "self.card.pay"), ["Card.pay"]);
    assert_eq!(click(&files, main, "self.card.only"), ["Card.only"]);
    assert_eq!(click(&files, main, "self.card.name"), ["Named.name"]);
    assert_eq!(
        click(&files, "crates/core/src/svc.rs", "fn pay"),
        ["Fake.pay", "Vec.pay", "Card.pay"]
    );
    assert_eq!(
        click(&files, "crates/core/src/svc.rs", "trait Svc"),
        ["Fake", "Card"]
    );
    assert_eq!(click(&files, main, "card: Card"), ["Card"]);

    let text = "struct S;\nimpl S { fn f(&self) -> Option<S> { None } }\nfn go(s: &S) { let Some(a) = s.f() else { return }; a.f(); if let Some(b) = a.f() { b.f(); } }\n";
    for place in ["; a.f", "{ b.f"] {
        assert_eq!(click(&[("a.rs", text)], "a.rs", place), ["S.f"], "{place}");
    }
}

#[test]
fn a_type_leads_to_its_declaration_and_from_there_to_what_is_below() {
    let files = [
        ("a/Svc.java", "package a;\npublic interface Svc {}\n"),
        ("b/Svc.java", "package b;\npublic interface Svc {}\n"),
        ("a/Card.java", "package a;\npublic class Card implements Svc {}\n"),
        ("c/Use.java", "package c;\nimport a.Card;\nimport a.Svc;\nclass Use { Svc one; void go(String Card) { new Card(); int x = Card; Missing y; } }\n"),
    ];
    assert_eq!(click(&files, "c/Use.java", "{ Svc"), ["(Svc)"]);
    assert_eq!(click(&files, "c/Use.java", "import a.Svc"), ["(Svc)"]);
    assert_eq!(click(&files, "a/Svc.java", "interface Svc"), ["Card"]);
    assert!(click(&files, "b/Svc.java", "interface Svc").is_empty());
    assert!(click(&files, "c/Use.java", "x = Card").is_empty());
    assert!(click(&files, "c/Use.java", "Missing").is_empty());
}

#[test]
fn what_a_framework_uses_comes_first() {
    let spring = [
        ("a/Svc.java", "package a;\npublic interface Svc { void pay(); }\n"),
        ("a/Alpha.java", "package a;\npublic class Alpha implements Svc { public void pay() {} }\n"),
        ("a/Beta.java", "package a;\n@Service\npublic class Beta implements Svc { public void pay() {} }\n"),
        ("a/Gamma.java", "package a;\n@Service(\"g\") @Primary\npublic class Gamma implements Svc { public void pay() {} }\n"),
    ];
    let all = ["Gamma.pay!", "Beta.pay", "Alpha.pay"];
    assert_eq!(click(&spring, "a/Svc.java", "void pay"), all);
    assert_eq!(
        click(&spring[..3], "a/Svc.java", "void pay"),
        ["Beta.pay!", "Alpha.pay"]
    );
    assert_eq!(click(&spring[..2], "a/Svc.java", "void pay"), ["Alpha.pay"]);

    let two = |svc: &'static str, rest: &'static str| [svc, rest];
    let kinds = [
        ("Config.java", two("interface Svc { void pay(); }", "class Alpha implements Svc { public void pay() {} }\nclass Beta implements Svc { public void pay() {} }\nclass Config { @Bean Svc svc() { return new Beta(); } }")),
        ("a.kt", two("interface Svc {\n  fun pay()\n}", "class Alpha : Svc {\n  override fun pay() {\n  }\n}\n\n@Component\nclass Beta : Svc {\n  override fun pay() {\n  }\n}")),
        ("a.cs", two("interface Svc { void pay(); }", "class Alpha : Svc { void pay() {} }\nclass Beta : Svc { void pay() {} }\nclass P { void M() { services.AddScoped<Svc, Beta>(); services.AddScoped<Else, Alpha>(); } }")),
        ("b.cs", two("interface Svc { void pay(); }", "class Alpha : Svc { void pay() {} }\nclass Beta : Svc { void pay() {} }\nclass P { void M() { services.TryAddSingleton(typeof(Svc), typeof(Beta)); } }")),
        ("a.php", two("<?php\ninterface Svc { function pay(); }", "class Alpha implements Svc { function pay() {} }\nclass Beta implements Svc { function pay() {} }\nclass P { function register() { $this->app->singleton(Svc::class, Beta::class); } }")),
        ("b.php", two("<?php\ninterface Svc { function pay(); }", "class Alpha implements Svc { function pay() {} }\nclass Beta implements Svc { function pay() {} }\nclass P { public $bindings = [Svc::class => Beta::class]; }")),
        ("c.php", two("<?php\ninterface Svc { function pay(); }", "class Alpha implements Svc { function pay() {} }\n#[AsAlias(Svc::class)]\nclass Beta implements Svc { function pay() {} }")),
        ("a.ts", two("abstract class Svc { abstract pay(): void }", "class Alpha extends Svc { pay() {} }\nclass Beta extends Svc { pay() {} }\nconst m = { providers: [{ provide: Svc, useClass: Beta }] };")),
    ];
    for (path, [svc, rest]) in kinds {
        let text = format!("{svc}\n\n{rest}\n");
        let end = text.find("pay").unwrap() + "pay".len();
        let found = click(&[(path, &text)], path, &text[..end]);
        assert_eq!(found, ["Beta.pay!", "Alpha.pay"], "{path}");
    }
}
