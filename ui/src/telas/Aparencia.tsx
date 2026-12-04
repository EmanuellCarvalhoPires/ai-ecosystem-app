import { useCallback, useEffect, useState } from "react";
import { FolderOpen, Monitor, Moon, Pencil, RefreshCw, Sun, Trash2, Upload } from "lucide-react";
import {
  abrirPastaTrechos,
  definirAparencia,
  escolherPasta,
  exportarTema,
  instalarTema,
  lerAparencia,
  listarTemas,
  listarTrechos,
  mensagemDeErro,
  removerTema,
  type AparenciaAtiva,
  type ListaTemas,
  type ModoTema,
  type OrigemTema,
  type TemaListado,
  type Trecho,
} from "../api";
import { aplicarAparencia } from "../tema/aplicar";
import { ScreenHeader } from "../componentes/ScreenHeader";
import { EditorTema } from "./EditorTema";

const MODOS: { valor: ModoTema; rotulo: string; icone: typeof Sun }[] = [
  { valor: "sistema", rotulo: "Sistema", icone: Monitor },
  { valor: "claro", rotulo: "Claro", icone: Sun },
  { valor: "escuro", rotulo: "Escuro", icone: Moon },
];

const ROTULO_ORIGEM: Record<OrigemTema, string> = {
  padrao: "Padrão",
  incluido: "Incluído",
  instalado: "Instalado",
};

const TEMPO_CONFIRMACAO_MS = 5000;

function Amostras({ cores }: { cores: string[] }) {
  return (
    <>
      {cores
        .filter((c) => c !== "")
        .map((cor, i) => (
          <span key={`${cor}-${i}`} className="amostra" style={{ background: cor }} />
        ))}
    </>
  );
}

