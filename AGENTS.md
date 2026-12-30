# Reglas del proyecto — máquina_de_stockear

## Reinicio de la base de datos local (`stock.db`)

- Para dropear y volver a crear la base de datos SQLite local (`%APPDATA%\com.michaa99.maquina-de-stockear\stock.db`), usar siempre el script [scripts/reset-db.ps1](scripts/reset-db.ps1) (o `pnpm.cmd db:reset`).
- **Confirmación obligatoria antes de ejecutar:** SIEMPRE pedir confirmación explícita al usuario en el chat antes de ejecutar el reset de la base real. Al pedir confirmación, indicar la ruta exacta (`%APPDATA%\com.michaa99.maquina-de-stockear\stock.db`) y aclarar que se perderán todos los datos locales cargados (compras, lotes, ventas, productos creados e imágenes en `product_images/`), pero que `catalogo/` (Open Food Facts) no se modifica.
- Nunca ejecutar `scripts/reset-db.ps1 -Confirmed`, `reset_db --yes`, ni borrar manualmente `stock.db`, `stock.db-wal` o `stock.db-shm` sin haber recibido una confirmación explícita del usuario en esa conversación.
- No borrar ni modificar `catalogo/` (`catalogo_off.db` ni `imagenes/`) durante el reinicio de la base.

## Convenciones de entorno (Windows)

- Usar `pnpm.cmd` en PowerShell 5.1 cuando `pnpm` esté bloqueado por política de ejecución de `.ps1`.
