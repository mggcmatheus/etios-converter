use crate::catalogo::{hash_arquivo, TAG_ID};
use crate::plano::Tarefa;
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;

#[derive(Clone, Serialize)]
#[serde(tag = "tipo", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Evento {
    Convertendo { indice: usize },
    Concluido { indice: usize, saida: String },
    Falhou { indice: usize, erro: String },
    Finalizado { ok: usize, falhas: usize, cancelado: bool },
}

pub struct Opcoes {
    pub manter_tags: bool,
}

const PASTA_TEMPORARIA: &str = ".etios-tmp";

/// Converte em paralelo, mas move os arquivos para o destino na ordem original.
/// O som do carro toca na ordem em que as entradas foram criadas no FAT32,
/// não em ordem alfabética; por isso o arquivo só aparece na pasta final
/// quando todos os anteriores já apareceram.
pub fn executar(
    tarefas: Vec<Tarefa>,
    destino: &Path,
    opcoes: &Opcoes,
    cancelar: &AtomicBool,
    emitir: &(dyn Fn(Evento) + Sync),
) -> Result<(), String> {
    let tmp = destino.join(PASTA_TEMPORARIA);
    fs::create_dir_all(&tmp).map_err(|e| format!("não foi possível criar a pasta temporária: {e}"))?;

    let total = tarefas.len();
    let proximo_a_converter = AtomicUsize::new(0);
    let trabalhadores = thread::available_parallelism().map(|n| n.get()).unwrap_or(2).min(total.max(1));
    let (tx, rx) = mpsc::channel::<(usize, Result<PathBuf, String>)>();

    let mut ok = 0;
    let mut falhas = 0;

    thread::scope(|escopo| {
        for _ in 0..trabalhadores {
            let tx = tx.clone();
            let tarefas = &tarefas;
            let tmp = &tmp;
            let proximo = &proximo_a_converter;
            escopo.spawn(move || {
                loop {
                    if cancelar.load(Ordering::Relaxed) {
                        break;
                    }
                    let i = proximo.fetch_add(1, Ordering::Relaxed);
                    let Some(tarefa) = tarefas.get(i) else { break };
                    emitir(Evento::Convertendo { indice: i });
                    let temporario = tmp.join(format!("{i}.mp3"));
                    let resultado = hash_arquivo(&tarefa.entrada)
                        .map_err(|e| format!("não foi possível ler o arquivo de origem: {e}"))
                        .and_then(|id| converter_um(&tarefa.entrada, &temporario, opcoes, &id))
                        .map(|_| temporario);
                    if tx.send((i, resultado)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);

        // Resultados chegam fora de ordem; só finaliza o próximo índice esperado.
        let mut prontos: HashMap<usize, Result<PathBuf, String>> = HashMap::new();
        let mut esperado = 0;
        let mut finalizar = |i: usize, resultado: Result<PathBuf, String>| {
            let tarefa = &tarefas[i];
            let movido = resultado.and_then(|temporario| {
                fs::create_dir_all(&tarefa.pasta)
                    .and_then(|_| fs::rename(&temporario, &tarefa.saida))
                    .map_err(|e| format!("não foi possível gravar o arquivo: {e}"))
            });
            match movido {
                Ok(()) => {
                    ok += 1;
                    emitir(Evento::Concluido { indice: i, saida: tarefa.saida.to_string_lossy().into_owned() });
                }
                Err(erro) => {
                    falhas += 1;
                    emitir(Evento::Falhou { indice: i, erro });
                }
            }
        };

        for (i, resultado) in rx {
            prontos.insert(i, resultado);
            while let Some(r) = prontos.remove(&esperado) {
                finalizar(esperado, r);
                esperado += 1;
            }
        }
        // Com cancelamento sobram resultados depois de uma lacuna: grava na ordem.
        let mut restantes: Vec<_> = prontos.into_iter().collect();
        restantes.sort_by_key(|(i, _)| *i);
        for (i, r) in restantes {
            finalizar(i, r);
        }
    });

    // A pasta temporária é criada só por este app, com nome fixo.
    fs::remove_dir_all(&tmp).map_err(|e| format!("não foi possível limpar a pasta temporária: {e}"))?;
    sincronizar_discos();

    emitir(Evento::Finalizado { ok, falhas, cancelado: cancelar.load(Ordering::Relaxed) });
    Ok(())
}

/// `-nostdin` e `-y` evitam que o ffmpeg trave esperando resposta;
/// `-vn` descarta a capa, que o som do carro não lê.
fn converter_um(entrada: &Path, saida: &Path, opcoes: &Opcoes, id: &str) -> Result<(), String> {
    let mut cmd = Command::new(caminho_ffmpeg());
    cmd.args(["-nostdin", "-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(entrada)
        .arg("-vn");
    if opcoes.manter_tags {
        // ID3v2.3 é a versão mais aceita por aparelhos de som.
        cmd.args(["-id3v2_version", "3"]);
    } else {
        cmd.args(["-map_metadata", "-1"]);
    }
    // Identidade da música para reconhecer duplicadas no PC; vale mesmo sem manter as outras tags.
    cmd.arg("-metadata").arg(format!("{TAG_ID}={id}"));
    cmd.args(["-c:a", "libmp3lame", "-ar", "44100", "-ac", "2", "-b:a", "192k"]).arg(saida);

    let resultado = cmd
        .output()
        .map_err(|e| format!("não foi possível executar o ffmpeg: {e}"))?;
    if resultado.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&resultado.stderr);
    let resumo: String = stderr.trim().chars().rev().take(300).collect::<Vec<_>>().into_iter().rev().collect();
    Err(format!("ffmpeg falhou: {resumo}"))
}

/// Garante que tudo foi gravado no pendrive antes de avisar que terminou.
fn sincronizar_discos() {
    #[cfg(unix)]
    {
        if let Err(e) = Command::new("sync").status() {
            eprintln!("aviso: não foi possível executar sync: {e}");
        }
    }
}

/// Usa o ffmpeg embutido (sidecar do Tauri), que fica ao lado do executável
/// tanto no app empacotado quanto em `tauri dev`. Sem ele, cai para o PATH.
fn caminho_ffmpeg() -> PathBuf {
    let nome = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|p| p.join(nome)))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("ffmpeg"))
}

pub fn versao_ffmpeg() -> Result<String, String> {
    let saida = Command::new(caminho_ffmpeg())
        .arg("-version")
        .output()
        .map_err(|_| "ffmpeg não encontrado (nem embutido no app, nem no PATH)".to_string())?;
    Ok(String::from_utf8_lossy(&saida.stdout).lines().next().unwrap_or("ffmpeg").to_string())
}

pub fn listar_mp3(pasta: &Path) -> Result<Vec<String>, String> {
    let mut achados = Vec::new();
    varrer(pasta, &mut achados).map_err(|e| format!("não foi possível ler a pasta: {e}"))?;
    achados.sort();
    Ok(achados)
}

fn varrer(pasta: &Path, achados: &mut Vec<String>) -> std::io::Result<()> {
    for entrada in fs::read_dir(pasta)? {
        let entrada = entrada?;
        // file_type não segue symlink, evitando laços.
        let tipo = entrada.file_type()?;
        let caminho = entrada.path();
        if tipo.is_dir() {
            varrer(&caminho, achados)?;
        } else if tipo.is_file()
            && caminho.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp3"))
        {
            achados.push(caminho.to_string_lossy().into_owned());
        }
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::plano::planejar;
    use std::sync::Mutex;

    fn gerar_tom(caminho: &Path) {
        let ok = Command::new("ffmpeg")
            .args(["-nostdin", "-y", "-loglevel", "error", "-f", "lavfi", "-i", "sine=frequency=440:duration=1"])
            .args(["-ar", "48000", "-c:a", "libmp3lame", "-q:a", "2"])
            .arg(caminho)
            .status()
            .unwrap()
            .success();
        assert!(ok);
    }

    #[test]
    fn converte_em_lotes_com_nomes_limpos_e_formato_do_carro() {
        let base = std::env::temp_dir().join(format!("etios-teste-{}", std::process::id()));
        let origem = base.join("origem");
        let destino = base.join("destino");
        fs::create_dir_all(&origem).unwrap();
        fs::create_dir_all(&destino).unwrap();

        let entradas: Vec<PathBuf> = ["Coração A.mp3", "Coração A (2).mp3", "B.mp3"]
            .iter()
            .map(|n| origem.join(n))
            .collect();
        for e in &entradas {
            gerar_tom(e);
        }

        let eventos = Mutex::new(Vec::new());
        let tarefas = planejar(&entradas, &destino, 2, 1);
        let saidas: Vec<PathBuf> = tarefas.iter().map(|t| t.saida.clone()).collect();
        executar(tarefas, &destino, &Opcoes { manter_tags: false }, &AtomicBool::new(false), &|e| {
            eventos.lock().unwrap().push(e)
        })
        .unwrap();

        assert!(saidas.iter().all(|s| s.is_file()), "{saidas:?}");
        assert!(saidas[0].starts_with(destino.join("001")));
        assert!(saidas[2].starts_with(destino.join("002")));
        assert!(!destino.join(PASTA_TEMPORARIA).exists());

        let sonda = Command::new("ffprobe")
            .args(["-v", "error", "-show_entries", "stream=codec_name,sample_rate,channels,bit_rate", "-of", "compact"])
            .arg(&saidas[0])
            .output()
            .unwrap();
        let texto = String::from_utf8_lossy(&sonda.stdout);
        assert!(texto.contains("codec_name=mp3") && texto.contains("sample_rate=44100"), "{texto}");
        assert!(texto.contains("bit_rate=192000") && texto.contains("channels=2"), "{texto}");

        let eventos = eventos.lock().unwrap();
        assert!(matches!(eventos.last(), Some(Evento::Finalizado { ok: 3, falhas: 0, cancelado: false })));
        fs::remove_dir_all(&base).unwrap();
    }
}
