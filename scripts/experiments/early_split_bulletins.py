"""Emit matching plain and emphasized paragraphs for the Hy output-budget benchmark."""

import argparse


def bulletin(language: str, marked: bool) -> str:
    if language == "es":
        days = ["lunes", "martes", "miércoles", "jueves", "viernes"]
        items = ["libros", "cuadernos", "mapas", "dibujos", "folletos"]
        sentence = "El {day} entregaron {count} {item} en la sala de lectura."
    else:
        days = ["lundi", "mardi", "mercredi", "jeudi", "vendredi"]
        items = ["livres", "cahiers", "plans", "dessins", "brochures"]
        sentence = "Le {day}, la bibliothèque a reçu {count} {item} pour la salle de lecture."

    rows = []
    for index in range(40):
        day, item = days[index % len(days)], items[index // 8]
        if marked:
            day, item = f"<em>{day}</em>", f"<strong>{item}</strong>"
        rows.append(sentence.format(day=day, count=index + 1, item=item))
    return "<p>" + " ".join(rows) + "</p>"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("language", choices=["es", "fr"])
    parser.add_argument("--weekday-control", action="store_true",
                        help="Include the intermediate density with only weekdays emphasized.")
    args = parser.parse_args()
    print(bulletin(args.language, False))
    marked = bulletin(args.language, True)
    if args.weekday_control:
        print(marked.replace("<strong>", "").replace("</strong>", ""))
    print(marked)
