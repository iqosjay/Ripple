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
        ("a x:true = A;", "RL0017"),
        ("a flags:# x:flags.32?true = A;", "RL0017"),
        ("a flags:# x:flags.0?true y:flags.0?Bool = A;", "RL0021"),
        ("a x:Vector<varuint> = A;", "RL0011"),
        ("a x:box<varulong> = A;", "RL0011"),
        ("a flags:# x:flags.0?box<true> = A;", "RL0011"),
        ("layer 3; @recode(3) a n:varuint = A;", "RL0016"),
        (
            "layer 3; a n:uint = A; @since(3) a n:varuint s:int = A;",
            "RL0016",
        ),
        (
            "layer 3; a n:uint = A; @recode(3) a n:varulong = A;",
            "RL0016",
        ),
        (
            "layer 3; a n:uint = A; @recode(3) a n:varuint s:int = A;",
            "RL0016",
        ),
        (
            "layer 3; a flags:# p:flags.0?Bool = A; @recode(3) a flags:# p:flags.0?true = A;",
            "RL0016",
        ),
        (
            "layer 3; a flags:# n:flags.2?uint = A; @recode(3) a flags:# n:flags.1?varuint = A;",
            "RL0016",
        ),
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
fn compact_layouts_retain_value_types_and_distinct_wire_metadata() {
    let source = "layer 3;
        receiptSummary recipients:uint delivered:uint read:uint = ReceiptSummary;
        @recode(3) receiptSummary recipients:varuint delivered:varuint read:varuint = ReceiptSummary;
        sample flags:# on:flags.31?true off:flags.0?Bool count:flags.1?varulong = Sample;
        item.count varuint = Item; item.name string = Item;";
    let program = Program::compile(&[("compact.rl", source)]).unwrap();
    let ids = program.ids();
    assert!(ids.contains("receiptSummary#1992c8b5"));
    assert!(ids.contains("receiptSummary#87ad964e"));
    let rust = program.rust();
    assert!(rust.contains("pub r#on: bool,"));
    assert!(rust.contains("pub r#off: Option<bool>,"));
    assert!(rust.contains("pub r#count: Option<u64>,"));
    assert!(rust.contains("w.varulong(*v)"));
    assert!(rust.contains("w.varuint(*v)"));
    assert!(rust.contains("Self::Count(r.varuint()?)"));
    let schema: serde_json::Value = serde_json::from_str(&program.schema()).unwrap();
    let layouts = &schema["types"]["ReceiptSummary"]["layouts"];
    assert_eq!(layouts[0]["members"][1]["encoding"], "standard");
    assert_eq!(layouts[1]["members"][1]["encoding"], "varuint");
    assert_eq!(layouts[1]["members"][1]["type"], "u32");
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
fn layers_freeze_the_typed_contract_including_wire_equivalent_fields() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Protocol/ripple/v1");
    let schema = Program::load(&dir).unwrap().schema();
    let mut model: serde_json::Value = serde_json::from_str(&schema).unwrap();
    assert_eq!(model["layer"], 2);
    // Keep the published Layer 2 checksum independent of additive transfer methods.
    let constructors = model["constructors"].as_array_mut().unwrap();
    assert_eq!(constructors.len(), 216);
    let additions = [
        "securityDevice",
        "historyTicket",
        "securityCenterData",
        "historyGrant",
        "securityCenter",
        "requestHistory",
        "reviewHistory",
        "historyBatch",
        "submitHistory",
        "historyGrants",
        "securityCenterResponse",
        "requestHistoryResponse",
        "reviewHistoryResponse",
        "historyBatchResponse",
        "submitHistoryResponse",
        "historyGrantsResponse",
    ];
    for name in additions {
        let index = constructors.iter().position(|c| c["name"] == name).unwrap();
        assert_eq!(constructors.remove(index)["since"], 2);
    }
    let types = model["types"].as_object_mut().unwrap();
    for name in [
        "SecurityDevice",
        "HistoryTicket",
        "SecurityCenter",
        "HistoryGrant",
    ] {
        assert!(types.remove(name).is_some());
    }
    for method in [
        "SecurityCenter",
        "RequestHistory",
        "ReviewHistory",
        "HistoryBatch",
        "SubmitHistory",
        "HistoryGrants",
    ] {
        for kind in ["Request", "Response"] {
            let name = format!("{method}{kind}");
            assert!(types.remove(&name).is_some());
            types.get_mut(kind).unwrap()["members"]
                .as_array_mut()
                .unwrap()
                .retain(|member| member["type"] != name.as_str());
        }
    }
    assert_eq!(crc32fast::hash(format!("{model}\n").as_bytes()), 0x5b3094a3);
    // Adding a login slot must leave all published Layer 2 layouts intact.
    let web = model["types"]["Platform"]["members"]
        .as_array_mut()
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(web["name"], "web");
    assert_eq!(web["tag"], 6);
    assert_eq!(crc32fast::hash(format!("{model}\n").as_bytes()), 0xd2c3f1e3);
    // Project away exactly the new feature. Even a wire-equivalent type change in
    // any published member must still fail the original Layer 1 checksum.
    model["layer"] = 1.into();
    let constructors = model["constructors"].as_array_mut().unwrap();
    constructors.retain(|c| c["since"] == 1);
    assert_eq!(constructors.len(), 197);
    let modules = model["modules"].as_array_mut().unwrap();
    modules.retain(|m| m["name"] != "activity");
    for module in modules {
        module["imports"]
            .as_array_mut()
            .unwrap()
            .retain(|i| i != "activity");
    }
    let types = &mut model["types"];
    for name in [
        "SetChatActionRequest",
        "SetChatActionResponse",
        "ChatAction",
        "RlEventChatAction",
    ] {
        assert!(types.as_object_mut().unwrap().remove(name).is_some());
    }
    for name in ["Request", "Response", "Event"] {
        types[name]["members"]
            .as_array_mut()
            .unwrap()
            .retain(|m| m["name"] != "set_chat_action" && m["name"] != "chat_action");
    }
    assert_eq!(crc32fast::hash(format!("{model}\n").as_bytes()), 0x54a8b21c);
    let bytes = Program::compile(&[("sample.rl", "sample note:bytes = Sample;")]).unwrap();
    let text = Program::compile(&[("sample.rl", "sample note:string = Sample;")]).unwrap();
    assert_eq!(bytes.ids(), "sample#f2c105af  layer 1\n");
    assert_eq!(bytes.ids(), text.ids());
    assert_ne!(bytes.schema(), text.schema());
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
    for example in [
        include_str!("../../examples/user.rl"),
        "layer 3; @since(2) x flags:# @since(3) y:flags.1?Vector<box<string>> = X;",
    ] {
        for length in 0..example.len() {
            let _ = Program::compile(&[("truncated.rl", &example[..length])]);
        }
    }
}

