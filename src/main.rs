use actix_cors::Cors;
use actix_files::Files;
use actix_multipart::Multipart;
use actix_web::{get, post, web, App, HttpResponse, HttpServer, Responder};
use anyhow::{anyhow, Context, Result};
use futures_util::StreamExt;
use mysql::prelude::*;
use mysql::*;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::PathBuf;
use tokio::io::AsyncWriteExt;

#[derive(Clone)]
struct AppState {
    db_pool: Pool,
    upload_dir: String,
}

#[derive(Serialize)]
struct ApiResponse<T: Serialize> {
    success: bool,
    message: String,
    data: Option<T>,
}

impl<T: Serialize> ApiResponse<T> {
    fn ok(message: &str, data: T) -> Self {
        Self {
            success: true,
            message: message.to_string(),
            data: Some(data),
        }
    }

    fn err(message: &str) -> Self {
        Self {
            success: false,
            message: message.to_string(),
            data: None,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Persetujuan {
    no_surat: String,
    photo: String,
}

#[derive(Serialize, Deserialize)]
struct PersetujuanHariIni {
    no_surat: String,
    no_rawat: String,
    tanggal: String,
    nama_pj: String,
    photo: Option<String>,
}

#[post("/persetujuan-umum/foto")]
async fn upload_persetujuan_umum(
    mut payload: Multipart,
    data: web::Data<AppState>,
) -> impl Responder {
    match handle_upload(&mut payload, &data).await {
        Ok(photo_path) => HttpResponse::Ok().json(ApiResponse::ok(
            "foto tersimpan",
            Persetujuan {
                no_surat: String::new(),
                photo: photo_path,
            },
        )),
        Err(e) => {
            HttpResponse::BadRequest().json(ApiResponse::<Persetujuan>::err(&e.to_string()))
        }
    }
}

#[get("/persetujuan-umum/hari-ini")]
async fn list_hari_ini(data: web::Data<AppState>) -> impl Responder {
    match fetch_hari_ini(&data.db_pool) {
        Ok(list) => HttpResponse::Ok().json(ApiResponse::ok("ok", list)),
        Err(e) => HttpResponse::InternalServerError().json(ApiResponse::<Vec<PersetujuanHariIni>>::err(&e.to_string())),
    }
}

#[get("/persetujuan-umum/{no_surat}")]
async fn get_persetujuan(
    path: web::Path<String>,
    data: web::Data<AppState>,
) -> impl Responder {
    let no_surat = path.into_inner();
    match fetch_by_no_surat(&data.db_pool, &no_surat) {
        Ok(Some(p)) => HttpResponse::Ok().json(ApiResponse::ok("ok", p)),
        Ok(None) => HttpResponse::NotFound().json(ApiResponse::<Persetujuan>::err("data tidak ditemukan")),
        Err(e) => HttpResponse::InternalServerError().json(ApiResponse::<Persetujuan>::err(&e.to_string())),
    }
}

#[get("/persetujuan-umum")]
async fn list_persetujuan(data: web::Data<AppState>) -> impl Responder {
    match fetch_all(&data.db_pool) {
        Ok(list) => HttpResponse::Ok().json(ApiResponse::ok("ok", list)),
        Err(e) => HttpResponse::InternalServerError().json(ApiResponse::<Vec<Persetujuan>>::err(&e.to_string())),
    }
}

async fn handle_upload(payload: &mut Multipart, data: &web::Data<AppState>) -> Result<String> {
    let mut no_surat: Option<String> = None;
    let mut image_bytes: Option<Vec<u8>> = None;
    let mut original_ext = String::from("jpeg");

    while let Some(item) = payload.next().await {
        let mut field = item.map_err(|e| anyhow!("multipart error: {e}"))?;
        let name = field.name().unwrap_or("").to_string();

        if name == "no_surat" {
            let mut bytes = Vec::new();
            while let Some(chunk) = field.next().await {
                let d = chunk.map_err(|e| anyhow!("read no_surat chunk: {e}"))?;
                bytes.extend_from_slice(&d);
            }
            no_surat = Some(String::from_utf8(bytes)?.trim().to_string());
        } else if name == "image" {
            if let Some(cd) = field.content_disposition() {
                if let Some(filename) = cd.get_filename() {
                    if let Some(ext) = PathBuf::from(filename).extension().and_then(|e| e.to_str()) {
                        original_ext = ext.to_lowercase();
                    }
                }
            }

            let mut bytes = Vec::new();
            while let Some(chunk) = field.next().await {
                let d = chunk.map_err(|e| anyhow!("read image chunk: {e}"))?;
                bytes.extend_from_slice(&d);
            }
            image_bytes = Some(bytes);
        }
    }

    let no_surat = no_surat.ok_or_else(|| anyhow!("no_surat wajib"))?;
    let image_bytes = image_bytes.ok_or_else(|| anyhow!("image wajib"))?;

    fs::create_dir_all(&data.upload_dir).context("create upload dir")?;

    let filename = format!("{}.{}", no_surat, if original_ext.is_empty() { "jpeg" } else { &original_ext });
    let full_path = PathBuf::from(&data.upload_dir).join(&filename);
    let mut file = tokio::fs::File::create(&full_path)
        .await
        .with_context(|| format!("create file {:?}", full_path))?;
    file.write_all(&image_bytes).await.context("write file")?;
    file.flush().await.context("flush file")?;

    save_db(&data.db_pool, &no_surat, &filename)?;

    Ok(filename)
}

fn save_db(pool: &Pool, no_surat: &str, photo_path: &str) -> Result<()> {
    let mut conn = pool.get_conn()?;
    conn.exec_drop(
        r"INSERT INTO surat_persetujuan_umum_pembuat_pernyataan (no_surat, photo)
          VALUES (:no_surat, :photo)
          ON DUPLICATE KEY UPDATE photo = VALUES(photo)",
        params! {
            "no_surat" => no_surat,
            "photo" => photo_path,
        },
    )?;
    Ok(())
}

fn fetch_by_no_surat(pool: &Pool, no_surat: &str) -> Result<Option<Persetujuan>> {
    let mut conn = pool.get_conn()?;
    let row: Option<(String, String)> = conn.exec_first(
        "SELECT no_surat, photo FROM surat_persetujuan_umum_pembuat_pernyataan WHERE no_surat = :no_surat",
        params! { "no_surat" => no_surat },
    )?;
    Ok(row.map(|(no_surat, photo)| Persetujuan { no_surat, photo }))
}

fn fetch_hari_ini(pool: &Pool) -> Result<Vec<PersetujuanHariIni>> {
    let mut conn = pool.get_conn()?;
    let rows: Vec<(String, String, String, String, Option<String>)> = conn.query(
        "SELECT s.no_surat, s.no_rawat, DATE_FORMAT(s.tanggal, '%Y-%m-%d') as tanggal, s.nama_pj, p.photo
         FROM surat_persetujuan_umum s
         LEFT JOIN surat_persetujuan_umum_pembuat_pernyataan p ON s.no_surat = p.no_surat
         WHERE s.tanggal = CURDATE() AND p.photo IS NULL
         ORDER BY s.no_surat",
    )?;
    Ok(rows
        .into_iter()
        .map(|(no_surat, no_rawat, tanggal, nama_pj, photo)| PersetujuanHariIni {
            no_surat,
            no_rawat,
            tanggal,
            nama_pj,
            photo,
        })
        .collect())
}

fn fetch_all(pool: &Pool) -> Result<Vec<Persetujuan>> {
    let mut conn = pool.get_conn()?;
    let rows: Vec<(String, String)> = conn.query(
        "SELECT no_surat, photo FROM surat_persetujuan_umum_pembuat_pernyataan ORDER BY no_surat",
    )?;
    Ok(rows.into_iter().map(|(no_surat, photo)| Persetujuan { no_surat, photo }).collect())
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    dotenv::dotenv().ok();

    let db_host = env::var("DB_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let db_user = env::var("DB_USER").unwrap_or_else(|_| "root".to_string());
    let db_pass = env::var("DB_PASS").unwrap_or_default();
    let db_name = env::var("DB_NAME").unwrap_or_else(|_| "sik".to_string());
    let upload_dir = env::var("UPLOAD_DIR").unwrap_or_else(|_| "./upload".to_string());
    let bind_addr = env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_string());

    let opts = OptsBuilder::new()
        .ip_or_hostname(Some(db_host))
        .user(Some(db_user))
        .pass(Some(db_pass))
        .db_name(Some(db_name));

    let pool = Pool::new(opts).expect("db pool gagal");

    let state = web::Data::new(AppState {
        db_pool: pool,
        upload_dir,
    });

    HttpServer::new(move || {
        let cors = Cors::default()
            .allow_any_origin()
            .allow_any_method()
            .allow_any_header()
            .max_age(3600);

        App::new()
            .wrap(cors)
            .app_data(state.clone())
            .service(upload_persetujuan_umum)
            .service(list_hari_ini)
            .service(get_persetujuan)
            .service(list_persetujuan)
            .service(Files::new("/upload", &state.upload_dir).show_files_listing())
    })
    .bind(bind_addr)?
    .run()
    .await
}
