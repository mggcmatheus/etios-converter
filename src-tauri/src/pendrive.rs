use std::path::Path;
use std::process::Command;

/// Só reordena FAT em dispositivo removível. A trava existe porque o
/// `/boot/efi` do computador também é vfat e o `fatsort` grava direto no disco.
fn validar_alvo(fstype: &str, removivel: bool) -> Result<(), String> {
    if !matches!(fstype, "vfat" | "exfat") {
        return Err(format!("o destino está em um sistema de arquivos {fstype}; só FAT32/exFAT pode ser ordenado"));
    }
    if !removivel {
        return Err("o destino não está em um dispositivo removível; por segurança só pendrives são ordenados".into());
    }
    Ok(())
}

fn saida(cmd: &mut Command, descricao: &str) -> Result<String, String> {
    let resultado = cmd.output().map_err(|e| format!("{descricao}: não foi possível executar ({e})"))?;
    if !resultado.status.success() {
        let erro = String::from_utf8_lossy(&resultado.stderr);
        return Err(format!("{descricao}: {}", erro.trim()));
    }
    Ok(String::from_utf8_lossy(&resultado.stdout).trim().to_string())
}

/// Desmonta o pendrive, reordena as entradas do FAT (a ordem em que o som do
/// carro toca) e monta de novo. Devolve o ponto de montagem final.
pub fn ordenar(destino: &Path) -> Result<String, String> {
    let origem = saida(
        Command::new("findmnt").args(["-n", "-o", "SOURCE,FSTYPE", "--target"]).arg(destino),
        "findmnt",
    )?;
    let mut campos = origem.split_whitespace();
    let (Some(dispositivo), Some(fstype)) = (campos.next(), campos.next()) else {
        return Err("não foi possível descobrir o dispositivo do destino".into());
    };
    if !dispositivo.starts_with("/dev/") {
        return Err(format!("o destino não está em um dispositivo de bloco ({dispositivo})"));
    }

    let disco = saida(Command::new("lsblk").args(["-no", "PKNAME", dispositivo]), "lsblk")?;
    let disco = if disco.is_empty() { dispositivo.trim_start_matches("/dev/").to_string() } else { disco };
    let removivel = std::fs::read_to_string(format!("/sys/block/{disco}/removable"))
        .map_err(|e| format!("não foi possível ler se {disco} é removível: {e}"))?
        .trim()
        == "1";
    validar_alvo(fstype, removivel)?;

    saida(Command::new("udisksctl").args(["unmount", "-b", dispositivo]), "desmontar o pendrive")?;
    // pkexec abre o pedido de senha do sistema; o app nunca roda como root.
    let ordenacao = saida(
        Command::new("pkexec").args(["fatsort", "-c", "-n", dispositivo]),
        "fatsort (instalado? `sudo pacman -S fatsort`)",
    );
    // Sempre remonta, mesmo se a ordenação falhou, para não deixar o pendrive sumido.
    let montagem = saida(Command::new("udisksctl").args(["mount", "-b", dispositivo]), "montar o pendrive");

    ordenacao?;
    montagem
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn aceita_fat_removivel() {
        assert!(validar_alvo("vfat", true).is_ok());
        assert!(validar_alvo("exfat", true).is_ok());
    }

    #[test]
    fn recusa_disco_fixo_mesmo_sendo_vfat() {
        assert!(validar_alvo("vfat", false).is_err());
    }

    #[test]
    fn recusa_outros_sistemas_de_arquivos() {
        assert!(validar_alvo("ext4", true).is_err());
        assert!(validar_alvo("ntfs", true).is_err());
    }
}
