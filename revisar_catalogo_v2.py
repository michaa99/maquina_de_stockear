"""
Visor de catalogo_off.db desde la terminal (no hace falta ningun programa extra).

Uso:
    python revisar_catalogo_v2.py                      resumen + 30 productos al azar (tabla)
    python revisar_catalogo_v2.py 50                   50 productos al azar (tabla)
    python revisar_catalogo_v2.py completo             10 productos al azar con TODOS los datos
    python revisar_catalogo_v2.py completo 25          25 productos al azar con TODOS los datos
    python revisar_catalogo_v2.py buscar leche         busca por nombre, marca o categoria
    python revisar_catalogo_v2.py detalle 7790070507358   un producto por codigo
    python revisar_catalogo_v2.py faltantes            productos a los que les falta algun dato
"""
import sqlite3
import sys

DB = "catalogo_off.db"
CAMPOS = "barcode, name, brand, quantity, categories"


def recortar(texto, largo):
    texto = "" if texto is None else str(texto)
    return texto if len(texto) <= largo else texto[: largo - 1] + "…"


def tabla(filas):
    print(f"{'CODIGO':<15} {'NOMBRE':<42} {'MARCA':<16} {'CANTIDAD':<14} CATEGORIAS")
    print("-" * 130)
    for barcode, nombre, marca, cantidad, categorias in filas:
        print(
            f"{barcode:<15} {recortar(nombre, 42):<42} {recortar(marca or '-', 16):<16} "
            f"{recortar(cantidad or '-', 14):<14} {recortar(categorias or '-', 40)}"
        )


def bloques(filas):
    """Cada producto con todos sus datos, uno debajo del otro, sin recortar nada."""
    etiquetas = ["Codigo", "Nombre", "Marca", "Cantidad", "Categorias"]
    for fila in filas:
        for etiqueta, valor in zip(etiquetas, fila):
            print(f"  {etiqueta:<11} {valor if valor else '(sin dato)'}")
        print("  " + "-" * 60)


def resumen(db):
    total = db.execute("SELECT COUNT(*) FROM off_product").fetchone()[0]
    t = max(total, 1)

    def contar(condicion):
        return db.execute(f"SELECT COUNT(*) FROM off_product WHERE {condicion}").fetchone()[0]

    print(f"Total de productos:      {total}")
    for etiqueta, cond in [
        ("Con marca", "brand IS NOT NULL"),
        ("Con cantidad/peso", "quantity IS NOT NULL"),
        ("Con categorias", "categories IS NOT NULL"),
        ("Codigo argentino (779)", "barcode LIKE '779%'"),
    ]:
        n = contar(cond)
        print(f"{etiqueta + ':':<25}{n} ({n * 100 // t}%)")
    print()


def main():
    db = sqlite3.connect(DB)
    args = sys.argv[1:]
    modo = args[0] if args else ""

    if modo == "detalle" and len(args) >= 2:
        norm = args[1].strip().lstrip("0")
        fila = db.execute(
            f"SELECT {CAMPOS} FROM off_product WHERE barcode_norm = ?", (norm,)
        ).fetchone()
        if fila:
            bloques([fila])
        else:
            print(f"No hay ningun producto con el codigo {args[1]}.")
        return

    resumen(db)

    if modo == "buscar" and len(args) >= 2:
        texto = f"%{' '.join(args[1:])}%"
        filas = db.execute(
            f"SELECT {CAMPOS} FROM off_product "
            "WHERE name LIKE ? OR brand LIKE ? OR categories LIKE ? LIMIT 50",
            (texto, texto, texto),
        ).fetchall()
        print(f"{len(filas)} resultado(s) (maximo 50):\n")
        tabla(filas)
    elif modo == "completo":
        n = int(args[1]) if len(args) >= 2 and args[1].isdigit() else 10
        filas = db.execute(
            f"SELECT {CAMPOS} FROM off_product ORDER BY RANDOM() LIMIT ?", (n,)
        ).fetchall()
        print(f"{len(filas)} productos al azar con todos sus datos:\n")
        bloques(filas)
    elif modo == "faltantes":
        filas = db.execute(
            f"SELECT {CAMPOS} FROM off_product "
            "WHERE brand IS NULL OR quantity IS NULL OR categories IS NULL "
            "ORDER BY RANDOM() LIMIT 30"
        ).fetchall()
        print("30 productos al azar a los que les falta marca, cantidad o categoria:\n")
        tabla(filas)
    else:
        n = int(modo) if modo.isdigit() else 30
        filas = db.execute(
            f"SELECT {CAMPOS} FROM off_product ORDER BY RANDOM() LIMIT ?", (n,)
        ).fetchall()
        print(f"{len(filas)} productos al azar:\n")
        tabla(filas)


if __name__ == "__main__":
    main()