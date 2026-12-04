import { useEffect, useMemo, useRef, useState } from "react";
import {
  CopyPlus,
  Eye,
  FileDiff,
  FolderGit2,
  History,
  Lock,
  MoreHorizontal,
  RotateCcw,
} from "lucide-react";
import {
  gitVersaoArquivoLer,
  gitVersaoArquivoRestaurar,
  gitVersaoArquivoSalvarCopia,
  gitVersoesArquivoListar,
  type CopiaLocalVersaoUi,
  type HistoricoVersaoArquivoUi,
  type VersaoArquivoGit,
} from "./apiGit";
import { definirModalAdicionarGit } from "./estadoGit";
import { Modal } from "../componentes/Modal";
import { nomeDoArquivo } from "../casca/modulos";
import { salvarAntesDeFechar } from "../editor/registroEditores";
import { avisar } from "../telas/comum/avisos";

type VersaoSelecionada =
  | { origem: "git"; item: VersaoArquivoGit }
  | { origem: "local"; item: CopiaLocalVersaoUi };

function formatarTamanho(bytes: number): string {
  const num = (v: number) => v.toLocaleString("pt-BR", { maximumFractionDigits: 1 });
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${num(bytes / 1024)} KB`;
  return `${num(bytes / (1024 * 1024))} MB`;
}

function formatarDataMs(ms: number): string {
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return "";
  return d.toLocaleString("pt-BR", {
    day: "2-digit",
    month: "2-digit",
    year: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function pastaDoCaminho(caminho: string): string {
  const idx = Math.max(caminho.lastIndexOf("/"), caminho.lastIndexOf("\\"));
  return idx >= 0 ? caminho.slice(0, idx) : "(raiz do cofre)";
}

/** Calcula pares lado a lado simples entre o texto da versão antiga e o texto atual. */
function montarComparacaoLadoALado(antigo: string, atual: string) {
  const a = antigo.replace(/\r\n/g, "\n").split("\n");
  const b = atual.replace(/\r\n/g, "\n").split("\n");
  const max = Math.max(a.length, b.length);
  const linhas: Array<{
    numA: number | null;
    txtA: string;
    numB: number | null;
    txtB: string;
    diferente: boolean;
  }> = [];
  for (let i = 0; i < max; i++) {
    const la = i < a.length ? a[i] : null;
    const lb = i < b.length ? b[i] : null;
    linhas.push({
      numA: la !== null ? i + 1 : null,
      txtA: la ?? "",
      numB: lb !== null ? i + 1 : null,
      txtB: lb ?? "",
      diferente: la !== lb,
    });
  }
  return linhas;
}

export function ModalHistoricoVersao({
  caminho,
  aoFechar,
  aoCadastrarRepositorio,
}: {
  caminho: string;
  aoFechar: () => void;
  aoCadastrarRepositorio?: () => void;
}) {
  const [dados, setDados] = useState<HistoricoVersaoArquivoUi | null>(null);
  const [carregando, setCarregando] = useState(true);
  const [carregandoMais, setCarregandoMais] = useState(false);
  const [erro, setErro] = useState<string | null>(null);
  const [selecionada, setSelecionada] = useState<VersaoSelecionada | null>(null);
  const [modoPrevia, setModoPrevia] = useState<"abrir" | "comparar">("abrir");
  const [conteudo, setConteudo] = useState<string | null>(null);
  const [conteudoAtual, setConteudoAtual] = useState<string>("");
  const [lendo, setLendo] = useState(false);
  const [credencialAutorizada, setCredencialAutorizada] = useState(false);
  const [menuAbertoChave, setMenuAbertoChave] = useState<string | null>(null);
  const [confirmandoRestaurar, setConfirmandoRestaurar] = useState<VersaoSelecionada | null>(null);
  const [ocupado, setOcupado] = useState(false);
  const reqLeitura = useRef(0);

  useEffect(() => {
    let vivo = true;
    setCarregando(true);
    setErro(null);
    setSelecionada(null);
    setConteudo(null);
    setCredencialAutorizada(false);
    void gitVersoesArquivoListar(caminho, 0, 50)
      .then((res) => {
        if (!vivo) return;
        setDados(res);
        if (res.versoes_git.length > 0) {
          setSelecionada({ origem: "git", item: res.versoes_git[0] });
        } else if (res.copias_locais.length > 0) {
          setSelecionada({ origem: "local", item: res.copias_locais[0] });
        }
      })
      .catch((e) => {
        if (vivo) setErro(typeof e === "string" ? e : "Não foi possível carregar o histórico de versão.");
      })
      .finally(() => {
        if (vivo) setCarregando(false);
      });
    return () => {
      vivo = false;
    };
  }, [caminho]);

  // Carrega conteúdo da versão selecionada (respeitando proteção de credencial).
  useEffect(() => {
    if (!dados || !selecionada) {
      setConteudo(null);
      return;
    }
    if (dados.protegido && !credencialAutorizada) {
      setConteudo(null);
      return;
    }
    const meu = ++reqLeitura.current;
    setLendo(true);
    setErro(null);
    void gitVersaoArquivoLer({
      caminho,
      origem: selecionada.origem,
      repositorioId: dados.repositorio_id,
      hash: selecionada.origem === "git" ? selecionada.item.hash : null,
      caminhoNaVersao: selecionada.origem === "git" ? selecionada.item.caminho_na_versao : null,
      idLocal: selecionada.origem === "local" ? selecionada.item.id : null,
    })
      .then((res) => {
        if (meu !== reqLeitura.current) return;
        setConteudo(res.conteudo);
        setConteudoAtual(res.conteudo_atual);
      })
      .catch((e) => {
        if (meu !== reqLeitura.current) return;
        setErro(typeof e === "string" ? e : "Não foi possível ler o conteúdo desta versão.");
      })
      .finally(() => {
        if (meu === reqLeitura.current) setLendo(false);
      });
  }, [caminho, dados, selecionada, credencialAutorizada]);

  async function carregarMaisVersoes() {
    if (!dados) return;
    setCarregandoMais(true);
    try {
      const pag = await gitVersoesArquivoListar(caminho, dados.versoes_git.length, 50);
      setDados({
        ...dados,
        versoes_git: [...dados.versoes_git, ...pag.versoes_git],
        tem_mais: pag.tem_mais,
      });
    } catch (e) {
      avisar(typeof e === "string" ? e : "Não foi possível carregar mais versões.", { tipo: "erro" });
    } finally {
      setCarregandoMais(false);
    }
  }

  function rotuloVersao(sel: VersaoSelecionada): string {
    return sel.origem === "git" ? sel.item.versao : `cópia local ${formatarDataMs(sel.item.momento_ms)}`;
  }

  async function executarRestauracao(alvo: VersaoSelecionada) {
    if (!dados) return;
    setOcupado(true);
    try {
      // Salva o estado atual do editor antes de sobrescrever em disco.
      await salvarAntesDeFechar(caminho);
      await gitVersaoArquivoRestaurar({
        caminho,
        origem: alvo.origem,
        repositorioId: dados.repositorio_id,
        hash: alvo.origem === "git" ? alvo.item.hash : null,
        caminhoNaVersao: alvo.origem === "git" ? alvo.item.caminho_na_versao : null,
        idLocal: alvo.origem === "local" ? alvo.item.id : null,
      });
      setConfirmandoRestaurar(null);
      avisar(
        `Versão ${rotuloVersao(alvo)} restaurada como alteração nova (nenhum commit foi criado).`,
        { tipo: "sucesso", duracaoMs: 5000 },
      );
      aoFechar();
    } catch (e) {
      avisar(typeof e === "string" ? e : "Falha ao restaurar a versão.", { tipo: "erro" });
    } finally {
      setOcupado(false);
    }
  }

  async function executarSalvarCopia(alvo: VersaoSelecionada) {
    if (!dados) return;
    setOcupado(true);
    try {
      const rotulo = alvo.origem === "git" ? alvo.item.versao : "local";
      const nomeSalvo = await gitVersaoArquivoSalvarCopia({
        caminho,
        rotuloVersao: rotulo,
        origem: alvo.origem,
        repositorioId: dados.repositorio_id,
        hash: alvo.origem === "git" ? alvo.item.hash : null,
        caminhoNaVersao: alvo.origem === "git" ? alvo.item.caminho_na_versao : null,
        idLocal: alvo.origem === "local" ? alvo.item.id : null,
      });
      avisar(`Cópia salva ao lado do arquivo: ${nomeSalvo}`, { tipo: "sucesso", duracaoMs: 5000 });
    } catch (e) {
      avisar(typeof e === "string" ? e : "Não foi possível salvar a cópia.", { tipo: "erro" });
    } finally {
      setOcupado(false);
      setMenuAbertoChave(null);
    }
  }

  const comparacao = useMemo(() => {
    if (modoPrevia !== "comparar" || conteudo === null) return [];
    return montarComparacaoLadoALado(conteudo, conteudoAtual);
  }, [modoPrevia, conteudo, conteudoAtual]);

  const ehAtualSelecionada =
    selecionada?.origem === "git" && selecionada.item.eh_atual;

  return (
    <>
      <Modal
        rotulo="Histórico de versão"
        aoFechar={() => {
          if (!ocupado) aoFechar();
        }}
        fecharNoFundo
        classeModal="git-modal-versoes"
      >
        <div className="git-versoes-cab">
          <div>
            <h2>
              <History size={18} strokeWidth={1.75} aria-hidden /> Histórico de versão ·{" "}
              <strong>{nomeDoArquivo(caminho)}</strong>
            </h2>
            <p className="git-campo-ajuda">
              {pastaDoCaminho(caminho)}
              {dados?.repositorio_nome ? ` · Repositório ${dados.repositorio_nome}` : ""}
            </p>
          </div>
          {dados?.protegido && (
            <span className="git-selo git-selo-alerta">
              <Lock size={12} strokeWidth={1.75} aria-hidden /> Arquivo de credencial
            </span>
          )}
        </div>

        <div className="git-versoes-grade">
          {/* Coluna esquerda: cópias locais + tabela Versões do Git */}
          <div className="git-versoes-lista-col">
            {carregando ? (
              <div style={{ padding: "var(--space-3)", display: "flex", flexDirection: "column", gap: "var(--space-2)" }}>
                <div className="git-esqueleto" />
                <div className="git-esqueleto" />
                <div className="git-esqueleto" />
              </div>
            ) : erro && !dados ? (
              <div className="git-vazio">
                <p>{erro}</p>
              </div>
            ) : dados ? (
              <>
                {/* Grupo separado: Cópias locais ainda sem commit */}
                {dados.copias_locais.length > 0 && (
                  <div className="git-versoes-grupo">
                    <div className="git-secao-cab">
                      <span>Cópias locais ainda sem commit</span>
                      <span className="git-contagem">{dados.copias_locais.length}</span>
                    </div>
                    {dados.copias_locais.map((copia) => {
                      const chave = `local-${copia.id}`;
                      const ativa =
                        selecionada?.origem === "local" && selecionada.item.id === copia.id;
                      return (
                        <div
                          key={chave}
                          className={`git-versao-linha${ativa ? " git-versao-linha-ativa" : ""}`}
                          onClick={() => {
                            setSelecionada({ origem: "local", item: copia });
                            setMenuAbertoChave(null);
                          }}
                        >
                          <span className="git-selo git-selo-info">Local, não versionada</span>
                          <span>{formatarDataMs(copia.momento_ms)}</span>
                          <span className="git-mono">{formatarTamanho(copia.tamanho)}</span>
                          <span className="git-campo-ajuda">Este PC</span>
                          <div style={{ position: "relative" }} onClick={(e) => e.stopPropagation()}>
                            <button
                              type="button"
                              className="git-btn-icone"
                              aria-label="Mais ações da cópia local"
                              onClick={() =>
                                setMenuAbertoChave((atual) => (atual === chave ? null : chave))
                              }
                            >
                              <MoreHorizontal size={14} strokeWidth={1.75} aria-hidden />
                            </button>
                            {menuAbertoChave === chave && (
                              <div className="git-popover-menu" role="menu">
                                <button
                                  type="button"
                                  className="git-popover-acao"
                                  onClick={() => {
                                    setSelecionada({ origem: "local", item: copia });
                                    setModoPrevia("abrir");
                                    setMenuAbertoChave(null);
                                  }}
                                >
                                  <Eye size={13} strokeWidth={1.75} aria-hidden /> Abrir
                                </button>
                                <button
                                  type="button"
                                  className="git-popover-acao"
                                  onClick={() => {
                                    setSelecionada({ origem: "local", item: copia });
                                    setModoPrevia("comparar");
                                    setMenuAbertoChave(null);
                                  }}
                                >
                                  <FileDiff size={13} strokeWidth={1.75} aria-hidden /> Comparar com a atual
                                </button>
                                <button
                                  type="button"
                                  className="git-popover-acao"
                                  onClick={() => {
                                    setConfirmandoRestaurar({ origem: "local", item: copia });
                                    setMenuAbertoChave(null);
                                  }}
                                >
                                  <RotateCcw size={13} strokeWidth={1.75} aria-hidden /> Restaurar
                                </button>
                                <button
                                  type="button"
                                  className="git-popover-acao"
                                  onClick={() =>
                                    void executarSalvarCopia({ origem: "local", item: copia })
                                  }
                                >
                                  <CopyPlus size={13} strokeWidth={1.75} aria-hidden /> Salvar uma cópia
                                </button>
                              </div>
                            )}
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}

                {/* Fora de repositório cadastrado */}
                {!dados.em_repositorio ? (
                  <div className="git-aviso git-aviso-info" style={{ margin: "var(--space-3)" }}>
                    <FolderGit2 size={16} strokeWidth={1.75} aria-hidden />
                    <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-2)" }}>
                      <strong>Arquivo fora de repositório Git cadastrado</strong>
                      <span className="git-campo-ajuda">
                        Apenas as cópias locais recentes (últimos 7 dias) estão disponíveis. Para ter histórico permanente de versões, cadastre a pasta como repositório Git.
                      </span>
                      <div>
                        <button
                          type="button"
                          className="botao botao-primario"
                          onClick={() => {
                            definirModalAdicionarGit(true);
                            aoCadastrarRepositorio?.();
                            aoFechar();
                          }}
                        >
                          Cadastrar repositório
                        </button>
                      </div>
                    </div>
                  </div>
                ) : (
                  /* Tabela Versões do Git */
                  <div className="git-versoes-grupo">
                    <div className="git-secao-cab">
                      <span>Versões do Git</span>
                      <span className="git-contagem">{dados.total_versoes_git}</span>
                    </div>

                    {dados.versoes_git.length === 0 ? (
                      <div className="git-vazio" style={{ padding: "var(--space-4)" }}>
                        <p>Este arquivo ainda não possui commits no histórico do Git.</p>
                      </div>
                    ) : (
                      <table className="git-tabela-versoes">
                        <thead>
                          <tr>
                            <th>Versão</th>
                            <th>Modificado</th>
                            <th>Tamanho</th>
                            <th>Modificado por</th>
                            <th aria-label="Ações" />
                          </tr>
                        </thead>
                        <tbody>
                          {dados.versoes_git.map((v) => {
                            const chave = `git-${v.hash}`;
                            const ativa =
                              selecionada?.origem === "git" && selecionada.item.hash === v.hash;
                            return (
                              <tr
                                key={chave}
                                className={ativa ? "git-versao-tr-ativa" : undefined}
                                onClick={() => {
                                  setSelecionada({ origem: "git", item: v });
                                  setMenuAbertoChave(null);
                                }}
                              >
                                <td className="git-mono">
                                  <strong>{v.versao}</strong>
                                  {v.eh_atual && (
                                    <span className="git-selo git-selo-ok" style={{ marginLeft: "var(--space-1)" }}>
                                      Atual
                                    </span>
                                  )}
                                </td>
                                <td>{formatarDataMs(v.timestamp_ms)}</td>
                                <td className="git-mono">{formatarTamanho(v.tamanho)}</td>
                                <td title={v.assunto}>{v.autor}</td>
                                <td onClick={(e) => e.stopPropagation()} style={{ position: "relative" }}>
                                  <button
                                    type="button"
                                    className="git-btn-icone"
                                    aria-label={`Ações da versão ${v.versao}`}
                                    onClick={() =>
                                      setMenuAbertoChave((atual) => (atual === chave ? null : chave))
                                    }
                                  >
                                    <MoreHorizontal size={14} strokeWidth={1.75} aria-hidden />
                                  </button>
                                  {menuAbertoChave === chave && (
                                    <div className="git-popover-menu" role="menu">
                                      <button
                                        type="button"
                                        className="git-popover-acao"
                                        onClick={() => {
                                          setSelecionada({ origem: "git", item: v });
                                          setModoPrevia("abrir");
                                          setMenuAbertoChave(null);
                                        }}
                                      >
                                        <Eye size={13} strokeWidth={1.75} aria-hidden /> Abrir
                                      </button>
                                      <button
                                        type="button"
                                        className="git-popover-acao"
                                        disabled={v.eh_atual}
                                        onClick={() => {
                                          setSelecionada({ origem: "git", item: v });
                                          setModoPrevia("comparar");
                                          setMenuAbertoChave(null);
                                        }}
                                      >
                                        <FileDiff size={13} strokeWidth={1.75} aria-hidden /> Comparar com a atual
                                      </button>
                                      <button
                                        type="button"
                                        className="git-popover-acao"
                                        disabled={v.eh_atual}
                                        onClick={() => {
                                          setConfirmandoRestaurar({ origem: "git", item: v });
                                          setMenuAbertoChave(null);
                                        }}
                                      >
                                        <RotateCcw size={13} strokeWidth={1.75} aria-hidden /> Restaurar
                                      </button>
                                      <button
                                        type="button"
                                        className="git-popover-acao"
                                        onClick={() =>
                                          void executarSalvarCopia({ origem: "git", item: v })
                                        }
                                      >
                                        <CopyPlus size={13} strokeWidth={1.75} aria-hidden /> Salvar uma cópia
                                      </button>
                                    </div>
                                  )}
                                </td>
                              </tr>
                            );
                          })}
                        </tbody>
                      </table>
                    )}

                    {dados.tem_mais && (
                      <div className="git-paginacao-rodape">
                        <button
                          type="button"
                          className="botao"
                          disabled={carregandoMais}
                          onClick={() => void carregarMaisVersoes()}
                        >
                          {carregandoMais ? "Carregando..." : "Carregar mais"}
                        </button>
                      </div>
                    )}
                  </div>
                )}
              </>
            ) : null}
          </div>

          {/* Coluna direita: prévia somente leitura ou Comparar com a atual */}
          <div className="git-versoes-previa-col">
            <div className="git-versoes-previa-cab">
              <div className="git-grupo-botoes">
                <span className="git-selo git-selo-info">Somente leitura</span>
                {selecionada && (
                  <span className="git-campo-ajuda">
                    {selecionada.origem === "git"
                      ? `Versão ${selecionada.item.versao} · ${selecionada.item.hash_curto}`
                      : `Cópia local · ${formatarDataMs(selecionada.item.momento_ms)}`}
                  </span>
                )}
              </div>
              <div className="git-grupo-botoes">
                <button
                  type="button"
                  className="botao git-btn-compacto"
                  disabled={!selecionada || ehAtualSelecionada || ocupado}
                  onClick={() => setModoPrevia((m) => (m === "abrir" ? "comparar" : "abrir"))}
                >
                  <FileDiff size={13} strokeWidth={1.75} aria-hidden />
                  {modoPrevia === "comparar" ? "Ver conteúdo" : "Comparar com a atual"}
                </button>
                <button
                  type="button"
                  className="botao git-btn-compacto"
                  disabled={!selecionada || ocupado}
                  onClick={() => selecionada && void executarSalvarCopia(selecionada)}
                >
                  <CopyPlus size={13} strokeWidth={1.75} aria-hidden />
                  Salvar uma cópia
                </button>
                <button
                  type="button"
                  className="botao botao-primario git-btn-compacto"
                  disabled={!selecionada || ehAtualSelecionada || ocupado}
                  title={
                    ehAtualSelecionada
                      ? "Esta já é a versão mais recente no Git"
                      : "Restaura este conteúdo como alteração nova, sem commit automático"
                  }
                  onClick={() => selecionada && setConfirmandoRestaurar(selecionada)}
                >
                  <RotateCcw size={13} strokeWidth={1.75} aria-hidden />
                  Restaurar
                </button>
              </div>
            </div>

            <div className="git-versoes-previa-corpo">
              {!selecionada ? (
                <div className="git-vazio">
                  <p>Selecione uma versão à esquerda para visualizar o conteúdo.</p>
                </div>
              ) : dados?.protegido && !credencialAutorizada ? (
                <div className="git-vazio">
                  <Lock size={26} strokeWidth={1.75} aria-hidden />
                  <h3>Arquivo de credencial protegido</h3>
                  <p>
                    Este arquivo pode conter senhas ou chaves de acesso. Confirme que deseja exibir o conteúdo desta versão na tela.
                  </p>
                  <button
                    type="button"
                    className="botao botao-primario"
                    onClick={() => setCredencialAutorizada(true)}
                  >
                    Mostrar conteúdo mesmo assim
                  </button>
                </div>
              ) : lendo ? (
                <div style={{ padding: "var(--space-4)", display: "flex", flexDirection: "column", gap: "var(--space-2)" }}>
                  <div className="git-esqueleto" />
                  <div className="git-esqueleto" />
                </div>
              ) : erro ? (
                <div className="git-vazio">
                  <p>{erro}</p>
                </div>
              ) : modoPrevia === "comparar" ? (
                <div className="git-diff-container">
                  <div className="git-diff-colunas-cab">
                    <span>
                      Versão selecionada ({rotuloVersao(selecionada)})
                    </span>
                    <span>Versão atual em disco</span>
                  </div>
                  <div className="git-diff-grade-lado">
                    {comparacao.map((l, idx) => (
                      <div key={idx} className="git-diff-par">
                        <div
                          className={`git-diff-celula${
                            l.numA === null ? " git-diff-vazia" : l.diferente ? " git-diff-del" : ""
                          }`}
                        >
                          <span className="git-diff-num">{l.numA ?? ""}</span>
                          <span className="git-diff-sinal">{l.diferente && l.numA ? "−" : " "}</span>
                          <span className="git-diff-txt">{l.txtA}</span>
                        </div>
                        <div
                          className={`git-diff-celula${
                            l.numB === null ? " git-diff-vazia" : l.diferente ? " git-diff-add" : ""
                          }`}
                        >
                          <span className="git-diff-num">{l.numB ?? ""}</span>
                          <span className="git-diff-sinal">{l.diferente && l.numB ? "+" : " "}</span>
                          <span className="git-diff-txt">{l.txtB}</span>
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              ) : (
                <pre className="git-versoes-texto">{conteudo ?? ""}</pre>
              )}
            </div>
          </div>
        </div>
      </Modal>

      {/* Modal de confirmação de restauração */}
      {confirmandoRestaurar && (
        <Modal
          papel="alertdialog"
          nivel="dialogo"
          rotulo="Restaurar versão"
          classeModal="git-modal"
          aoFechar={() => {
            if (!ocupado) setConfirmandoRestaurar(null);
          }}
        >
          <p className="descricao">
            Restaurar <strong>{nomeDoArquivo(caminho)}</strong> para{" "}
            <strong>{rotuloVersao(confirmandoRestaurar)}</strong>? O conteúdo antigo será gravado
            no arquivo como uma <strong>alteração nova</strong> (que entra no próximo commit) —
            nada é apagado do histórico e nenhum commit é criado sozinho.
          </p>
          <div className="linha-botoes">
            <button
              type="button"
              className="botao"
              disabled={ocupado}
              onClick={() => setConfirmandoRestaurar(null)}
            >
              Cancelar
            </button>
            <button
              type="button"
              className="botao botao-primario"
              disabled={ocupado}
              onClick={() => void executarRestauracao(confirmandoRestaurar)}
            >
              {ocupado ? "Restaurando..." : "Restaurar"}
            </button>
          </div>
        </Modal>
      )}
    </>
  );
}
