"""
Genera catalogo_off.db (SQLite) con los productos de Argentina de Open Food Facts.

Uso:
    pip install -U duckdb      (version 1.3 o mas nueva)
    python crear_catalogo.py

Necesita food.parquet en la misma carpeta. Se corre UNA vez en una PC con internet;
despues se lleva catalogo_off.db en un pendrive a la PC del almacen.

Datos: Open Food Facts (https://world.openfoodfacts.org), licencia ODbL.
"""
import sqlite3
from datetime import datetime, timezone
from pathlib import Path

import duckdb

PARQUET = "food.parquet"
SALIDA = "catalogo_off.db"

# Nombre del producto: primero el texto en espanol, si no el idioma original
# ('main'), si no cualquier idioma que tenga texto.
CONSULTA = """
SELECT
    code,
    ltrim(code, '0') AS barcode_norm,
    trim(COALESCE(
        list_filter(product_name, lambda x: x.lang = 'es'   AND trim(x.text) <> '')[1].text,
        list_filter(product_name, lambda x: x.lang = 'main' AND trim(x.text) <> '')[1].text,
        list_filter(product_name, lambda x: trim(x.text) <> '')[1].text
    )) AS name,
    NULLIF(trim(split_part(brands, ',', 1)), '') AS brand,
    NULLIF(trim(quantity), '')                   AS quantity,
    NULLIF(trim(categories), '')                 AS categories
FROM read_parquet(?)
WHERE code IS NOT NULL
  AND (list_contains(countries_tags, 'en:argentina') OR code LIKE '779%')
"""


def main() -> None:
    if not Path(PARQUET).exists():
        raise SystemExit(f"No encuentro {PARQUET} en esta carpeta.")

    print("Leyendo y filtrando el parquet (puede tardar un rato)...")
    filas = duckdb.connect().execute(CONSULTA, [PARQUET]).fetchall()

    # Sacar productos sin nombre y codigos repetidos
    vistos, limpias = set(), []
    for code, norm, name, brand, quantity, categories in filas:
        if not name or not norm or code in vistos:
            continue
        vistos.add(code)
        limpias.append((code, norm, name, brand, quantity, categories))

    print(f"{len(filas)} filas leidas, {len(limpias)} productos utiles.")

    if Path(SALIDA).exists():
        Path(SALIDA).unlink()

    db = sqlite3.connect(SALIDA)
    db.executescript(
        """
        CREATE TABLE off_product (
            barcode      TEXT PRIMARY KEY,   -- codigo tal cual viene
            barcode_norm TEXT NOT NULL,      -- sin ceros a la izquierda (para buscar)
            name         TEXT NOT NULL,
            brand        TEXT,
            quantity     TEXT,               -- texto libre: '500 g', '1,5 L'
            categories   TEXT
        );
        CREATE INDEX ix_off_barcode_norm ON off_product(barcode_norm);

        CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
        """
    )
    db.executemany("INSERT INTO off_product VALUES (?,?,?,?,?,?)", limpias)
    db.executemany(
        "INSERT INTO meta VALUES (?,?)",
        [
            ("source", "Open Food Facts - https://world.openfoodfacts.org"),
            ("license", "Open Database License (ODbL)"),
            ("generated_at", datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")),
            ("products", str(len(limpias))),
        ],
    )
    db.commit()
    db.execute("VACUUM")
    db.close()

    print(f"Listo: {SALIDA} ({Path(SALIDA).stat().st_size / 1024 / 1024:.1f} MB)")


if __name__ == "__main__":
    main()