fn equivalent(short: &str, full: &str) -> Program {
    let compile = |source: &str| Program::compile(&[("example.rl", source)]).unwrap();
    let actual = compile(short);
    let expected = compile(full);
    assert_eq!(actual.ids(), expected.ids());
    assert_eq!(actual.schema(), expected.schema());
    assert_eq!(actual.rust(), expected.rust());
    actual
}

#[test]
fn profile_badge_preserves_the_layer_one_contract() {
    let program = equivalent(
        "layer 2;
         fileInfo = FileInfo;
         user flags:# user_id:int nickname:string avatar_file_id:bytes revision:long
           avatar:flags.0?FileInfo bio:string gender:string @since(2) badge:flags.1?string = User;
         updateProfileResponse flags:# profile:flags.0?User = UpdateProfileResponse;
         ---functions---
         updateProfile flags:# operation_id:bytes nickname:flags.0?string
           avatar_file_id:flags.1?bytes bio:flags.2?string gender:flags.3?string = UpdateProfileResponse;",
        "layer 2;
         fileInfo = FileInfo;
         user flags:# user_id:int nickname:string avatar_file_id:bytes revision:long
           avatar:flags.0?FileInfo bio:string gender:string = User;
         @since(2) user flags:# user_id:int nickname:string avatar_file_id:bytes revision:long
           avatar:flags.0?FileInfo bio:string gender:string badge:flags.1?string = User;
         updateProfileResponse flags:# profile:flags.0?User = UpdateProfileResponse;
         ---functions---
         updateProfile flags:# operation_id:bytes nickname:flags.0?string
           avatar_file_id:flags.1?bytes bio:flags.2?string gender:flags.3?string = UpdateProfileResponse;",
    );
    assert!(program
        .ids()
        .contains("user#fd531b53  layer 1\nuser#dd965b2e  layer 2\n"));
    assert!(program.ids().contains("updateProfile#2130ed9e  layer 1\n"));
    let model: serde_json::Value = serde_json::from_str(&program.schema()).unwrap();
    let user = &model["types"]["User"]["layouts"];
    assert_eq!(user[0]["fields"], 7);
    assert_eq!(user[0]["members"][2]["type"], "bytes");
    assert_eq!(user[0]["members"][6]["name"], "gender");
    assert_eq!(user[0]["members"][6]["optional"], false);
    assert_eq!(user[1]["members"][7]["tag"], 1);
    let patch = &model["types"]["UpdateProfileRequest"]["members"][4];
    assert_eq!(patch["name"], "gender");
    assert_eq!(patch["optional"], true);
    assert_eq!(patch["tag"], 3);
}

