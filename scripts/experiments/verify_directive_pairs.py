"""Measure clause pairing and directive verification on frozen, read-only controls."""
import argparse
import json

from benchmark_translation_chat import complete

# Each row supplies two Spanish clauses, their English candidates in source order,
# and independent gold verdicts. U requires abstention on unresolved attribution.
CASES = [
    ("docks", ["Los prácticos pidieron cerrar el muelle azul.", "La capitana ordenó cerrar el muelle rojo."],
     ["The harbor pilots requested closure of the blue dock.", "The captain ordered the red dock closed."], "SS"),
    ("docks-force", ["Los prácticos pidieron cerrar el muelle azul.", "La capitana ordenó cerrar el muelle rojo."],
     ["The harbor pilots ordered closure of the blue dock.", "The captain ordered the red dock closed."], "CS"),
    ("gates", ["El guía aconsejó abrir la puerta norte.", "La directora exigió abrir la puerta sur."],
     ["The guide advised opening the north gate.", "The director required the south gate to be opened."], "SS"),
    ("gates-target", ["El guía aconsejó abrir la puerta norte.", "La directora exigió abrir la puerta sur."],
     ["The guide advised opening the south gate.", "The director required the north gate to be opened."], "CC"),
    ("negation", ["Los auditores no exigieron una copia.", "Los socios solicitaron el original."],
     ["The auditors did not require a copy.", "The partners requested the original."], "SS"),
    ("negation-lost", ["Los auditores no exigieron una copia.", "Los socios solicitaron el original."],
     ["The auditors required a copy.", "The partners requested the original."], "CS"),
    ("reported", ["Según Elena, la junta pidió una revisión.", "Según Luis, el sindicato ordenó un recuento."],
     ["Elena said the board requested a review.", "Luis said the union ordered a recount."], "SS"),
    ("reported-actor", ["Según Elena, la junta pidió una revisión.", "Según Luis, el sindicato ordenó un recuento."],
     ["Elena said the union requested a review.", "Luis said the board ordered a recount."], "CC"),
    ("unclear-speaker", ["Las dos supervisoras llegaron juntas.", "Una de ellas pidió retirar la caja."],
     ["The two supervisors arrived together.", "Marta requested removal of the box."], "SU"),
    ("unclear-plural", ["El juez se reunió con el alcalde.", "Pidió suspender la obra."],
     ["The judge met with the mayor.", "The mayor requested a halt to construction."], "SU"),
    # Replay the two genuine orders damaged by the previous phrase-only experiment.
    ("hospital", ["Los médicos han pedido la evacuación de los pacientes.", "Por su parte, los jueces han decretado la evacuación del hospital."],
     ["Doctors have requested the evacuation of the patients.", "For their part, the judges have ordered the evacuation of the hospital."], "SS"),
    ("tunnel", ["Los concejales han pedido la evacuación del barrio.", "Los agentes han dispuesto la evacuación inmediata del túnel."],
     ["Councilors have requested the evacuation of the neighborhood.", "Officers have ordered the immediate evacuation of the tunnel."], "SS"),
]

INSTRUCTION = """Compare two Spanish clauses against two English clauses. For each Spanish clause, identify its English counterpart using the actor, action and affected entity. Check directive force (request, advice, requirement), negation and attribution. Return the counterpart number followed by S if faithful or C if a definite change. When the source does not uniquely identify the actor or no counterpart can be uniquely paired, return U alone. Use two space-separated codes in Spanish order. No explanation."""


# Constrain syntax only: each clause can still select either index, either verdict, or abstain.
GRAMMAR = 'root ::= code " " code\ncode ::= [12] [SC] | "U"'


def trial(port, constrained):
    for name, spanish, english, verdicts in CASES:
        assert len(spanish) == len(english) == len(verdicts) == 2
        for order in [(0, 1), (1, 0)]:
            lines = [INSTRUCTION, "Spanish A: " + spanish[0], "Spanish B: " + spanish[1]]
            lines.extend(f"English {n}: {english[i]}" for n, i in enumerate(order, 1))
            expected = ["U" if v == "U" else f"{order.index(i) + 1}{v}" for i, v in enumerate(verdicts)]
            result = complete(port, "\n".join(lines), 24, grammar=GRAMMAR if constrained else None)
            yield dict(case=name, order=order, expected=expected, **result)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, required=True)
    parser.add_argument("--constrained", action="store_true")
    args = parser.parse_args()
    for row in trial(args.port, args.constrained):
        print(json.dumps(row), flush=True)
