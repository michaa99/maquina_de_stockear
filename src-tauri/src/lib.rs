pub mod admin;
pub mod backup;
pub mod carts;
pub mod catalog;
pub mod commands;
pub mod db;
pub mod error;
pub mod finance;
pub mod hid_scanners;
pub mod inventory;
pub mod logging;
pub mod presentations;
pub mod products;
pub mod purchases;
pub mod sales;
pub mod settings;
pub mod single_instance;
pub mod suppliers;
pub mod units;
pub mod util;

use std::path::PathBuf;

use tauri::{Emitter, Manager};

fn dir_has_any_file(dir: &std::path::Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| e.path().is_file())
}

fn resolve_catalog_paths(
    app_data_dir: &std::path::Path,
    resource_dir: Option<&std::path::Path>,
    configured_images_dir: Option<&str>,
) -> (PathBuf, PathBuf) {
    let app_cat_dir = app_data_dir.join("catalogo");
    let app_cat_db = app_cat_dir.join("catalogo_off.db");
    let app_cat_imgs = app_cat_dir.join("imagenes");
    let app_root_imgs = app_data_dir.join("imagenes");

    let mut cat_db_path = app_cat_db.clone();
    if !cat_db_path.is_file() {
        if let Some(res_dir) = resource_dir {
            let bundled_db = res_dir.join("catalogo").join("catalogo_off.db");
            if bundled_db.is_file() {
                cat_db_path = bundled_db;
            }
        }
    }
    if !cat_db_path.is_file() {
        #[cfg(debug_assertions)]
        {
            for candidate_root in [PathBuf::from("."), PathBuf::from("..")] {
                let dev_db = candidate_root.join("catalogo_off.db");
                if dev_db.is_file() {
                    cat_db_path = dev_db;
                    break;
                }
            }
        }
    }
    if cat_db_path.exists() {
        cat_db_path = util::clean_abs_path(&cat_db_path);
    }

    let configured_dir = configured_images_dir
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_dir());

    let mut cat_imgs_dir = if let Some(dir) = configured_dir {
        dir
    } else if dir_has_any_file(&app_cat_imgs) {
        app_cat_imgs.clone()
    } else if dir_has_any_file(&app_root_imgs) {
        app_root_imgs
    } else {
        #[cfg(debug_assertions)]
        {
            let mut found = None;
            for candidate_root in [PathBuf::from("."), PathBuf::from("..")] {
                let dev_imgs = candidate_root.join("imagenes");
                if dev_imgs.is_dir() {
                    found = Some(dev_imgs);
                    break;
                }
            }
            found.unwrap_or(app_cat_imgs)
        }
        #[cfg(not(debug_assertions))]
        {
            app_cat_imgs
        }
    };
    if cat_imgs_dir.exists() {
        cat_imgs_dir = util::clean_abs_path(&cat_imgs_dir);
    }

    (cat_db_path, cat_imgs_dir)
}

#[tauri::command]
fn confirm_close_app(app: tauri::AppHandle, window: tauri::WebviewWindow) {
    backup::try_sync_on_exit(&app);
    let _ = window.destroy();
}