#[test]
fn flags_header_appears_with_the_first_visible_flagged_field() {
    let program = equivalent(
        "layer 6;
         user flags:# id:long first_name:string last_name:string
            @since(2) username:flags.0?string
            @since(6) avatar:flags.1?string = User;",
        "layer 6;
         user id:long first_name:string last_name:string = User;
         @since(2) user flags:# id:long first_name:string last_name:string username:flags.0?string = User;
         @since(6) user flags:# id:long first_name:string last_name:string
            username:flags.0?string avatar:flags.1?string = User;",
    );
    assert_eq!(
        program.ids(),
        "user#fbb535b6  layer 1\nuser#efc3ab90  layer 2\nuser#d1f2dcf5  layer 6\n"
    );
}

#[test]
fn field_syntax_composes_with_recode_and_later_complete_layouts() {
    let program = equivalent(
        "layer 4;
         counted flags:# count:uint @since(2) note:flags.0?string = Counted;
         @recode(3) counted flags:# count:varuint note:flags.0?string = Counted;
         @since(4) counted flags:# count:varuint note:flags.0?string extra:bytes = Counted;",
        "layer 4;
         counted count:uint = Counted;
         @since(2) counted flags:# count:uint note:flags.0?string = Counted;
         @recode(3) counted flags:# count:varuint note:flags.0?string = Counted;
         @since(4) counted flags:# count:varuint note:flags.0?string extra:bytes = Counted;",
    );
    assert!(program.ids().starts_with(
        "counted#1df909ee  layer 1\ncounted#2de96894  layer 2\ncounted#f38f4438  layer 3\n"
    ));
}

#[test]
fn empty_prefixes_unions_and_rpcs_share_the_normal_codegen_path() {
    let program = equivalent(
        "layer 5;
         enum State { idle = 0 ready = 1 };
         child @since(1) id:long @since(2) data:Vector<box<bytes>> = Child;
         item.empty = Item;
         @since(2) item.detail flags:# @since(3) seen:flags.31?true
           @since(3) children:Vector<box<Child>> @since(4) state:State = Item;
         ---functions---
         @since(2) getItem flags:# @since(2) id:long
           @since(3) // Only the next field is affected.
           enabled:flags.0?Bool @since(3) limit:flags.2?varuint
           @since(5) parent:flags.3?box<Item> = Item;",
        "layer 5;
         enum State { idle = 0 ready = 1 };
         child id:long = Child;
         @since(2) child id:long data:Vector<box<bytes>> = Child;
         item.empty = Item;
         @since(2) item.detail = Item;
         @since(3) item.detail flags:# seen:flags.31?true children:Vector<box<Child>> = Item;
         @since(4) item.detail flags:# seen:flags.31?true children:Vector<box<Child>> state:State = Item;
         ---functions---
         @since(2) getItem id:long = Item;
         @since(3) getItem flags:# id:long enabled:flags.0?Bool limit:flags.2?varuint = Item;
         @since(5) getItem flags:# id:long enabled:flags.0?Bool limit:flags.2?varuint parent:flags.3?box<Item> = Item;",
    );
    let model: serde_json::Value = serde_json::from_str(&program.schema()).unwrap();
    let types = &model["types"];
    assert_eq!(
        types["Child"]["layouts"][1]["signature"],
        "child id:long data:Vector string = Child"
    );
    assert_eq!(types["RlItemDetail"]["layouts"][0]["fields"], 0);
    assert_eq!(types["RlItemDetail"]["members"][0]["tag"], 31);
    assert_eq!(
        types["GetItemRequest"]["layouts"].as_array().unwrap().len(),
        3
    );
    assert_eq!(types["Request"]["members"].as_array().unwrap().len(), 1);
    assert_eq!(
        types["Request"]["members"][0]["tag"],
        types["GetItemRequest"]["layouts"][2]["id"]
    );
    assert!(program
        .rust()
        .contains("Request::GetItem(_) => Method::GetItem"));
}

