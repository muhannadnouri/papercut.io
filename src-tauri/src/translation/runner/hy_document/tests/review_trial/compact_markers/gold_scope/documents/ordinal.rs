//! Counterfactual on one public paragraph: vary only the century suffix.
//! No automatic recognition of ordinals is assumed in this experiment.
use super::*;

const RAISED: &str = "XXI<small><sup>e</sup></small> siècle";

#[test]
#[ignore = "reads the public French eclipse paragraph on stdin; needs local Hy weights"]
fn benchmark_century_ordinal() {
    use std::io::Read;
    let mut html = String::new();
    std::io::stdin().read_to_string(&mut html).unwrap();
    assert_eq!(html.matches(RAISED).count(), 1);
    let model = Session::load(
        &PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
        true,
    )
    .unwrap();
    for (name, input) in [
        ("original", html.clone()),
        (
            "abbreviation",
            html.replace(RAISED, "<abbr>XXI<sup>e</sup></abbr> siècle"),
        ),
    ] {
        let doc = parse_html_document(input);
        let block = doc.select_first("p").unwrap();
        let node = block.as_node();
        let plan = plan_block(node, None).unwrap();
        assert!(plan.keeps_destinations(node));
        let start = Instant::now();
        let draft = model.generate("fr", plan.model_input(), || Ok(())).unwrap();
        let ms = start.elapsed().as_millis();
        let result = draft
            .as_ref()
            .map_err(|_| "generation-limit")
            .and_then(|d| plan.replace_block(node, d));
        println!(
            "ordinal={}",
            serde_json::json!({"arm":name,"ms":ms,"input":plan.model_input(),"draft":draft.ok(),"refusal":result.err(),"reader":node.to_string()})
        );
    }
}

#[test]
fn adjacent_exponents_and_footnotes_remain_protected_beside_a_century() {
    // Both a mathematical variable and a linked note can have the same raised
    // letter as the ordinal. Only the explicit abbreviation is ordinary prose.
    let doc = parse_html_document("<p>Au <abbr>XXI<sup>e</sup></abbr> siècle, x<sup>e</sup> vaut deux. Note<sup><a href='#n'>1</a></sup>.</p>");
    let block = doc.select_first("p").unwrap();
    let node = block.as_node();
    let source = node.to_string();
    let plan = plan_block(node, None).unwrap();
    assert!(plan.model_input().contains("XXIe siècle"));
    for (before, after) in [(">e</sup>", ">th</sup>"), (">1</a>", ">2</a>")] {
        let altered = plan.model_input().replace(before, after);
        assert_eq!(plan.replace_block(node, &altered), Err("reference-label"));
        assert_eq!(node.to_string(), source);
    }
}
