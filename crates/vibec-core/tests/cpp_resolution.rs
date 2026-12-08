use vibec_core::{cpp, model::Graph};

fn graph(source: &str) -> Graph {
    cpp::link(".", vec!["main.cpp".into()], vec![cpp::parse_file("main.cpp", source).unwrap()])
}

fn targets(graph: &Graph, caller: &str) -> Vec<String> {
    let id = &graph.functions.iter().find(|f| f.qual == caller).unwrap().id;
    let mut result: Vec<_> = graph.edges.iter().filter(|e| &e.from == id)
        .map(|e| graph.functions.iter().find(|f| f.id == e.to).unwrap().qual.clone()).collect();
    result.sort();
    result
}

#[test]
fn qualified_and_member_calls_do_not_fall_back_to_free_functions() {
    for call in ["json::parse()", "nlohmann::json::parse()", "obj.parse()", "ptr->parse()", "Type::parse()", "this->parse()"] {
        let source = format!("void parse() {{}} struct Runner {{ void run() {{ {call}; }} }};");
        let graph = graph(&source);
        assert!(targets(&graph, "Runner::run").is_empty(), "错误调用边：{call}");
    }
}

#[test]
fn explicit_project_namespace_and_typed_methods_keep_edges() {
    let graph = graph(r#"
        namespace app { void parse() {} }
        struct Parser { void parse() {} };
        void run(Parser obj, Parser* ptr) {
            app::parse(); Parser::parse(); obj.parse(); ptr->parse();
        }
    "#);
    assert_eq!(targets(&graph, "run"), ["Parser::parse", "app::parse"]);
}

#[test]
fn qualified_names_do_not_match_unrelated_namespace_suffixes_or_classes() {
    let graph = graph(r#"
        namespace other { namespace app { void parse() {} } }
        struct Parser { void parse() {} };
        void run(external::Parser obj) { app::parse(); external::Parser::parse(); obj.parse(); }
    "#);
    assert!(targets(&graph, "run").is_empty());
}

#[test]
fn using_namespace_does_not_guess_between_namespaced_functions() {
    let graph = graph(r#"
        namespace app { void parse() {} }
        using namespace app;
        struct Runner { void run() { parse(); } };
        void run() { parse(); }
    "#);
    assert!(targets(&graph, "run").is_empty());
    assert!(targets(&graph, "Runner::run").is_empty());
}

#[test]
fn namespaced_class_methods_keep_their_full_scope() {
    let graph = graph(r#"
        namespace app {
            struct Parser { void parse() {} void run() { this->parse(); } };
        }
        void run(app::Parser obj) { app::Parser::parse(); obj.parse(); }
    "#);
    assert_eq!(targets(&graph, "run"), ["app::Parser::parse"]);
    assert_eq!(targets(&graph, "app::Parser::run"), ["app::Parser::parse"]);
}

#[test]
fn global_and_chained_member_calls_resolve_by_declared_type_only() {
    let graph = graph(r#"
        void parse() {}
        struct Inner { void parse() {} };
        struct Outer { Inner inner; };
        Inner g_inner;
        void run(Outer outer, Unknown ext) {
            g_inner.parse();
            outer.inner.parse();
            ext.inner.parse();
        }
        namespace app {
            void parse() {}
            void test_global() { ::parse(); }
        }
    "#);
    assert_eq!(targets(&graph, "run"), ["Inner::parse"]);
    assert_eq!(targets(&graph, "app::test_global"), ["parse"]);
}
