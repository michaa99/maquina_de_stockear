# MStocker (`maquina_de_stockear`)

Aplicación de escritorio **offline-first** (Tauri v2 + React + TypeScript + Rust + SQLite) para gestión de stock, compras, lotes/vencimientos (FEFO), scanners USB HID, caja, devoluciones y finanzas.

- **Nombre visible de la app:** `MStocker`
- **Repositorio / identificador local:** `maquina_de_stockear` / `com.michaa99.maquina-de-stockear`
- **Base de datos local:** `%APPDATA%\com.michaa99.maquina-de-stockear\stock.db`
- **Logs con rotación:** `%APPDATA%\com.michaa99.maquina-de-stockear\logs\mstocker.log`

## Desarrollo y pruebas (Windows / PowerShell)

```powershell
# Instalar dependencias
pnpm.cmd install

# Ejecutar app en modo desarrollo
pnpm.cmd tauri dev

# Tests frontend (Vitest)
pnpm.cmd test

# Build frontend (TypeScript + Vite)
pnpm.cmd build

# Tests backend (Rust)
Set-Location src-tauri
cargo test --no-fail-fast

# Build instalador NSIS local (sin firmar updater)
pnpm.cmd tauri build
```

> Para reiniciar `stock.db` en local, usar siempre `pnpm.cmd db:reset` (ver reglas en [AGENTS.md](AGENTS.md)).

## Carga de imágenes del catálogo en una PC nueva

El instalador incluye `catalogo/catalogo_off.db`, pero deja afuera la carpeta `imagenes/` (~127 MB, 17.493 fotos) para mantener el instalador liviano.

1. Instalá `MStocker_1.0.0_x64-setup.exe`.
2. Abrí **Configuración → Base de datos y catálogo**.
3. Usá **Copiar a esta PC...** (recomendado si las fotos están en un pendrive) o **Vincular carpeta...** para seleccionar la carpeta `imagenes/`.

## Auto-actualizaciones con GitHub Releases

El updater (`tauri-plugin-updater`) verifica nuevas versiones en:
`https://github.com/michaa99/maquina_de_stockear/releases/latest/download/latest.json`

### Clave de firma (mantener en secreto)
- **Clave privada local:** `C:\Users\Michael\.tauri\mstocker.key` (NO subir nunca al repositorio; guardá una copia de seguridad).
- **Clave pública:** ya configurada en `src-tauri/tauri.conf.json`.

### Secrets requeridos en GitHub
En **Settings → Secrets and variables → Actions** del repositorio:
- `TAURI_SIGNING_PRIVATE_KEY`: contenido completo de `C:\Users\Michael\.tauri\mstocker.key`.
- `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: dejar vacío (si la clave se generó sin contraseña).

### Publicar una nueva versión
1. Subí el número de versión en `package.json`, `src-tauri/Cargo.toml` y `src-tauri/tauri.conf.json` (ej. `1.0.1`).
2. Commiteá y creá el tag `git tag v1.0.1 && git push origin main --tags`.
3. El workflow [release.yml](.github/workflows/release.yml) compila, firma con `src-tauri/tauri.updater.conf.json` y crea un borrador en **GitHub Releases** con el `.exe`, `.sig` y `latest.json`.
4. Revisá el borrador y publicalo.
