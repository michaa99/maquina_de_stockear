"""
Descarga la foto del frente de cada producto de catalogo_off.db desde Open Food Facts.

Orden de uso:
    1. python crear_catalogo.py                 (genera catalogo_off.db)
    2. python descargar_imagenes.py 20          (PRUEBA: solo 20 imagenes)
    3. python descargar_imagenes.py             (todas; se puede cortar con Ctrl+C
                                                 y volver a correr: sigue donde quedo)

Deja las fotos en la carpeta imagenes/<codigo sin ceros iniciales>.jpg
(el mismo valor que la columna barcode_norm del catalogo) y marca en
catalogo_off.db la columna has_image.

Imagenes: Open Food Facts, licencia CC BY-SA. Hay que mostrar la atribucion en la app.
"""
import os
import sqlite3
import sys
import time
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import duckdb

PARQUET = "food.parquet"
CATALOGO = "catalogo_off.db"
CARPETA = Path("imagenes")
SIN_IMAGEN = CARPETA / "_sin_imagen.txt"   # codigos para los que no hay foto (no se reintentan)

TAMANO = 200      # 100, 200 o 400 (px del lado mayor). 200 alcanza para miniaturas.
HILOS = 2         # el servidor de OFF pide no abusar: pocas descargas a la vez
PAUSA = 0.2       # segundos de espera entre pedidos de cada hilo
BASE = os.environ.get("OFF_IMAGES_BASE", "https://images.openfoodfacts.org/images/products")
USER_AGENT = "AppStockAlmacen/0.1 (uso interno, catalogo offline)"

CONSULTA = """
SELECT code,
       list_filter(images, lambda i: i."key" LIKE 'front%' AND i.rev IS NOT NULL) AS frentes
FROM read_parquet(?)
WHERE code IS NOT NULL
  AND (list_contains(countries_tags, 'en:argentina') OR code LIKE '779%')
"""


def carpeta_producto(code: str) -> str:
    """Carpeta de OFF segun el codigo: 779/007/050/7358 (codigos de 9+ digitos se completan a 13)."""
    if len(code) <= 8:
        return code
    c = code.zfill(13)
    return f"{c[0:3]}/{c[3:6]}/{c[6:9]}/{c[9:]}"


def elegir_frente(frentes):
    """Prefiere front_es, despues 'front', despues cualquier otro idioma."""
    if not frentes:
        return None
    por_clave = {f["key"]: f for f in frentes}
    for clave in ("front_es", "front"):
        if clave in por_clave:
            return por_clave[clave]
    return frentes[0]


def url_imagen(code: str, frente) -> str:
    return f"{BASE}/{carpeta_producto(code)}/{frente['key']}.{frente['rev']}.{TAMANO}.jpg"


def descargar(tarea):
    norm, url = tarea
    destino = CARPETA / f"{norm}.jpg"
    for intento in range(2):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
            with urllib.request.urlopen(req, timeout=20) as r:
                datos = r.read()
            destino.write_bytes(datos)
            time.sleep(PAUSA)
            return norm, "ok"
        except urllib.error.HTTPError as e:
            if e.code == 404:
                return norm, "404"
            time.sleep(1.5)
        except Exception:
            time.sleep(1.5)
    return norm, "error"


def marcar_en_catalogo():
    db = sqlite3.connect(CATALOGO)
    columnas = [c[1] for c in db.execute("PRAGMA table_info(off_product)")]
    if "has_image" not in columnas:
        db.execute("ALTER TABLE off_product ADD COLUMN has_image INTEGER NOT NULL DEFAULT 0")
    db.execute("UPDATE off_product SET has_image = 0")
    existentes = [(p.stem,) for p in CARPETA.glob("*.jpg")]
    db.executemany("UPDATE off_product SET has_image = 1 WHERE barcode_norm = ?", existentes)
    db.commit()
    total = db.execute("SELECT COUNT(*) FROM off_product").fetchone()[0]
    con = db.execute("SELECT COUNT(*) FROM off_product WHERE has_image = 1").fetchone()[0]
    db.close()
    return con, total


def main():
    for archivo in (PARQUET, CATALOGO):
        if not Path(archivo).exists():
            raise SystemExit(f"No encuentro {archivo} en esta carpeta.")
    limite = int(sys.argv[1]) if len(sys.argv) >= 2 and sys.argv[1].isdigit() else None
    CARPETA.mkdir(exist_ok=True)

    # codigos del catalogo: code -> barcode_norm
    db = sqlite3.connect(CATALOGO)
    catalogo = dict(db.execute("SELECT barcode, barcode_norm FROM off_product"))
    db.close()

    sin_imagen = set(SIN_IMAGEN.read_text().split()) if SIN_IMAGEN.exists() else set()

    print("Leyendo las imagenes del parquet...")
    tareas, sin_frente = [], 0
    for code, frentes in duckdb.connect().execute(CONSULTA, [PARQUET]).fetchall():
        norm = catalogo.get(code)
        if norm is None:
            continue
        if (CARPETA / f"{norm}.jpg").exists() or norm in sin_imagen:
            continue
        frente = elegir_frente(frentes)
        if frente is None:
            sin_frente += 1
            continue
        tareas.append((norm, url_imagen(code, frente)))

    print(f"{len(catalogo)} productos en el catalogo. Sin foto de frente en OFF: {sin_frente}.")
    print(f"Imagenes por descargar: {len(tareas)}")
    if limite:
        tareas = tareas[:limite]
        print(f"Modo prueba: solo {len(tareas)}. Ejemplo de URL: {tareas[0][1] if tareas else '-'}")

    resultado = {"ok": 0, "404": 0, "error": 0}
    nuevos_404 = []
    try:
        with ThreadPoolExecutor(max_workers=HILOS) as pool:
            for i, (norm, estado) in enumerate(pool.map(descargar, tareas), 1):
                resultado[estado] += 1
                if estado == "404":
                    nuevos_404.append(norm)
                if i % 200 == 0 or i == len(tareas):
                    print(f"  {i}/{len(tareas)}  ok={resultado['ok']}  404={resultado['404']}  error={resultado['error']}")
    except KeyboardInterrupt:
        print("\nCortado. Volve a correr el script para continuar.")
    finally:
        if nuevos_404:
            with open(SIN_IMAGEN, "a") as f:
                f.write("\n".join(nuevos_404) + "\n")

    con, total = marcar_en_catalogo()
    peso = sum(p.stat().st_size for p in CARPETA.glob("*.jpg")) / 1024 / 1024
    print(f"\nProductos con imagen: {con} de {total}. Peso de la carpeta: {peso:.0f} MB.")
    if resultado["error"]:
        print(f"{resultado['error']} fallaron por red; volve a correr el script para reintentarlas.")


if __name__ == "__main__":
    main()