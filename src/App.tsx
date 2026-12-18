import { useEffect, useMemo, useState } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";
import { ask, open } from "@tauri-apps/plugin-dialog";
import "./App.css";

type Situacao = "pendente" | "convertendo" | "ok" | "erro" | "pulada";

interface Arquivo {
  caminho: string;
  situacao: Situacao;
  erro?: string;
}

type Evento =
  | { tipo: "convertendo"; indice: number }
  | { tipo: "concluido"; indice: number; saida: string }
  | { tipo: "falhou"; indice: number; erro: string }
  | { tipo: "finalizado"; ok: number; falhas: number; cancelado: boolean };

interface Analise {
  duplicadas: { indice: number; motivo: string }[];
  proximaPasta: number;
}

const nomeDoArquivo = (caminho: string) => caminho.split("/").pop() ?? caminho;

function App() {
  const [arquivos, setArquivos] = useState<Arquivo[]>([]);
  const [destino, setDestino] = useState("");
  const [lote, setLote] = useState(200);
  const [manterTags, setManterTags] = useState(true);
  const [convertendo, setConvertendo] = useState(false);
  const [incluirDuplicadas, setIncluirDuplicadas] = useState(false);
  const [duplicadas, setDuplicadas] = useState<Map<number, string>>(new Map());
  const [proximaPasta, setProximaPasta] = useState<number | null>(null);
  const [ordenando, setOrdenando] = useState(false);
  const [mensagem, setMensagem] = useState("");
  const [ffmpeg, setFfmpeg] = useState<string | null>(null);
  const [erroFfmpeg, setErroFfmpeg] = useState("");

  useEffect(() => {
    invoke<string>("verificar_ffmpeg").then(setFfmpeg).catch((e) => setErroFfmpeg(String(e)));
  }, []);

  // Reanalisa duplicadas e a próxima pasta quando a lista ou o destino mudam.
  const chaveDaLista = arquivos.map((a) => a.caminho).join("\n");
  useEffect(() => {
    if (!destino || convertendo) return;
    let obsoleto = false;
    invoke<Analise>("analisar_destino", { arquivos: arquivos.map((a) => a.caminho), destino })
      .then((analise) => {
        if (obsoleto) return;
        setDuplicadas(new Map(analise.duplicadas.map((d) => [d.indice, d.motivo])));
        setProximaPasta(analise.proximaPasta);
      })
      .catch((e) => !obsoleto && setMensagem(String(e)));
    return () => {
      obsoleto = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [chaveDaLista, destino, convertendo]);

  // Índices (na lista) que serão de fato convertidos.
  const aConverter = useMemo(
    () => arquivos.map((_, i) => i).filter((i) => incluirDuplicadas || !duplicadas.has(i)),
    [arquivos, duplicadas, incluirDuplicadas],
  );
  const concluidos = useMemo(
    () => arquivos.filter((a) => a.situacao === "ok" || a.situacao === "erro").length,
    [arquivos],
  );

  function adicionar(caminhos: string[]) {
    setArquivos((atuais) => {
      const existentes = new Set(atuais.map((a) => a.caminho));
      const novos = caminhos
        .filter((c) => !existentes.has(c))
        .map((caminho): Arquivo => ({ caminho, situacao: "pendente" }));
      return [...atuais, ...novos];
    });
  }

  async function escolherArquivos() {
    const escolhidos = await open({
      multiple: true,
      filters: [{ name: "MP3", extensions: ["mp3", "MP3"] }],
    });
    if (escolhidos) adicionar(escolhidos);
  }

  async function escolherPastaDeOrigem() {
    const pasta = await open({ directory: true });
    if (!pasta) return;
    try {
      adicionar(await invoke<string[]>("listar_mp3", { pasta }));
    } catch (e) {
      setMensagem(String(e));
    }
  }

  async function escolherDestino() {
    const pasta = await open({ directory: true });
    if (pasta) setDestino(pasta);
  }

  async function ordenarPendrive() {
    const confirmado = await ask(
      "O pendrive será desmontado, reordenado (ordem numérica) e montado de novo. Será pedida a senha de administrador. Continuar?",
      { title: "Ordenar pendrive", kind: "warning" },
    );
    if (!confirmado) return;
    setMensagem("");
    setOrdenando(true);
    try {
      const montado = await invoke<string>("ordenar_pendrive", { destino });
      setMensagem(`Pendrive ordenado. ${montado}`);
    } catch (e) {
      setMensagem(String(e));
    } finally {
      setOrdenando(false);
    }
  }

  function atualizar(indice: number, mudanca: Partial<Arquivo>) {
    setArquivos((atuais) => atuais.map((a, i) => (i === indice ? { ...a, ...mudanca } : a)));
  }

  async function converter() {
    setMensagem("");
    setConvertendo(true);
    const indices = aConverter;
    setArquivos((atuais) =>
      atuais.map((a, i) => ({ ...a, situacao: indices.includes(i) ? "pendente" : "pulada", erro: undefined })),
    );

    const progresso = new Channel<Evento>();
    progresso.onmessage = (evento) => {
      switch (evento.tipo) {
        case "convertendo":
          atualizar(indices[evento.indice], { situacao: "convertendo" });
          break;
        case "concluido":
          atualizar(indices[evento.indice], { situacao: "ok" });
          break;
        case "falhou":
          atualizar(indices[evento.indice], { situacao: "erro", erro: evento.erro });
          break;
        case "finalizado":
          setMensagem(
            `${evento.cancelado ? "Cancelado. " : ""}${evento.ok} convertido(s), ${evento.falhas} com erro.`,
          );
          break;
      }
    };

    try {
      await invoke("converter", {
        pedido: { arquivos: indices.map((i) => arquivos[i].caminho), destino, lote, manterTags },
        progresso,
      });
    } catch (e) {
      setMensagem(String(e));
    } finally {
      setConvertendo(false);
    }
  }

  const podeConverter = !convertendo && !ordenando && aConverter.length > 0 && destino !== "" && ffmpeg !== null;

  return (
    <main className="container" data-testid="conversor-pagina">
      <h1>Etios Converter</h1>
      <p className="subtitulo">MP3 192 kbps CBR, 44,1 kHz, nomes sem acento: o formato que o som do carro lê.</p>

      {erroFfmpeg && (
        <p className="erro" data-testid="conversor-ffmpeg-erro">
          {erroFfmpeg}
        </p>
      )}

      <section className="barra">
        <button onClick={escolherArquivos} disabled={convertendo} data-testid="conversor-adicionar-arquivos-button">
          Adicionar MP3
        </button>
        <button onClick={escolherPastaDeOrigem} disabled={convertendo} data-testid="conversor-adicionar-pasta-button">
          Adicionar pasta
        </button>
        <button
          onClick={() => setArquivos([])}
          disabled={convertendo || arquivos.length === 0}
          data-testid="conversor-limpar-lista-button"
        >
          Limpar lista
        </button>
      </section>

      <ul className="lista" data-testid="conversor-lista">
        {arquivos.length === 0 && <li className="vazio">Nenhum arquivo selecionado.</li>}
        {arquivos.map((a, i) => (
          <li key={a.caminho} className={`item ${a.situacao}`} data-testid="conversor-lista-item" title={a.erro ?? a.caminho}>
            <span className="nome">{nomeDoArquivo(a.caminho)}</span>
            {duplicadas.has(i) && (
              <span className="duplicada" data-testid="conversor-lista-duplicada" title={duplicadas.get(i)}>
                {duplicadas.get(i)}
              </span>
            )}
            <span className="status">{a.erro ? "erro" : a.situacao}</span>
            <button
              onClick={() => setArquivos((atuais) => atuais.filter((_, j) => j !== i))}
              disabled={convertendo}
              data-testid="conversor-lista-remover-button"
              aria-label="Remover"
            >
              ×
            </button>
          </li>
        ))}
      </ul>

      <section className="opcoes">
        <div className="linha">
          <button onClick={escolherDestino} disabled={convertendo} data-testid="conversor-destino-button">
            Escolher destino
          </button>
          <button
            onClick={ordenarPendrive}
            disabled={convertendo || ordenando || destino === ""}
            data-testid="conversor-ordenar-pendrive-button"
          >
            {ordenando ? "Ordenando..." : "Ordenar pendrive"}
          </button>
          <span className="destino" data-testid="conversor-destino-caminho">
            {destino || "nenhuma pasta escolhida"}
          </span>
        </div>
        <label>
          Arquivos por pasta (0 = sem subpastas)
          <input
            type="number"
            min={0}
            value={lote}
            onChange={(e) => setLote(Math.max(0, Number(e.target.value) || 0))}
            disabled={convertendo}
            data-testid="conversor-lote-input"
          />
        </label>
        {destino && lote > 0 && proximaPasta !== null && (
          <p className="dica" data-testid="conversor-proxima-pasta">
            Novas pastas a partir de {String(proximaPasta).padStart(3, "0")}; as existentes não são alteradas.
          </p>
        )}
        <label className="check">
          <input
            type="checkbox"
            checked={incluirDuplicadas}
            onChange={(e) => setIncluirDuplicadas(e.target.checked)}
            disabled={convertendo}
            data-testid="conversor-incluir-duplicadas-checkbox"
          />
          Converter também as duplicadas ({duplicadas.size})
        </label>
        <label className="check">
          <input
            type="checkbox"
            checked={manterTags}
            onChange={(e) => setManterTags(e.target.checked)}
            disabled={convertendo}
            data-testid="conversor-manter-tags-checkbox"
          />
          Manter título e artista (a capa sempre é removida)
        </label>
      </section>

      <section className="barra">
        <button className="primario" onClick={converter} disabled={!podeConverter} data-testid="conversor-converter-button">
          Converter {aConverter.length > 0 && `(${aConverter.length})`}
        </button>
        {convertendo && (
          <button onClick={() => invoke("cancelar_conversao")} data-testid="conversor-cancelar-button">
            Cancelar
          </button>
        )}
        {(convertendo || concluidos > 0) && (
          <span data-testid="conversor-progresso">
            {concluidos}/{aConverter.length}
          </span>
        )}
      </section>

      {mensagem && (
        <p className="mensagem" data-testid="conversor-mensagem">
          {mensagem}
        </p>
      )}
    </main>
  );
}

export default App;