export function Aparencia() {
  const [lista, setLista] = useState<ListaTemas | null>(null);
  const [ativa, setAtiva] = useState<AparenciaAtiva | null>(null);
  const [trechos, setTrechos] = useState<Trecho[]>([]);
  const [erro, setErro] = useState<string | null>(null);
  const [aviso, setAviso] = useState<string | null>(null);
  const [editando, setEditando] = useState<string | null>(null);
  const [confirmandoRemocao, setConfirmandoRemocao] = useState<string | null>(null);
  const [ocupado, setOcupado] = useState(false);

  const carregar = useCallback(async () => {
    try {
      const [temas, atual, lidos] = await Promise.all([listarTemas(), lerAparencia(), listarTrechos()]);
      setLista(temas);
      setAtiva(atual);
      setTrechos(lidos);
      setErro(null);
    } catch (e) {
      setErro(mensagemDeErro(e));
    }
  }, []);

  useEffect(() => {
    void carregar();
  }, [carregar]);

  useEffect(() => {
    if (confirmandoRemocao === null) return;
    const temporizador = window.setTimeout(() => setConfirmandoRemocao(null), TEMPO_CONFIRMACAO_MS);
    return () => window.clearTimeout(temporizador);
  }, [confirmandoRemocao]);

  /** Roda uma ação com os botões desabilitados e mostra o erro, se houver. */
  async function executar(acao: () => Promise<void>) {
    setOcupado(true);
    setErro(null);
    try {
      await acao();
    } catch (e) {
      setErro(mensagemDeErro(e));
    } finally {
      setOcupado(false);
    }
  }

  async function aplicarEscolha(nova: AparenciaAtiva["aparencia"]) {
    const resposta = await definirAparencia(nova);
    aplicarAparencia(resposta);
    setAtiva(resposta);
  }

  async function escolherModo(modo: ModoTema) {
    if (!ativa) return;
    const base = ativa.aparencia;
    await executar(async () => {
      setAviso(null);
      await aplicarEscolha({ ...base, modo });
    });
  }

  async function usarTema(id: string) {
    if (!ativa) return;
    const base = ativa.aparencia;
    await executar(async () => {
      setAviso(null);
      await aplicarEscolha({ ...base, tema: id });
      await carregar();
    });
  }

  async function exportar(tema: TemaListado) {
    await executar(async () => {
      setAviso(null);
      const pasta = await escolherPasta("Escolha onde salvar o tema");
      if (pasta === null) return;
      const caminho = await exportarTema(tema.id, pasta);
      setAviso(`Tema exportado para ${caminho}.`);
    });
  }

  async function remover(tema: TemaListado) {
    if (confirmandoRemocao !== tema.id) {
      setConfirmandoRemocao(tema.id);
      return;
    }
    setConfirmandoRemocao(null);
    await executar(async () => {
      setAviso(null);
      const resposta = await removerTema(tema.id);
      aplicarAparencia(resposta);
      await carregar();
      setAviso("Tema removido.");
    });
  }

  async function instalar() {
    await executar(async () => {
      setAviso(null);
      const pasta = await escolherPasta("Escolha a pasta do tema (com manifest.json e theme.css)");
      if (pasta === null) return;
      const tema = await instalarTema(pasta);
      await carregar();
      setAviso(`Tema "${tema.manifesto.nome}" instalado.`);
    });
  }

  async function alternarTrecho(trecho: Trecho, ligar: boolean) {
    if (!ativa) return;
    const base = ativa.aparencia;
    const outros = base.trechos_ativos.filter((n) => n !== trecho.nome);
    const trechosAtivos = ligar ? [...outros, trecho.nome] : outros;
    await executar(async () => {
      setAviso(null);
      await aplicarEscolha({ ...base, trechos_ativos: trechosAtivos });
      await carregar();
    });
  }

  async function recarregar() {
    await executar(async () => {
      setAviso(null);
      await carregar();
      aplicarAparencia(await lerAparencia());
    });
  }

  async function abrirPasta() {
    await executar(async () => {
      await abrirPastaTrechos();
    });
  }

  if (editando !== null) {
    return (
      <EditorTema
        idOrigem={editando}
        aoFechar={() => setEditando(null)}
        aoSalvar={(t) => {
          setEditando(null);
          setAviso(`Tema "${t.manifesto.nome}" salvo. Clique em Usar para ativá-lo.`);
          void carregar();
        }}
      />
    );
  }

  const modoAtual = ativa?.aparencia.modo ?? null;
  const temaAtual = ativa?.aparencia.tema ?? null;

  return (
    <div className="tela-estrutura-fixa">
      <ScreenHeader
        titulo="Aparência"
        meta="Escolha o tema, o modo claro ou escuro e os trechos CSS do app."
      />
      <div className="tela-estrutura-corpo-leitura">

      {erro && (
        <p className="erro" role="alert">
          {erro}
        </p>
      )}
      {aviso && (
        <p className="texto-sucesso" role="status">
          {aviso}
        </p>
      )}

      <section className="secao">
        <h2>Modo</h2>
        <div className="segmentado" role="group" aria-label="Modo do tema">
          {MODOS.map(({ valor, rotulo, icone: Icone }) => (
            <button
              key={valor}
              type="button"
              aria-pressed={modoAtual === valor}
              disabled={ocupado || ativa === null}
              onClick={() => void escolherModo(valor)}
            >
              <Icone className="icone-sm" aria-hidden />
              {rotulo}
            </button>
          ))}
        </div>
      </section>

      <section className="secao">
        <h2>Temas</h2>
        {lista === null && erro === null && <p className="legenda">Carregando...</p>}
        {lista !== null && (
          <div className="lista-temas">
            {lista.temas.map((tema) => {
              const emUso = tema.id === temaAtual;
              const instalado = tema.origem === "instalado";
              const confirmando = confirmandoRemocao === tema.id;
              return (
                <div key={tema.id} className={emUso ? "cartao-tema cartao-tema-ativo" : "cartao-tema"}>
                  <div className="amostras">
                    <Amostras cores={tema.amostra_claro} />
                    <Amostras cores={tema.amostra_escuro} />
                  </div>
                  <div>
                    <strong>{tema.manifesto.nome}</strong>
                    <div className="selo-origem">
                      {ROTULO_ORIGEM[tema.origem]}
                      {emUso ? " · em uso" : ""}
                    </div>
                  </div>
                  {tema.manifesto.descricao !== "" && <p className="legenda">{tema.manifesto.descricao}</p>}
                  <div className="linha-botoes">
                    {!emUso && (
                      <button
                        className="botao"
                        type="button"
                        disabled={ocupado}
                        onClick={() => void usarTema(tema.id)}
                      >
                        Usar
                      </button>
                    )}
                    <button
                      className="botao"
                      type="button"
                      disabled={ocupado}
                      onClick={() => setEditando(tema.id)}
                    >
                      <Pencil className="icone-sm" aria-hidden />
                      {instalado ? "Editar" : "Editar cópia"}
                    </button>
                    <button
                      className="botao"
                      type="button"
                      disabled={ocupado}
                      onClick={() => void exportar(tema)}
                    >
                      <Upload className="icone-sm" aria-hidden />
                      Exportar
                    </button>
                    {instalado && (
                      <button
                        className="botao"
                        type="button"
                        disabled={ocupado}
                        onClick={() => void remover(tema)}
                      >
                        <Trash2 className="icone-sm" aria-hidden />
                        {confirmando ? "Confirmar remoção" : "Remover"}
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
        <div className="linha-botoes">
          <button className="botao" type="button" disabled={ocupado} onClick={() => void instalar()}>
            <FolderOpen className="icone-sm" aria-hidden />
            Instalar tema de uma pasta
          </button>
        </div>
        {lista !== null && lista.ignorados.length > 0 && (
          <div className="aviso">
            <p>Temas com problema:</p>
            {lista.ignorados.map((item) => (
              <p key={item.pasta} className="legenda">
                {item.pasta}: {item.motivo}
              </p>
            ))}
          </div>
        )}
      </section>

      <section className="secao">
        <h2>Trechos CSS</h2>
        <p className="legenda">
          Arquivos .css soltos que ajustam um detalhe sem trocar o tema. Ficam na pasta de trechos do app.
        </p>
        {trechos.length === 0 ? (
          <p className="legenda">Nenhum trecho na pasta.</p>
        ) : (
          <div className="lista-trechos">
            {trechos.map((trecho) => (
              <div key={trecho.nome} className="linha-trecho">
                <input
                  type="checkbox"
                  aria-label={`Ativar o trecho ${trecho.nome}`}
                  checked={trecho.ativo}
                  disabled={ocupado || trecho.erro !== null || ativa === null}
                  onChange={(e) => void alternarTrecho(trecho, e.target.checked)}
                />
                <span className="mono">{trecho.nome}</span>
                <span className="legenda">{(trecho.tamanho_bytes / 1024).toFixed(1)} KB</span>
                {trecho.erro !== null && <span className="erro">{trecho.erro}</span>}
              </div>
            ))}
          </div>
        )}
        <div className="linha-botoes">
          <button className="botao" type="button" disabled={ocupado} onClick={() => void abrirPasta()}>
            <FolderOpen className="icone-sm" aria-hidden />
            Abrir pasta de trechos
          </button>
          <button className="botao" type="button" disabled={ocupado} onClick={() => void recarregar()}>
            <RefreshCw className="icone-sm" aria-hidden />
            Recarregar
          </button>
        </div>
      </section>
      </div>
    </div>
  );
}
