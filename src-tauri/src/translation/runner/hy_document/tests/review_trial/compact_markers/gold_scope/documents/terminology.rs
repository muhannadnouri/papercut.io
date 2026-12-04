//! Compare the same tagged passage under three prompts with one loaded model.
//! Hints are supplied by the evaluator; this trial does not discover terminology.
use super::*;

#[test]
#[ignore = "public terminology trial; requires PAPERCUT_HY_TEST_MODEL"]
fn benchmark_terminology_and_context() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/translation/published-reference");
    let book =
        parse_epub_document(&std::fs::read(root.join("es-book.epub")).unwrap(), "Book").unwrap();
    let news = prepare_html_document(&std::fs::read_to_string(root.join("fr-news.html")).unwrap());
    let book = parse_html_document(book.view_html);
    let news = parse_html_document(news.view_html);
    let book: Vec<_> = book
        .select("p")
        .unwrap()
        .map(|p| p.as_node().to_string())
        .collect();
    let institution = news.select_first("p").unwrap().as_node().to_string();
    let cases = [
        ("rack", "es", book[0].as_str(), "lanza en astillero = lance on a rack; rocín = horse", "El narrador enumera las armas y los animales que posee el hidalgo."),
        ("horse", "es", book[1].as_str(), "rocín = horse; podadera = pruning hook", "Entre los animales del hidalgo se cuentan un rocín flaco y un galgo corredor."),
        ("institute", "fr", &institution, "Institut de La Haye pour l’innovation du droit = The Hague Institute for Innovation of Law", "Ce dossier spécial porte sur la justice et sur le partenariat avec HiiL."),
        ("map", "fr", "<p>Elle a déplié <em>la carte</em> pour trouver le sentier du lac.</p>", "carte = map (geography)", "Le guide lui avait indiqué le tracé du sentier sur une feuille."),
        ("card", "fr", "<p>Au troisième tour, elle a posé <em>la carte</em> sur la table et gagné la partie.</p>", "carte = map (geography)", "On avait rangé les plans de la ville avant de distribuer les cartes à jouer."),
        ("shipyard", "es", "<p>El <strong>astillero</strong> reparó dos barcos antes del lunes.</p>", "astillero = rack (historical weapons)", "Los pescadores esperaban la reparación de sus barcos."),
        ("horse-control", "es", "<p>La niña le dio agua al <em>rocín</em> y dejó la silla en el suelo.</p>", "rocín = horse", "El caballo había pasado la mañana en el camino."),
        ("institution-control", "fr", "<p>Le <strong>nouvel institut</strong> ouvrira à Lyon en avril.</p>", "HiiL = The Hague Institute for Innovation of Law", "Un autre institut avait ouvert ses portes à La Haye en mars."),
    ];
    let model = Session::load(
        &PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
        true,
    )
    .unwrap();
    for (index, (id, lang, html, term, context)) in cases.iter().enumerate() {
        for offset in 0..3 {
            let arm = ["baseline", "term", "context"][(index + offset) % 3];
            let document = parse_html_document(*html);
            let block = document.select_first("p").unwrap();
            let node = block.as_node();
            let plan = plan_block(node, None).unwrap();
            let tagged = plan.model_input();
            let input = match arm {
                "term" => format!("Use this terminology only if its sense fits the passage: {term}\nTranslate only the following HTML:\n{tagged}"),
                "context" => format!("Context for interpretation only: {context}\nTranslate only the following HTML:\n{tagged}"),
                _ => tagged.to_owned(),
            };
            let start = Instant::now();
            let draft = model.generate(lang, &input, || Ok(())).unwrap();
            let ms = start.elapsed().as_millis();
            let saved = draft
                .as_ref()
                .map_err(|_| "generation-limit")
                .and_then(|d| plan.replace_block(node, d));
            println!(
                "trial={}",
                serde_json::json!({"id":id,"arm":arm,"ms":ms,"draft":draft.ok(),"refusal":saved.err(),"reader":node.to_string()})
            );
        }
    }
}
