//! Public note-only trial. Freeze the reference sentences to test inference
//! independently of automatic reference discovery or sentence segmentation.
use super::*;

const CONTEXT: &str = "Translate only the footnote HTML into English. Use the reference sentences solely to interpret the note. Output only the translated footnote HTML, preserving its tags and attributes. Do not include the references or add facts from them.\nReference sentences:\n";

#[test]
#[ignore = "requires the local Hy GGUF and prints authored public drafts"]
fn benchmark_footnote_context() {
    let cases: &[(&str, &str, &str, &[&str])] = &[
        ("es", "archive", "Las reservas caducan a las diez. La consulta de una caja requiere además una solicitud escrita.", &["La nota al pie explicaba la diferencia entre reservar un asiento y solicitar una caja de archivos."]),
        ("es", "hand", "La segunda mano emplea tinta violeta. La fecha de la corrección se desconoce.", &["La nota del editor indica que la tinta cambia en esa línea, pero no permite saber quién escribió las dos palabras siguientes."]),
        ("fr", "gate", "Pendant les travaux, le portail de la rue reste ouvert aux piétons.", &["Une précision sur le portail figure dans la note qui accompagne le plan."]),
        ("fr", "cargo", "Le registre distingue les outils du matériel livré la veille.", &["Une note précise que la dernière caisse contenait des outils et que les deux autres étaient vides."]),
        ("es", "multiple", "Se pesaron <em>solo dos</em> antes del cierre.", &["El martes llegaron cuatro cajas de herramientas.", "El viernes devolvieron las cajas al almacén."]),
        ("fr", "multiple", "Le second exemplaire est <strong>incomplet</strong>.", &["La bibliothèque possède deux exemplaires du registre.", "Le premier exemplaire est exposé dans le hall."]),
        ("es", "missing", "La puerta se abre a las ocho.", &[]),
        ("fr", "missing", "La feuille a été pliée deux fois.", &[]),
    ];
    let mut model = Session::load(
        &PathBuf::from(std::env::var_os("PAPERCUT_HY_TEST_MODEL").unwrap()),
        true,
    )
    .unwrap();
    for (index, &(lang, case, note, refs)) in cases.iter().enumerate() {
        for candidate in [index % 2 == 1, index % 2 == 0] {
            let doc = parse_html_document(format!("<p>{note}</p>"));
            let block = doc.select_first("p").unwrap();
            let plan = plan_block(block.as_node(), None).unwrap();
            let contextual = candidate && !refs.is_empty();
            model.trial_instruction = contextual.then_some(CONTEXT);
            let input = if contextual {
                format!(
                    "{}\nFootnote HTML:\n{}",
                    refs.join("\n"),
                    plan.model_input()
                )
            } else {
                plan.model_input().to_owned()
            };
            let start = Instant::now();
            let raw = model.generate(lang, &input, || Ok(())).unwrap().unwrap();
            let restored = plan.replace_block(block.as_node(), &raw);
            println!(
                "{lang}/{case} candidate={candidate} ms={} restored={restored:?} raw={raw:?}",
                start.elapsed().as_millis()
            );
        }
    }
}