#[test]
fn layer_resolution_waits_for_all_modules_and_keeps_source_order() {
    let root = (
        "app.rl",
        "module app; import shared;
        before = Before;
        root flags:# @since(2147483647) child:flags.0?Child = Root;
        after = After;",
    );
    let shared = (
        "shared.rl",
        "module shared; layer 2147483647; @since(2147483647) child = Child;",
    );
    let a = Program::compile(&[root, shared]).unwrap();
    let b = Program::compile(&[shared, root]).unwrap();
    assert_eq!(a.ids(), b.ids());
    assert_eq!(a.schema(), b.schema());
    assert_eq!(a.rust(), b.rust());
    let ids = a.ids();
    let names: Vec<_> = ids.lines().map(|l| l.split_once('#').unwrap().0).collect();
    assert_eq!(names, ["before", "root", "root", "after", "child"]);
    assert!(ids.contains("layer 2147483647"));
}

#[test]
fn invalid_field_annotations_fail_at_the_source() {
    for (body, code) in [
        ("x @since(0) a:int = X;", "RL0016"),
        ("x @since(4) a:int = X;", "RL0016"),
        ("x @since(2147483648) a:int = X;", "RL0016"),
        ("@since(2) x @since(1) a:int = X;", "RL0016"),
        ("x @since(3) a:int @since(2) b:int = X;", "RL0016"),
        ("x @since(2) a:int b:int = X;", "RL0016"),
        ("x @since(2) @since(2) a:int = X;", "RL0016"),
        ("x @recode(2) a:int = X;", "RL0016"),
        ("x @since(2) flags:# a:flags.0?int = X;", "RL0017"),
        ("x @since(2) a:flags.0?int = X;", "RL0017"),
        ("x flags:# @since(2) a:int = X;", "RL0017"),
        (
            "x flags:# a:flags.31?true @since(2) b:flags.31?Bool = X;",
            "RL0021",
        ),
        ("x @since(2) int = X;", "RL0016"),
        ("x int @since(2) a:int = X;", "RL0016"),
        ("x @since(1) a:int int = X;", "RL0016"),
        ("x#12345678 @since(2) a:int = X;", "RL0016"),
        (
            "x n:uint = X; @recode(2) x @since(2) n:varuint = X;",
            "RL0016",
        ),
        ("x = @since(2) X;", "RL0016"),
        ("enum State { @since(2) idle = 0 };", "RL0016"),
        (
            "x n:uint @since(2) s:int = X; @recode(3) x n:varuint = X;",
            "RL0016",
        ),
        (
            "x id:int @since(2) a:int = X; @since(3) x id:int b:int = X;",
            "RL0016",
        ),
        ("x id:int @since(2) id:int = X;", "RL0021"),
    ] {
        let error = invalid(&format!("layer 3;\n{body}"));
        assert!(
            error.contains(code) && error.contains("example.rl:2:"),
            "{body}: {error}"
        );
    }
    assert!(invalid("x @since(2) n:int = X;").contains("RL0016"));
}

#[test]
fn overlapping_source_intervals_are_rejected_before_sorting_layouts() {
    let error = invalid(
        "layer 3;\nx id:int\n  @since(3) a:int @since(3) b:int = X;\n@since(2) x id:int a:int = X;",
    );
    for detail in [
        "RL0016",
        "example.rl:2:1",
        "example.rl:3:3",
        "example.rl:4:11",
        "field 'a'",
    ] {
        assert!(error.contains(detail), "{error}");
    }
    for source in [
        "layer 3; @since(2) x id:int a:int = X; x id:int @since(3) a:int @since(3) b:int = X;",
        "layer 3; x id:int @since(2) a:int = X; @since(2) x id:int a:int b:int = X;",
        "layer 3; x id:int @since(3) a:int = X; @recode(2) x id:int = X;",
    ] {
        assert!(invalid(source).contains("overlaps"));
    }
}

#[test]
fn generated_ids_are_checked_even_for_intermediate_layouts() {
    let error = invalid("layer 3;\nother#2de96894 = Other;\ncounted flags:# count:uint\n  @since(2) note:flags.0?string @since(3) n:int = Counted;");
    for detail in [
        "RL0021",
        "example.rl:2:1",
        "example.rl:4:3",
        "2de96894",
        "layer 2",
    ] {
        assert!(error.contains(detail), "{error}");
    }
    let base = invalid("layer 2; other#1df909ee = Other; counted flags:# count:uint @since(2) note:flags.0?string = Counted;");
    assert!(base.contains("RL0021"));
}

