use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Uma conversão já planejada: de onde lê e onde o arquivo final vai ficar.
#[derive(Debug, Clone)]
pub struct Tarefa {
    pub entrada: PathBuf,
    pub pasta: PathBuf,
    pub saida: PathBuf,
}

/// Deixa o nome seguro para FAT32 e para o som do carro: só ASCII,
/// sem espaços nem caracteres especiais (mesmo papel do `detox` no script antigo).
pub fn limpar_nome(nome: &str) -> String {
    let ascii = deunicode::deunicode(nome);
    let mut saida = String::with_capacity(ascii.len());
    for c in ascii.chars() {
        if c.is_ascii_alphanumeric() || c == '-' || c == '.' {
            saida.push(c);
        } else if !saida.ends_with('_') {
            saida.push('_');
        }
    }
    let limpo = saida.trim_matches(|c| c == '_' || c == '.');
    if limpo.is_empty() {
        "faixa".to_string()
    } else {
        limpo.chars().take(100).collect()
    }
}

/// Primeira pasta numerada livre no destino: maior `NNN` existente + 1.
/// Assim a conversão nunca grava dentro de uma pasta que já tem músicas.
pub fn proxima_pasta(destino: &Path) -> usize {
    let maior = std::fs::read_dir(destino)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let nome = e.file_name().to_string_lossy().into_owned();
            if nome.len() >= 3 && nome.bytes().all(|b| b.is_ascii_digit()) { nome.parse::<usize>().ok() } else { None }
        })
        .max();
    maior.map_or(1, |m| m + 1)
}

/// Decide, de forma determinística e antes de converter, a pasta e o nome final
/// de cada arquivo. `lote` = máximo de arquivos por pasta numerada (001, 002...);
/// 0 grava tudo direto em `destino`. `primeira_pasta` é o número da primeira
/// pasta criada (veja `proxima_pasta`).
///
/// Nomes repetidos ganham sufixo `_2`, `_3`... e nunca sobrescrevem arquivo
/// existente. A comparação ignora maiúsculas porque o FAT32 também ignora.
pub fn planejar(entradas: &[PathBuf], destino: &Path, lote: usize, primeira_pasta: usize) -> Vec<Tarefa> {
    let mut usados: HashSet<String> = HashSet::new();
    let mut tarefas = Vec::with_capacity(entradas.len());

    for (indice, entrada) in entradas.iter().enumerate() {
        let pasta = if lote == 0 {
            destino.to_path_buf()
        } else {
            destino.join(format!("{:03}", primeira_pasta + indice / lote))
        };
        let base = limpar_nome(&entrada.file_stem().unwrap_or_default().to_string_lossy());

        let mut n = 1;
        let saida = loop {
            let nome = if n == 1 {
                format!("{base}.mp3")
            } else {
                format!("{base}_{n}.mp3")
            };
            let candidato = pasta.join(nome);
            let chave = candidato.to_string_lossy().to_lowercase();
            if !usados.contains(&chave) && !candidato.exists() {
                usados.insert(chave);
                break candidato;
            }
            n += 1;
        };

        tarefas.push(Tarefa {
            entrada: entrada.clone(),
            pasta,
            saida,
        });
    }
    tarefas
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn limpa_acentos_espacos_e_simbolos() {
        assert_eq!(limpar_nome("Coração Selvagem (ao vivo)"), "Coracao_Selvagem_ao_vivo");
        assert_eq!(limpar_nome("  01 - Intro!!  "), "01_-_Intro");
    }

    #[test]
    fn nome_vazio_vira_faixa() {
        assert_eq!(limpar_nome("???"), "faixa");
    }

    #[test]
    fn divide_em_pastas_numeradas_pelo_lote() {
        let entradas: Vec<PathBuf> = (0..5).map(|i| PathBuf::from(format!("/m/{i}.mp3"))).collect();
        let t = planejar(&entradas, Path::new("/nao/existe/destino"), 2, 1);
        let pastas: Vec<_> = t
            .iter()
            .map(|x| x.pasta.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(pastas, ["001", "001", "002", "002", "003"]);
    }

    #[test]
    fn pastas_comecam_depois_da_ultima_existente() {
        let t = std::env::temp_dir().join(format!("etios-pastas-{}", std::process::id()));
        for nome in ["001", "007", "HPSCANS", "System Volume Information", "12"] {
            std::fs::create_dir_all(t.join(nome)).unwrap();
        }
        assert_eq!(proxima_pasta(&t), 8);
        let entradas: Vec<PathBuf> = (0..3).map(|i| PathBuf::from(format!("/m/{i}.mp3"))).collect();
        let tarefas = planejar(&entradas, &t, 2, 8);
        assert!(tarefas[0].pasta.ends_with("008") && tarefas[2].pasta.ends_with("009"));
        std::fs::remove_dir_all(&t).unwrap();
        assert_eq!(proxima_pasta(&t), 1);
    }

    #[test]
    fn lote_zero_nao_cria_subpastas() {
        let entradas = vec![PathBuf::from("/m/a.mp3")];
        let t = planejar(&entradas, Path::new("/nao/existe/destino"), 0, 1);
        assert_eq!(t[0].saida, Path::new("/nao/existe/destino/a.mp3"));
    }

    #[test]
    fn nomes_repetidos_nao_colidem() {
        let entradas = vec![
            PathBuf::from("/album1/Intro.mp3"),
            PathBuf::from("/album2/intro.mp3"),
            PathBuf::from("/album3/INTRO.mp3"),
        ];
        let t = planejar(&entradas, Path::new("/nao/existe/destino"), 0, 1);
        let nomes: Vec<_> = t
            .iter()
            .map(|x| x.saida.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(nomes, ["Intro.mp3", "intro_2.mp3", "INTRO_3.mp3"]);
    }
}
