use crate::conversor::listar_mp3;
use crate::plano::limpar_nome;
use lofty::config::ParseOptions;
use lofty::file::AudioFile;
use lofty::mpeg::MpegFile;
use lofty::tag::Accessor;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// Descrição do frame TXXX gravado em cada MP3 convertido. O som do carro
/// ignora frames que não conhece; o PC lê esse campo para reconhecer a música.
pub const TAG_ID: &str = "ETIOS_ID";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Duplicada {
    pub indice: usize,
    pub motivo: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analise {
    pub duplicadas: Vec<Duplicada>,
    /// Número da primeira pasta que será criada (ex.: 8 para `008`).
    pub proxima_pasta: usize,
}

/// SHA-256 do arquivo de origem, usado como identidade estável da música:
/// o mesmo download convertido de novo gera o mesmo ID.
pub fn hash_arquivo(caminho: &Path) -> io::Result<String> {
    let mut arquivo = File::open(caminho)?;
    let mut hasher = Sha256::new();
    let mut bloco = [0u8; 64 * 1024];
    loop {
        let lidos = arquivo.read(&mut bloco)?;
        if lidos == 0 {
            break;
        }
        hasher.update(&bloco[..lidos]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

struct Identidade {
    id: Option<String>,
    /// artista + título normalizados; serve para músicas convertidas antes
    /// de existir o `ETIOS_ID` e para o mesmo som baixado de outra fonte.
    chave: Option<String>,
}

fn ler_identidade(caminho: &Path) -> Option<Identidade> {
    // Arquivo sem tag ou ilegível simplesmente não tem identidade para comparar.
    let mut arquivo = File::open(caminho).ok()?;
    let mpeg = MpegFile::read_from(&mut arquivo, ParseOptions::new()).ok()?;
    let tag = mpeg.id3v2()?;
    let id = tag.get_user_text(TAG_ID).map(str::to_string);
    let chave = match (tag.artist(), tag.title()) {
        (Some(artista), Some(titulo)) => Some(format!(
            "{}|{}",
            limpar_nome(&artista).to_lowercase(),
            limpar_nome(&titulo).to_lowercase()
        )),
        _ => None,
    };
    Some(Identidade { id, chave })
}

/// Compara os arquivos escolhidos com o que já está no destino (e entre si).
pub fn analisar(
    arquivos: &[PathBuf],
    destino: &Path,
    proxima_pasta: usize,
) -> Result<Analise, String> {
    let mut ids: HashSet<String> = HashSet::new();
    let mut chaves: HashSet<String> = HashSet::new();
    for existente in listar_mp3(destino)? {
        if let Some(identidade) = ler_identidade(Path::new(&existente)) {
            ids.extend(identidade.id);
            chaves.extend(identidade.chave);
        }
    }

    let mut duplicadas = Vec::new();
    let mut vistos_ids: HashMap<String, usize> = HashMap::new();
    let mut vistas_chaves: HashMap<String, usize> = HashMap::new();
    for (indice, caminho) in arquivos.iter().enumerate() {
        let hash = hash_arquivo(caminho).map_err(|e| format!("não foi possível ler {}: {e}", caminho.display()))?;
        let chave = ler_identidade(caminho).and_then(|i| i.chave);

        let motivo = if ids.contains(&hash) {
            Some("já convertida (mesmo arquivo)".to_string())
        } else if chave.as_ref().is_some_and(|c| chaves.contains(c)) {
            Some("já existe no destino (mesmo artista e título)".to_string())
        } else if let Some(primeiro) = vistos_ids.get(&hash) {
            Some(format!("repetida na seleção (igual ao item {})", primeiro + 1))
        } else {
            chave
                .as_ref()
                .and_then(|c| vistas_chaves.get(c))
                .map(|primeiro| format!("repetida na seleção (mesmo artista e título do item {})", primeiro + 1))
        };

        match motivo {
            Some(motivo) => duplicadas.push(Duplicada { indice, motivo }),
            None => {
                vistos_ids.insert(hash, indice);
                if let Some(c) = chave {
                    vistas_chaves.insert(c, indice);
                }
            }
        }
    }
    Ok(Analise { duplicadas, proxima_pasta })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::conversor::{executar, Opcoes};
    use crate::plano::planejar;
    use std::fs;
    use std::process::Command;
    use std::sync::atomic::AtomicBool;

    fn gerar(caminho: &Path, frequencia: u32, artista: &str, titulo: &str) {
        let ok = Command::new("ffmpeg")
            .args(["-nostdin", "-y", "-loglevel", "error", "-f", "lavfi"])
            .arg("-i")
            .arg(format!("sine=frequency={frequencia}:duration=1"))
            .arg("-metadata")
            .arg(format!("artist={artista}"))
            .arg("-metadata")
            .arg(format!("title={titulo}"))
            .args(["-c:a", "libmp3lame"])
            .arg(caminho)
            .status()
            .unwrap()
            .success();
        assert!(ok);
    }

    #[test]
    fn reconhece_duplicadas_por_id_e_por_artista_e_titulo() {
        let base = std::env::temp_dir().join(format!("etios-catalogo-{}", std::process::id()));
        let origem = base.join("origem");
        let destino = base.join("destino");
        fs::create_dir_all(&origem).unwrap();
        fs::create_dir_all(destino.join("001")).unwrap();

        let original = origem.join("a.mp3");
        gerar(&original, 440, "Artista", "Musica Um");
        let tarefas = planejar(&[original.clone()], &destino, 200, 2);
        executar(tarefas, &destino, &Opcoes { manter_tags: true }, &AtomicBool::new(false), &|_| {}).unwrap();

        // Mesmo arquivo: reconhecido pelo ETIOS_ID gravado na conversão.
        let mesmo = origem.join("copia.mp3");
        fs::copy(&original, &mesmo).unwrap();
        // Outro download da mesma música (conteúdo diferente, mesmas tags).
        let outro_download = origem.join("b.mp3");
        gerar(&outro_download, 880, "Artista", "Musica Um");
        // Música realmente nova.
        let nova = origem.join("c.mp3");
        gerar(&nova, 660, "Artista", "Musica Dois");

        let analise = analisar(&[mesmo, outro_download, nova], &destino, 3).unwrap();
        let achadas: Vec<(usize, &str)> = analise.duplicadas.iter().map(|d| (d.indice, d.motivo.as_str())).collect();
        assert_eq!(achadas.len(), 2, "{achadas:?}");
        assert_eq!(achadas[0].0, 0);
        assert!(achadas[0].1.contains("mesmo arquivo"));
        assert_eq!(achadas[1].0, 1);
        assert!(achadas[1].1.contains("artista e título"));
        assert_eq!(analise.proxima_pasta, 3);
        fs::remove_dir_all(&base).unwrap();
    }
}
