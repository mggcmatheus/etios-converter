mod catalogo;
mod conversor;
mod pendrive;
mod plano;

use conversor::{Evento, Opcoes};
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::State;

#[derive(Default)]
struct Estado {
    cancelar: Arc<AtomicBool>,
    em_andamento: AtomicBool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PedidoConversao {
    arquivos: Vec<String>,
    destino: String,
    /// Máximo de arquivos por pasta numerada; 0 = sem subpastas.
    lote: usize,
    manter_tags: bool,
}

#[tauri::command]
fn verificar_ffmpeg() -> Result<String, String> {
    conversor::versao_ffmpeg()
}

#[tauri::command]
async fn listar_mp3(pasta: String) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || conversor::listar_mp3(&PathBuf::from(pasta)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn analisar_destino(arquivos: Vec<String>, destino: String) -> Result<catalogo::Analise, String> {
    let destino = PathBuf::from(destino);
    if !destino.is_dir() {
        return Err("a pasta de destino não existe".into());
    }
    let entradas: Vec<PathBuf> = arquivos.into_iter().map(PathBuf::from).collect();
    tauri::async_runtime::spawn_blocking(move || {
        let proxima = plano::proxima_pasta(&destino);
        catalogo::analisar(&entradas, &destino, proxima)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn ordenar_pendrive(destino: String, estado: State<'_, Estado>) -> Result<String, String> {
    let destino = PathBuf::from(destino);
    if !destino.is_absolute() || !destino.is_dir() {
        return Err("a pasta de destino não existe".into());
    }
    // Não reordena enquanto há conversão gravando no pendrive.
    if estado.em_andamento.swap(true, Ordering::SeqCst) {
        return Err("há uma conversão em andamento".into());
    }
    let resultado = tauri::async_runtime::spawn_blocking(move || pendrive::ordenar(&destino))
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);
    estado.em_andamento.store(false, Ordering::SeqCst);
    resultado
}

#[tauri::command]
fn cancelar_conversao(estado: State<'_, Estado>) {
    estado.cancelar.store(true, Ordering::Relaxed);
}

#[tauri::command]
async fn converter(
    pedido: PedidoConversao,
    progresso: Channel<Evento>,
    estado: State<'_, Estado>,
) -> Result<(), String> {
    // Valida na borda: o domínio confia que os caminhos são absolutos e o destino existe.
    if pedido.arquivos.is_empty() {
        return Err("nenhum arquivo selecionado".into());
    }
    let destino = PathBuf::from(&pedido.destino);
    if !destino.is_absolute() || !destino.is_dir() {
        return Err("a pasta de destino não existe".into());
    }
    let entradas: Vec<PathBuf> = pedido.arquivos.iter().map(PathBuf::from).collect();
    if let Some(invalido) = entradas.iter().find(|p| !p.is_absolute() || !p.is_file()) {
        return Err(format!("arquivo inválido: {}", invalido.display()));
    }
    if estado.em_andamento.swap(true, Ordering::SeqCst) {
        return Err("já existe uma conversão em andamento".into());
    }
    estado.cancelar.store(false, Ordering::Relaxed);

    let tarefas = plano::planejar(&entradas, &destino, pedido.lote, plano::proxima_pasta(&destino));
    let opcoes = Opcoes { manter_tags: pedido.manter_tags };
    let cancelar = Arc::clone(&estado.cancelar);

    let resultado = tauri::async_runtime::spawn_blocking(move || {
        conversor::executar(tarefas, &destino, &opcoes, &cancelar, &|evento| {
            // Falha de envio significa que a janela fechou; não há para quem avisar.
            progresso.send(evento).ok();
        })
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);

    estado.em_andamento.store(false, Ordering::SeqCst);
    resultado
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Estado::default())
        .invoke_handler(tauri::generate_handler![
            verificar_ffmpeg,
            listar_mp3,
            analisar_destino,
            ordenar_pendrive,
            cancelar_conversao,
            converter
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o aplicativo");
}
