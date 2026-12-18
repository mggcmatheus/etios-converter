# Etios Converter

[![CI](https://github.com/mggcmatheus/etios-converter/actions/workflows/ci.yml/badge.svg)](https://github.com/mggcmatheus/etios-converter/actions/workflows/ci.yml)

App desktop (Tauri + React) que converte MP3 para o formato que o som antigo do
Toyota Etios consegue ler, e grava direto no pendrive.

Substitui o script `etios_convert.sh`, com interface para escolher vários
arquivos (ou uma pasta inteira) e converter tudo de uma vez.

![Etios Converter convertendo uma lista de músicas](docs/captura.png)

*A captura usa dados de exemplo; a duplicada aparece em amarelo e é pulada.*

## Formato aceito pelo carro

| Característica | Valor |
|---|---|
| Codec | MP3 de verdade (MPEG-1 Layer III, `libmp3lame`) |
| Bitrate | 192 kbps CBR |
| Amostragem | 44.100 Hz, estéreo |
| Nomes de arquivo | Só ASCII, sem acento nem espaço (`_`) |
| Pastas | Numeradas (`001`, `002`, ...) |
| Sistema de arquivos | FAT32 |

Arquivos de sites de download costumam ter extensão `.mp3`, mas por dentro são
AAC, Opus, VBR ou 48 kHz, e o carro não toca. O app reencoda tudo.

## Como usar

1. **Adicionar MP3** (vários arquivos) ou **Adicionar pasta** (varre as subpastas).
2. **Escolher destino**: normalmente o pendrive.
3. Ajuste **arquivos por pasta** (padrão 200; `0` grava tudo direto no destino).
4. **Converter**. Cada arquivo mostra o status; dá para cancelar.

### Não mistura com o que já existe

Com divisão em pastas, o app cria sempre pastas **novas**, a partir da maior
numeração existente no destino + 1 (se há `001` a `007`, começa em `008`).
Nunca grava dentro de uma pasta que já tem músicas e nunca sobrescreve arquivo:
nomes repetidos ganham `_2`, `_3`...

### Identificação e duplicadas

Cada MP3 convertido recebe a tag ID3 `ETIOS_ID` com o SHA-256 do arquivo
original, além de título, artista e álbum (a capa é sempre removida). O carro
ignora a tag extra; no PC ela serve para reconhecer a música.

Ao escolher o destino, o app compara a lista com o que já está lá e marca como
duplicada a música que:

- tem o mesmo `ETIOS_ID` (o mesmo arquivo já foi convertido);
- tem o mesmo artista e título normalizados (cobre músicas convertidas antes
  do `ETIOS_ID` existir e o mesmo som baixado de outra fonte);
- aparece mais de uma vez na própria seleção.

Duplicadas são puladas por padrão; há uma opção para convertê-las mesmo assim.

Para ver a tag de um arquivo no PC:

```bash
ffprobe -v error -show_entries format_tags -of default=nw=1 arquivo.mp3
```

### Ordem de reprodução

O carro toca na **ordem das entradas do FAT32** (ordem de criação), não em
ordem alfabética, tanto para as pastas quanto para as músicas. O app converte
em paralelo, mas grava os arquivos na ordem da lista para que a ordem dentro da
pasta seja a que você vê na tela.

O botão **Ordenar pendrive** reordena as entradas do FAT em ordem numérica
(`fatsort -c -n`): desmonta o pendrive, pede a senha de administrador
(`pkexec`), ordena e monta de novo. Só aceita destino em dispositivo removível
com FAT32/exFAT, e exige o `fatsort` instalado (`sudo pacman -S fatsort`).
Faça isso depois de converter, porque pastas novas podem cair em qualquer
posição livre do FAT. Vale manter um backup antes.

A ordem das **pastas** na raiz depende de como o pendrive foi montado ao longo
do tempo. Para ver a ordem real:

```bash
ls -U1 /run/media/$USER/TOYOTA
```

## Desenvolvimento

Requisitos: Rust, Node 20+, pnpm e as dependências do Tauri para Linux
(`webkit2gtk-4.1`).

```bash
pnpm install
scripts/baixar-ffmpeg.sh   # uma vez: baixa o ffmpeg embutido
pnpm tauri dev
```

### ffmpeg embutido

O app empacota um ffmpeg estático como *sidecar* do Tauri
(`src-tauri/binaries/ffmpeg-<triple>`). O binário não vai para o git: o
`scripts/baixar-ffmpeg.sh` baixa o build estático de johnvansickle.com,
confere o MD5 e instala com o nome certo. Sem ele o build do Tauri falha.
Em tempo de execução o app procura o `ffmpeg` ao lado do executável e, se não
achar, usa o do `PATH`.

O build estático é GPLv3 (`src-tauri/binaries/GPLv3.txt`); ao distribuir o
app, a licença do ffmpeg precisa acompanhar o binário.

Por enquanto só há o alvo `x86_64-unknown-linux-gnu`.

### Testes

```bash
cd src-tauri && cargo test   # usa ffmpeg/ffprobe do PATH
pnpm build                   # typecheck + build do frontend
```

Os testes de integração geram MP3 de 1 segundo em diretório temporário,
convertem, e conferem codec, taxa, bitrate, pastas, nomes e detecção de
duplicadas. Nenhum teste toca no pendrive.

### Estrutura

| Arquivo | Responsabilidade |
|---|---|
| `src-tauri/src/plano.rs` | limpeza de nomes, pastas numeradas, nomes sem colisão |
| `src-tauri/src/conversor.rs` | conversão paralela com ffmpeg, gravação em ordem, `sync` |
| `src-tauri/src/catalogo.rs` | hash, leitura de tags e detecção de duplicadas |
| `src-tauri/src/lib.rs` | comandos Tauri e validação na borda |
| `src/App.tsx` | interface (todos os elementos com `data-testid`) |

## Limitações

- O progresso é por arquivo, não por porcentagem dentro do arquivo.
- Cancelar espera as conversões em andamento terminarem.
- O `sync` final só roda em Linux.
- Só converte MP3 de entrada (FLAC, M4A etc. ainda não).

## Licença

MIT, veja `LICENSE`. O ffmpeg embutido tem licença própria (GPLv3) e não faz
parte deste repositório.
