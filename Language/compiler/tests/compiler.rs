use rl_compiler::Program;

fn invalid(source: &str) -> String {
    Program::compile(&[("example.rl", source)])
        .err()
        .expect("invalid RL accepted")
}

#[test]
fn official_constructor_and_function_ids_do_not_need_annotations() {
    let example = include_str!("../../examples/user.rl");
    let compiled = Program::compile(&[("example.rl", example)]).unwrap();
    assert!(compiled.ids().contains("user#d23c81a3"));
    assert!(compiled.ids().contains("getUser#b0f732d5"));
    assert!(compiled.rust().contains("pub enum User {"));
    assert!(compiled.rust().contains("pub struct RlNoUser"));
    assert!(compiled.rust().contains("type Output = super::User;"));
    let manual = example
        .replace("user id:int", "user#d23c81a3\n   id : int")
        .replace("getUser int", "getUser#b0f732d5 int");
    assert_eq!(
        compiled.rust(),
        Program::compile(&[("example.rl", &manual)]).unwrap().rust()
    );
    let updated = example.replace("last_name:string", "last_name:string bio:string");
    assert!(Program::compile(&[("example.rl", &updated)])
        .unwrap()
        .ids()
        .contains("user#39a4e148"));
}

#[test]
fn duplicate_id_reports_both_locations() {
    let msg = invalid("module sample;\na#12345678 = Foo;\nb#12345678 = Bar;");
    assert!(
        msg.contains("RL0021") && msg.contains("example.rl:3:1") && msg.contains("example.rl:2:1"),
        "{msg}"
    );
}

#[test]
fn syntax_and_reference_errors_are_diagnostics() {
    for (src, code) in [
        ("invalid %", "RL0001"),
        ("a id:Vector<int = A;", "RL0002"),
        ("a id: = A;", "RL0003"),
        ("a#abcd = A;", "RL0004"),
        ("a x:Unknown = A;", "RL0011"),
        ("enum E {};", "RL0012"),
        ("a list:Vector<A> = A;", "RL0013"),
        ("a f:B = A; b p:box<A> = B;", "RL0013"),
        ("a f:int f:long = Foo;", "RL0021"),
        ("a x:flags.0?string = A;", "RL0017"),
        ("a flags:# x:flags.32?int = A;", "RL0017"),
        ("a flags:# x:flags.1?int y:flags.1?long = A;", "RL0021"),
        ("module a; import a;", "RL0015"),
        ("module a; import missing;", "RL0015"),
        ("a = A; @since(2) a id:int = A;", "RL0016"),
        ("layer 2; a id:int = A; @since(2) a id:long = A;", "RL0016"),
        ("a = A; ---functions--- f int = Missing;", "RL0011"),
        ("a#00000000 = A;", "RL0021"),
    ] {
        let error = invalid(src);
        assert!(
            error.contains(code) && error.contains("example.rl:"),
            "{src}: {error}"
        );
    }
}

#[test]
fn multiple_functions_can_return_the_same_type() {
    let input = [
        ("people.rl", "module people; user id:int = User;"),
        (
            "client.rl",
            "module client; import people; ---functions--- findUser int = User; me = User;",
        ),
    ];
    let program = Program::compile(&input).unwrap();
    assert_eq!(
        program.rust(),
        Program::compile(&[input[1], input[0]]).unwrap().rust()
    );
    let json: serde_json::Value = serde_json::from_str(&program.schema()).unwrap();
    assert_eq!(
        json["types"]["Request"]["members"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        json["types"]["Response"]["members"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn standalone_entry_and_directory_resolve_identical_protocols() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Protocol/ripple/v1");
    let all = Program::load(&dir).unwrap();
    let root = Program::load(&dir.join("frame.rl")).unwrap();
    assert_eq!(all.rust(), root.rust());
    assert_eq!(all.schema(), root.schema());
    for file in std::fs::read_dir(dir).unwrap() {
        let p = file.unwrap().path();
        if p.extension().is_some_and(|s| s == "rl") {
            Program::load(&p).unwrap();
        }
    }
}

#[test]
fn references_require_explicit_imports() {
    let err = Program::compile(&[
        ("user.rl", "module user; user id:int = User;"),
        (
            "lookup.rl",
            "module lookup; ---functions--- find int = User;",
        ),
    ])
    .err()
    .unwrap();
    assert!(
        err.contains("import user") && err.contains("lookup.rl:1:"),
        "{err}"
    );
}

#[test]
fn incomplete_source_never_panics() {
    let example = include_str!("../../examples/user.rl");
    for length in 0..example.len() {
        let _ = Program::compile(&[("truncated.rl", &example[..length])]);
    }
}
