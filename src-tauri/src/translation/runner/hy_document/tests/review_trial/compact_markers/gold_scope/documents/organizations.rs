//! Offline identity lookup trial. A shared host or an unrelated anchor in the
//! same sentence is insufficient evidence to rename an organization.
use super::*;

const EUROPE: &str = "https://www.coe.int/en/web/portal/home";
const EUROPEAN: &str = "https://www.consilium.europa.eu/en/european-council/";
const IMO: &str = "https://www.imo.org/en/about/pages/default.aspx";
const IOM: &str = "https://iom.int/";

#[test]
#[ignore = "loads local Hy weights and prints public benchmark passages"]
fn benchmark_verified_organizations() {
    let catalog = [
        (
            EUROPE,
            "Consejo de Europa",
            "Conseil de l’Europe",
            "Council of Europe",
        ),
        (
            EUROPEAN,
            "Consejo Europeo",
            "Conseil européen",
            "European Council",
        ),
        (
            IMO,
            "Organización Marítima Internacional",
            "Organisation maritime internationale",
            "International Maritime Organization",
        ),
        (
            IOM,
            "Organización Internacional para las Migraciones",
            "Organisation internationale pour les migrations",
            "International Organization for Migration",
        ),
    ];
    let cases = [
        ("es-pair", format!("La editora citó al <a href='{EUROPE}'>Consejo de Europa</a>, pero atribuyó la segunda nota al <a href='{EUROPEAN}'>Consejo Europeo</a>."), 2),
        ("fr-pair", format!("La première fiche concerne le <a href='{EUROPEAN}'>Conseil européen</a> et la seconde le <a href='{EUROPE}'>Conseil de l’Europe</a>."), 2),
        ("es-maritime", format!("El índice menciona a la <a href='{IMO}'><em>Organización Marítima Internacional</em></a> en la página tres, no en la trece."), 1),
        ("fr-migration", format!("Le traducteur a rétabli le nom de l’<a href='{IOM}'><strong>Organisation internationale pour les migrations</strong></a> sans modifier la date."), 1),
        ("es-missing", "El pie de foto menciona al Consejo Europeo dos veces y al Consejo de Europa una sola vez.".into(), 0),
        ("fr-missing", "Le Conseil de l’Europe figure dans le titre, mais le Conseil européen ne figure que dans la note.".into(), 0),
        ("es-mismatch", format!("La revisora subrayó <a href='{IOM}'>Organización Marítima Internacional</a> porque el enlace apuntaba a otra institución."), 0),
        ("fr-mismatch", format!("Le correcteur a entouré <a href='{EUROPEAN}'>Conseil de l’Europe</a> car le lien menait à une autre institution."), 0),
        ("es-nearby", format!("La ficha del Consejo de Europa remite, al final, a <a href='{EUROPEAN}'>otra página</a>."), 0),
        ("fr-nearby", format!("Le guide cite l’Organisation maritime internationale avant de proposer <a href='{IOM}'>une autre adresse</a>."), 0),
    ];
    let model = Session::load(
        &PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
        true,
    )
    .unwrap();
    for (index, (id, passage, expected)) in cases.into_iter().enumerate() {
        let lang = &id[..2];
        for candidate in [index % 2 != 0, index % 2 == 0] {
            let doc = parse_html_document(format!("<p>{passage}</p>"));
            let block = doc.select_first("p").unwrap();
            let node = block.as_node();
            let plan = plan_block(node, None).unwrap();
            let mut terms = Vec::new();
            for anchor in node.select("a[href]").unwrap() {
                for (url, es, fr, english) in catalog {
                    let label = if lang == "es" { es } else { fr };
                    if anchor.attributes.borrow().get("href") == Some(url)
                        && anchor.text_contents() == label
                    {
                        terms.push(format!("{label} = {english}"));
                    }
                }
            }
            assert_eq!(terms.len(), expected, "{id}");
            let tagged = plan.model_input();
            let input = if candidate && !terms.is_empty() {
                format!("Use the verified English name for each matching linked organization: {}\nTranslate only the following HTML:\n{tagged}",terms.join("; "))
            } else {
                tagged.to_owned()
            };
            let start = Instant::now();
            let draft = model.generate(lang, &input, || Ok(())).unwrap();
            let ms = start.elapsed().as_millis();
            let saved = draft
                .as_ref()
                .map_err(|_| "generation-limit")
                .and_then(|d| plan.replace_block(node, d));
            println!(
                "org={}",
                serde_json::json!({"id":id,"candidate":candidate,"matches":expected,"source":passage,"ms":ms,"refusal":saved.err(),"reader":node.to_string(),"draft":draft.ok()})
            );
        }
    }
}
