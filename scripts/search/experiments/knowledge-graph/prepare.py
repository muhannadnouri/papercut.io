"""Extend the checked-in public fixture with authored diagnostic documents."""
import json
import sys
from html import escape
from pathlib import Path

DIRECTORY = Path(__file__).parent
DOCUMENTS = [
    ("btree-en", "en", "Index ordering", "B-tree indexes store keys in sorted order. A range scan starts at a lower bound and follows leaf pages until the upper bound."),
    ("btree-es", "es", "Índices ordenados", "Los índices B-tree almacenan claves en orden. Si una consulta pide un intervalo estrecho, puede saltar las claves fuera del intervalo."),
    ("btree-ar", "ar", "الفهرسة المرتبة", "يخزن فهرس B-tree المفاتيح بالترتيب. يستطيع المحرك استعماله لإرجاع الصفوف مرتبة من دون عملية فرز منفصلة."),
    ("btree-duplicate", "es", "Recorrido de hojas", "Los índices B-tree almacenan claves ordenadas. Un recorrido de intervalo comienza en su límite inferior y sigue las páginas hoja hasta el límite superior."),
    ("bank-range", "en", "Payments ledger", "For a banking transaction, the amount range defines which payments a clerk may approve. Ledger entries document authorization."),
    ("isolation-en", "en", "Database isolation", "Transaction isolation controls when database updates become visible. At read committed, a later statement can see a concurrent commit."),
    ("isolation-es", "es", "Lecturas repetidas", "En una transacción con lectura repetible, las consultas ven la misma instantánea aunque otra sesión confirme cambios."),
    ("isolation-social", "es", "Aislamiento y trabajo", "El aislamiento social describe la falta de contacto humano. La división del trabajo puede aumentar la producción, según la autora de este ensayo ficticio."),
    ("labor-en", "en", "Specialization and alienation", "In this fictional essay, Mira Stone argues that the division of labour can cause alienation when workers lose control of their own tasks."),
    ("labor-ar", "ar", "تقسيم العمل", "ترى الكاتبة في هذا النص الخيالي أن تقسيم العمل قد يرفع الإنتاجية إذا أتاح التخصص، ولا يعني بالضرورة اغتراب العمال."),
    ("lab-founder", "en", "Harbor Research Lab", "Harbor Research Lab was founded by Nora Benton. Nora Benton works for Harbor Research Lab."),
    ("lab-location", "en", "Harbor Research Lab location", "Harbor Research Lab is based in Cedar Falls. Nora Benton was born in Cedar Falls."),
    ("lab-denial", "en", "Archives clarification", "No evidence establishes that Harbor Research Lab was founded by Nora Benton. The passage reports a disputed claim."),
    ("lab-conditional", "en", "Possible relocation", "If Harbor Research Lab is based in Cedar Falls, the team will request a new lease. The move has not been confirmed."),
    ("lab-es", "es", "Archivo del laboratorio", "Nora Benton fundó Harbor Research Lab. El laboratorio abrió su primer archivo al público el año siguiente."),
]

QUERIES = [
    {"id": "diag-btree", "query": "How do B-tree indexes help range scans, and what other work can ordered keys avoid?"},
    {"id": "diag-btree-ar", "query": "كيف تستخدم فهارس B-tree ترتيب المفاتيح للتصفية أو لتجنب الفرز؟"},
    {"id": "diag-isolation-es", "query": "Cómo cambia la visibilidad de cambios confirmados entre read committed y lectura repetible"},
    {"id": "diag-labor-mixed", "query": "division of labour تقسيم العمل productivity alienation"},
    {"id": "diag-lab", "query": "Who founded Harbor Research Lab and in which city is the laboratory based?"},
    {"id": "diag-unrelated", "query": "What material makes a violin bow grip the strings and why is it applied?"},
]

public, output = map(Path, sys.argv[1:])
data = json.loads(public.read_text())
for document in data["documents"]:
    if document["domain"] in ("pg", "noaa"):
        document.setdefault("language", "en")
for identifier, language, title, text in DOCUMENTS:
    data["documents"].append({
        "id": identifier, "domain": "authored", "language": language, "source": f"urn:papercut:diagnostic:{identifier}",
        "html": f'<html lang="{language}"><title>{escape(title)}</title><h1>{escape(title)}</h1><p>{escape(text)}</p></html>',
    })
data["queries"].extend(QUERIES)
with output.open("x") as stream:
    json.dump(data, stream, ensure_ascii=False)