#[tauri::command]
fn app_restart(app: tauri::AppHandle) {
    backup::try_sync_on_exit(&app);
    app.restart();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let Some(_instance_guard) =
        single_instance::try_acquire("Local\\com.michaa99.maquina-de-stockear.single-instance")
    else {
        single_instance::focus_existing_window("MStocker");
        return;
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let app_data_dir = util::clean_abs_path(&app.path().app_data_dir()?);
            logging::init(&app_data_dir);
            let app_paths = db::AppPaths::from_app_data_dir(app_data_dir.clone());
            std::fs::create_dir_all(&app_paths.product_images_dir)?;
            std::fs::create_dir_all(app_data_dir.join("catalogo"))?;

            let database = db::Db::open(&app_data_dir.join("stock.db"))?;
            let configured_images_dir: Option<String> = database
                .0
                .lock()
                .ok()
                .and_then(|conn| {
                    conn.query_row(
                        "SELECT value FROM app_config WHERE key = 'catalog_images_dir'",
                        [],
                        |r| r.get::<_, String>(0),
                    )
                    .ok()
                });

            let resource_dir = app.path().resource_dir().ok();
            let (cat_db_path, cat_imgs_dir) = resolve_catalog_paths(
                &app_data_dir,
                resource_dir.as_deref(),
                configured_images_dir.as_deref(),
            );
            let catalog_db = catalog::CatalogDb::open_optional(&cat_db_path, &cat_imgs_dir);

            let scope = app.asset_protocol_scope();
            if let Err(err) = scope.allow_directory(&app_paths.product_images_dir, true) {
                logging::log_line(
                    "ERROR",
                    "setup",
                    &format!(
                        "No se pudo autorizar product_images en asset_protocol_scope ({}): {err}",
                        app_paths.product_images_dir.display()
                    ),
                );
            }
            if let Some(ref imgs_dir) = catalog_db.images_dir() {
                if let Err(err) = scope.allow_directory(imgs_dir, true) {
                    logging::log_line(
                        "ERROR",
                        "setup",
                        &format!(
                            "No se pudo autorizar catalogo imagenes en asset_protocol_scope ({}): {err}",
                            imgs_dir.display()
                        ),
                    );
                }
            }

            app.manage(app_paths);
            app.manage(database);
            app.manage(catalog_db);
            app.manage(carts::CartStore::default());
            app.manage(admin::AdminState::default());
            app.manage(backup::BackupState::default());
            app.manage(hid_scanners::HidScannerState::default());
            hid_scanners::start_listener(app.handle().clone());
            backup::start_background_worker(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let active_items = window
                    .app_handle()
                    .state::<carts::CartStore>()
                    .active_items_count();
                if active_items > 0 {
                    api.prevent_close();
                    let _ = window.emit(
                        "app-close-requested",
                        serde_json::json!({ "activeItems": active_items }),
                    );
                } else {
                    backup::try_sync_on_exit(window.app_handle());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_config_summary,
            commands::set_expiry_alert_days,
            commands::get_expiring_batches,
            commands::write_off_expired_batch,
            commands::list_scanners,
            commands::create_scanner,
            commands::unlink_scanner,
            commands::list_detected_usb_scanners,
            commands::refresh_usb_scanners,
            commands::set_scanner_pairing_mode,
            commands::search_products_for_sale,
            commands::get_active_carts,
            commands::cart_scan_barcode,
            commands::cart_add_product,
            commands::cart_update_item,
            commands::cart_change_item_presentation,
            commands::cart_remove_item,
            commands::cart_cancel,
            commands::cart_checkout,
            commands::get_today_sales,
            commands::get_sale_detail,
            commands::cancel_sale,
            commands::create_sale_return,
            commands::seed_demo_data,
            // Admin mode
            admin::admin_status,
            admin::admin_set_password,
            admin::admin_regenerate_recovery_code,
            admin::admin_reset_password_with_recovery,
            admin::admin_change_password,
            admin::admin_unlock,
            admin::admin_lock,
            // App lifecycle & diagnostics
            confirm_close_app,
            app_restart,
            logging::log_frontend_error,
            logging::open_logs_folder,
            // Fase 1: Ingreso de mercaderia + Historial + Productos minimo
            catalog::lookup_barcode,
            catalog::catalog_pick_images_folder,
            catalog::catalog_link_images_folder,
            catalog::catalog_copy_images_folder,
            presentations::presentation_list,
            presentations::presentation_create,
            presentations::presentation_update,
            presentations::presentation_archive,
            presentations::product_search_unit_only,
            presentations::product_search_for_box,
            products::product_list,
            products::product_get,
            products::product_cost_history,
            products::product_update,
            products::product_archive,
            products::pricing::price_check,
            products::pricing::price_update,
            products::pricing::price_adjust_preview,
            products::pricing::price_adjust_apply,
            products::pricing::price_adjust_list,
            products::pricing::price_adjust_undo,
            units::unit_list,
            suppliers::supplier_list,
            suppliers::supplier_create,
            purchases::draft::draft_peek_open,
            purchases::draft::draft_open,
            purchases::draft::draft_update_header,
            purchases::draft::draft_set_price,
            purchases::draft::cost_alert_preview,
            purchases::draft::draft_add_item,
            purchases::draft::draft_update_item,
            purchases::draft::draft_remove_item,
            purchases::draft::draft_discard,
            purchases::confirm::purchase_find_duplicates,
            purchases::confirm::purchase_confirm,
            purchases::history::purchase_list,
            purchases::history::purchase_get,
            purchases::history::purchase_cancel_check,
            purchases::history::purchase_cancel,
            // Inventario: stock por lote, mermas/ajustes, movimientos y conteo físico
            inventory::inventory_summary,
            inventory::inventory_stock_list,
            inventory::inventory_batch_action,
            inventory::inventory_add_manual_batch,
            inventory::inventory_set_min_stock,
            inventory::inventory_movement_list,
            inventory::counts::stock_count_get_open,
            inventory::counts::stock_count_open,
            inventory::counts::stock_count_add_product,
            inventory::counts::stock_count_scan_barcode,
            inventory::counts::stock_count_set_item,
            inventory::counts::stock_count_remove_item,
            inventory::counts::stock_count_update_note,
            inventory::counts::stock_count_close,
            inventory::counts::stock_count_cancel,
            inventory::counts::stock_count_list,
            inventory::counts::stock_count_get,
            // Ventas: historial completo, detalle con lotes FEFO y scanners
            sales::sales_list_scanners,
            sales::sales_list,
            sales::sales_get_detail,
            // Finanzas: estado de resultados y métricas (solo administrador)
            finance::finance_overview,
            // Configuración: negocio, alertas, scanners y copias de seguridad
            settings::settings_get,
            settings::settings_update,
            settings::settings_rename_scanner,
            // Backups automáticos en USB / carpetas sincronizadas
            backup::backup_get_config,
            backup::backup_update_policy,
            backup::backup_register_usb,
            backup::backup_add_folder,
            backup::backup_toggle_target,
            backup::backup_remove_target,
            backup::backup_run_now,
            backup::backup_pick_folder,
            backup::backup_open_target_folder,
            backup::backup_list_files,
            backup::backup_pick_file,
            backup::backup_inspect_file,
            backup::backup_restore_from_file,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
