# AGENTS.md

Guia para agentes de IA (e pessoas) que trabalham neste repositório.

## O que é

App desktop Tauri 2 (Rust + React/TypeScript) que converte MP3 para o formato
que o som antigo do Toyota Etios lê (MP3 192 kbps CBR, 44,1 kHz, estéreo, nomes
ASCII, pastas numeradas, FAT32) e grava no pendrive. Veja o `README.md` para o
uso.

## Comandos

```bash
make ffmpeg                  # uma vez: baixa o ffmpeg estático (sidecar do Tauri)
make app-dev                 # abre o app em desenvolvimento
make test                    # cargo test + pnpm build
make captura                 # regera docs/captura.png (README); dados de exemplo, nunca reais
cd src-tauri && cargo test   # só o backend (precisa de ffmpeg e ffprobe no PATH)
pnpm build                   # typecheck + build do frontend
```

Sem o binário em `src-tauri/binaries/ffmpeg-<triple>` o `tauri-build` falha,
inclusive no `cargo test`. Ele não é versionado.

## Estrutura

| Caminho | Responsabilidade |
|---|---|
| `src-tauri/src/plano.rs` | limpeza de nomes, planejamento de pastas e nomes finais |
| `src-tauri/src/conversor.rs` | conversão paralela, gravação na ordem, `sync`, localização do ffmpeg |
| `src-tauri/src/catalogo.rs` | hash SHA-256, leitura de tags ID3, detecção de duplicadas |
| `src-tauri/src/pendrive.rs` | desmonta, ordena (`fatsort`) e monta o pendrive |
| `src-tauri/src/lib.rs` | comandos Tauri e validação de entrada |
| `src/App.tsx` | interface inteira (tela única) |

## Regras do domínio (não quebre)

- **Formato do carro:** `-c:a libmp3lame -b:a 192k -ar 44100 -ac 2`, sem capa
  (`-vn`). Não troque por VBR nem por outra taxa.
- **Ordem de reprodução:** o carro toca na ordem das entradas do FAT32, não em
  ordem alfabética. Por isso a conversão é paralela, mas a gravação final é
  **sequencial na ordem da lista** (`conversor::executar`).
- **Nunca sobrescrever nem misturar:** nomes repetidos ganham `_2`, `_3`; com
  divisão em pastas, o app cria pastas novas depois da maior já existente
  (`plano::proxima_pasta`).
- **`ETIOS_ID`:** tag ID3 (TXXX) com o SHA-256 do arquivo de origem. A detecção
  de duplicadas também usa artista + título normalizados, porque músicas
  convertidas antes do `ETIOS_ID` não têm a tag.
- **Ordenar pendrive** grava direto no dispositivo. `pendrive::validar_alvo`
  só aceita FAT/exFAT **removível**: o `/boot/efi` do computador também é vfat.
  Não afrouxe essa trava. O app nunca roda como root; usa `pkexec`.
- **ffmpeg:** o app procura o binário ao lado do executável e cai para o `PATH`.
  Sempre `-nostdin` e `-y`, para o processo nunca esperar entrada.

## Convenções

- Código e comentários em **português**, nomes de domínio em português
  (`tarefa`, `destino`, `lote`). Comentários só onde o código não explica
  (regra de negócio, decisão não óbvia, workaround).
- Código simples e explícito; sem abstração prematura.
- Valide entrada na borda (`lib.rs`); dentro do domínio, confie no que foi
  validado. Erros voltam como `Result<_, String>` com mensagem clara, sem
  expor detalhes internos.
- Todo botão, input, checkbox e container relevante do frontend leva
  `data-testid` em kebab-case no formato `contexto-elemento-acao`
  (`conversor-converter-button`). Itens repetidos usam o mesmo valor. Não
  renomeie um existente sem atualizar os testes que o usam.
- Commits no padrão Conventional Commits, em português, no presente
  (`feat(conversor): adiciona cancelamento`).

## Testes

- A lógica pura (`plano.rs`) tem testes unitários. `conversor.rs` e
  `catalogo.rs` têm testes de integração que geram MP3 de 1 segundo com o
  ffmpeg em diretório temporário.
- **Nenhum teste pode tocar em pendrive nem em pasta fora do diretório
  temporário.** Escreva o teste antes de mudar uma regra do domínio.
- Não há testes automatizados da interface ainda; para mudanças visuais, rode
  `make app-dev` e confira na janela.

## Não faça

- Não versione o binário do ffmpeg (GPLv3) nem arquivos de música.
- Não adicione download de áudio de streaming (Spotify, YouTube etc.): o projeto
  converte arquivos que o usuário já tem.
- Não coloque caminhos, nomes ou e-mails pessoais em código, testes ou docs.