#[test]
fn required_object_defaults_are_rejected_in_both_syntaxes() {
    for tail in [
        "root @since(2) value:Item = Root;",
        "root = Root; @since(2) root value:Item = Root;",
        "root @since(2) value:box<Item> = Root;",
        "root @since(2) value:Plain = Root;",
        "---functions--- fetch @since(2) value:Item = Plain;",
    ] {
        let error = invalid(&format!(
            "layer 3; z = Item; @since(3) a = Item; plain = Plain; {tail}"
        ));
        assert!(
            error.contains("RL0016") && error.contains("must be optional"),
            "{error}"
        );
    }
    let source = "layer 3; z = Item; @since(3) a = Item;
        root flags:# first:Item @since(2) value:flags.0?box<Item>
        @since(2) others:Vector<Item> = Root;";
    Program::compile(&[("example.rl", source)]).unwrap();
}

#[test]
fn all_active_branches_and_rpc_results_must_be_reachable() {
    for (source, path) in [
        (
            "root child:Middle @since(3) title:string = Root; middle child:Late = Middle;",
            "Root -> Middle -> Late",
        ),
        (
            "root flags:# payload:flags.0?Vector<box<Late>> = Root;",
            "Root -> Late",
        ),
        (
            "root payload:Item = Root; item.empty = Item; item.other Late = Item;",
            "Root -> Item -> Late",
        ),
        (
            "root payload:Item = Root; item.empty = Item; item.some value:Late = Item;",
            "Root -> Item -> RlItemSome -> Late",
        ),
        (
            "root payload:Item = Root; @since(2) item.empty = Item; @since(3) item.some = Item;",
            "Root -> Item",
        ),
        ("---functions--- fetch = Late;", "fetch -> Late"),
        (
            "now = Now; ---functions--- fetch input:Late = Now;",
            "fetch -> FetchRequest -> Late",
        ),
        (
            "now = Now; fault Late; ---functions--- fetch @since(2) n:int = Now;",
            "fetch -> fault -> Late",
        ),
        (
            "now = Now; ---functions--- fetch = Now; later = Late;",
            "later -> Late",
        ),
        (
            "packet item:Request = Packet; ---functions--- @since(2) fetch = Late;",
            "Packet -> Request",
        ),
        (
            "packet item:Response = Packet; ---functions--- @since(2) fetch = Late;",
            "Packet -> Response",
        ),
    ] {
        let error = invalid(&format!(
            "layer 3; @since(2) late id:int @since(3) title:string = Late;\n{source}"
        ));
        assert!(
            error.contains("RL0016") && error.contains("layer 1") && error.contains(path),
            "{error}"
        );
    }
    let fully_explicit = invalid("layer 2; @since(2) late = Late; ---functions--- fetch = Late;");
    assert!(fully_explicit.contains("fetch -> Late"));
    let middle_layer = invalid(
        "layer 3; root flags:# @since(2) value:flags.0?Late = Root; @since(3) late = Late;",
    );
    assert!(middle_layer.contains("layer 2") && middle_layer.contains("Root -> Late"));
}

#[test]
fn future_branches_are_ignored_until_their_own_change_point() {
    let valid = "layer 3;
        packet.input Request = Packet; packet.output Response = Packet;
        item.empty = Item; @since(2) item.some value:Late = Item;
        @since(2) late id:int @since(3) label:string = Late;
        ---functions---
        first = Item;
        @since(2) later = Late;
        @since(3) another = Late;";
    Program::compile(&[("example.rl", valid)]).unwrap();
    let all_delayed = "layer 2; @since(2) late = Late; fault LateError;
        @since(2) lateError = LateError; ---functions--- @since(2) later = Late;";
    Program::compile(&[("example.rl", all_delayed)]).unwrap();
}

#[test]
fn availability_is_checked_across_imports_even_for_unannotated_callers() {
    let error = Program::compile(&[
        (
            "client.rl",
            "module client; import shared; ---functions--- fetch = Middle;",
        ),
        (
            "shared.rl",
            "module shared; layer 2; middle child:Late = Middle; @since(2) late = Late;",
        ),
    ])
    .err()
    .unwrap();
    assert!(
        error.contains("fetch -> Middle -> Late") && error.contains("shared.rl:"),
        "{error}"
    );
}
