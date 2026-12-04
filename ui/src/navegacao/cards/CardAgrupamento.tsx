// Card "Agrupamento" do painel lateral direito (AIE-70): variáveis do grupo escolhido com selo de
// sensibilidade e valor mascarado, botões de inserir e copiar a referência `{{Grupo.campo}}`,
// adicionar variável, prévia visual (só na tela, nunca grava na nota) e exportação da nota.
// Valores secretos nunca aparecem aqui: só os campos visíveis mostram o valor.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Check,
  ChevronDown,
  Copy,
  CornerDownLeft,
  Download,
  Eye,
  EyeOff,
  Layers,
  Lock,
  Plus,
  TriangleAlert,
} from "lucide-react";
import { mensagemDeErro } from "../../api";
import { previaPdfNota, previaReferenciasNota, type ResultadoPreviaPdf } from "../../editor/apiExportacao";
import { obterEditor, assinarTexto, textoPublicado } from "../../editor/registroEditores";
import {
  ROTULO_SENSIBILIDADE,
  frasePrevia,
  grupoPadrao,
  referenciaDoCampo,
  referenciasDistintas,
  resumirSubstituicao,
  valorExibido,
} from "../../editor/variaveisNota";
import {
  listarTiposAgrupamento,
  type AgrupamentoResumo,
  type Sensibilidade,
} from "../../telas/segredos/apiAgrupamentos";
import { CardRecolhivel } from "./CardRecolhivel";
import { JanelaAdicionarVariavel } from "./JanelaAdicionarVariavel";
import { JanelaExportar } from "./JanelaExportar";
import { JanelaPrevia, type FormatoPrevia } from "./JanelaPrevia";
import { JanelaPreviaPdf } from "./JanelaPreviaPdf";
import { useAgrupamentos } from "./useAgrupamentos";

const CHAVE_GRUPO = "aie2.painelLateral.grupo";
const DURACAO_COPIADO_MS = 2000;
const TODOS_OS_TIPOS: Sensibilidade[] = ["visivel", "dado_pessoal", "token"];

function lerGrupoLembrado(): string | null {
  try {
    return localStorage.getItem(CHAVE_GRUPO);
  } catch {
    return null;
  }
}

function lembrarGrupo(nome: string): void {
  try {
    localStorage.setItem(CHAVE_GRUPO, nome);
  } catch {
    // Sem armazenamento: a escolha vale só nesta sessão.
  }
}

interface EstadoPrevia {
  trocadas: number;
  mantidas: number;
  /** A prévia também trocou os tokens. */
  comToken: boolean;
}

type Janela = "previa" | "adicionar" | "exportar" | null;

/** Seletor do grupo: botão com o nome e lista de grupos, com fecho ao clicar fora ou apertar Esc. */
function SeletorGrupo({
  grupos,
  escolhido,
  nomesDosTipos,
  aoEscolher,
  aoGerenciar,
}: {
  grupos: AgrupamentoResumo[];
  escolhido: string;
  nomesDosTipos: Record<string, string>;
  aoEscolher: (nome: string) => void;
  aoGerenciar: () => void;
}) {
  const [aberto, setAberto] = useState(false);
  const raiz = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!aberto) return;
    function aoClicarFora(e: MouseEvent) {
      if (raiz.current && !raiz.current.contains(e.target as Node)) setAberto(false);
    }
    document.addEventListener("mousedown", aoClicarFora);
    return () => document.removeEventListener("mousedown", aoClicarFora);
  }, [aberto]);

  return (
    <div
      className="seletor-grupo"
      ref={raiz}
      onKeyDown={(e) => {
        if (e.key === "Escape" && aberto) {
          e.stopPropagation();
          setAberto(false);
        }
      }}
    >
      <button
        type="button"
        className="seletor-grupo-botao"
        aria-haspopup="listbox"
        aria-expanded={aberto}
        aria-label={`Agrupamento: ${escolhido}`}
        onClick={() => setAberto((v) => !v)}
      >
        <span className="seletor-grupo-nome">{escolhido}</span>
        <ChevronDown className="icone-sm" strokeWidth={1.75} aria-hidden />
      </button>
      {aberto ? (
        <div className="seletor-grupo-lista">
          <ul role="listbox" aria-label="Agrupamentos">
            {grupos.map((g) => (
              <li key={g.id} role="presentation">
                <button
                  type="button"
                  role="option"
                  aria-selected={g.nome === escolhido}
                  className="seletor-grupo-opcao"
                  onClick={() => {
                    aoEscolher(g.nome);
                    setAberto(false);
                  }}
                >
                  <span className="seletor-grupo-opcao-texto">
                    <span className="seletor-grupo-opcao-nome">{g.nome}</span>
                    <span className="legenda">
                      {nomesDosTipos[g.tipo_id] ?? g.tipo_id}, {g.campos.length} {g.campos.length === 1 ? "campo" : "campos"}
                    </span>
                  </span>
                  {g.nome === escolhido ? <Check className="icone-sm" strokeWidth={1.75} aria-hidden /> : null}
                </button>
              </li>
            ))}
          </ul>
          <button
            type="button"
            className="seletor-grupo-gerenciar"
            onClick={() => {
              setAberto(false);
              aoGerenciar();
            }}
          >
            <Layers className="icone-sm" strokeWidth={1.75} aria-hidden />
            Gerenciar agrupamentos
          </button>
        </div>
      ) : null}
    </div>
  );
}

export function CardAgrupamento({
  caminho,
  aoGerenciar,
  aoDestravar,
}: {
  caminho: string;
  /** Abre a tela de Agrupamentos do módulo Segredos. */
  aoGerenciar: () => void;
  /** Pede a senha para destravar os segredos. */
  aoDestravar: () => void;
}) {
  const { carga, recarregar } = useAgrupamentos();
  const [texto, setTexto] = useState(() => textoPublicado(caminho));
  const [manual, setManual] = useState<string | null>(null);
  const [nomesDosTipos, setNomesDosTipos] = useState<Record<string, string>>({});
  const [janela, setJanela] = useState<Janela>(null);
  const [previa, setPrevia] = useState<EstadoPrevia | null>(null);
  const [previaPdf, setPreviaPdf] = useState<ResultadoPreviaPdf | null>(null);
  const [gerandoPdf, setGerandoPdf] = useState(false);
  const [erro, setErro] = useState<string | null>(null);
  const [copiado, setCopiado] = useState<{ chave: string; ok: boolean } | null>(null);
  const timerCopiado = useRef<number | null>(null);

  useEffect(() => {
    setTexto(textoPublicado(caminho));
    setManual(null);
    return assinarTexto(caminho, setTexto);
  }, [caminho]);

  useEffect(() => {
    let vivo = true;
    listarTiposAgrupamento()
      .then((tipos) => {
        if (vivo) setNomesDosTipos(Object.fromEntries(tipos.map((t) => [t.id, t.nome])));
      })
      .catch(() => undefined);
    return () => {
      vivo = false;
    };
  }, []);

  useEffect(
    () => () => {
      if (timerCopiado.current !== null) window.clearTimeout(timerCopiado.current);
    },
    [],
  );

  // A prévia termina ao sair da nota, ao fechar o painel ou quando o cofre trava.
  const encerrarPrevia = useCallback(() => {
    obterEditor(caminho)?.definirPrevia?.(null);
    setPrevia(null);
  }, [caminho]);
  useEffect(() => () => obterEditor(caminho)?.definirPrevia?.(null), [caminho]);
  useEffect(() => {
    if (carga.tipo !== "pronta") {
      obterEditor(caminho)?.definirPrevia?.(null);
      setPrevia(null);
      setPreviaPdf(null);
    }
  }, [carga.tipo, caminho]);

  const lista = useMemo(() => (carga.tipo === "pronta" ? carga.lista : []), [carga]);
  const nomeGrupo = useMemo(() => {
    if (manual !== null && lista.some((g) => g.nome === manual)) return manual;
    return grupoPadrao(texto, lista, lerGrupoLembrado());
  }, [manual, texto, lista]);
  const grupo = lista.find((g) => g.nome === nomeGrupo) ?? null;
  const resumoTotal = useMemo(() => resumirSubstituicao(texto, lista, TODOS_OS_TIPOS), [texto, lista]);
  const totalReferencias = resumoTotal.trocadas + resumoTotal.mantidas + resumoTotal.semValor.length;
  const editor = obterEditor(caminho);

  async function copiarReferencia(chave: string, referencia: string) {
    let ok = true;
    try {
      await navigator.clipboard.writeText(referencia);
    } catch {
      ok = false;
    }
    setCopiado({ chave, ok });
    if (timerCopiado.current !== null) window.clearTimeout(timerCopiado.current);
    timerCopiado.current = window.setTimeout(() => setCopiado(null), DURACAO_COPIADO_MS);
  }

  function inserirNaNota(referencia: string) {
    obterEditor(caminho)?.inserirNoCursor?.(referencia);
  }

  async function iniciarPrevia(tipos: Sensibilidade[], formato: FormatoPrevia) {
    setJanela(null);
    setErro(null);
    if (formato === "pdf") {
      setGerandoPdf(true);
      try {
        const conteudo = obterEditor(caminho)?.lerTexto?.() ?? texto;
        const resultado = await previaPdfNota(conteudo, tipos);
        setPreviaPdf(resultado);
      } catch (e) {
        setErro(mensagemDeErro(e));
      } finally {
        setGerandoPdf(false);
      }
      return;
    }
    try {
      const referencias = referenciasDistintas(texto).map((r) => r.bruto);
      const itens = await previaReferenciasNota(referencias, tipos);
      const valores = new Map<string, string>();
      for (const item of itens) if (item.valor !== null) valores.set(item.referencia, item.valor);
      const controle = obterEditor(caminho);
      if (!controle?.definirPrevia) {
        setErro("A nota não está aberta no editor.");
        return;
      }
      controle.definirPrevia(valores);
      setPrevia({
        trocadas: valores.size,
        mantidas: referencias.length - valores.size,
        comToken: tipos.includes("token"),
      });
    } catch (e) {
      setErro(mensagemDeErro(e));
    }
  }

  const acao =
    grupo !== null ? (
      <SeletorGrupo
        grupos={lista}
        escolhido={grupo.nome}
        nomesDosTipos={nomesDosTipos}
        aoEscolher={(nome) => {
          setManual(nome);
          lembrarGrupo(nome);
        }}
        aoGerenciar={aoGerenciar}
      />
    ) : undefined;

  let corpo;
  if (carga.tipo === "carregando") {
    corpo = (
      <div className="card-nota-carregando" role="status" aria-label="Carregando as variáveis">
        <span className="esqueleto" />
        <span className="esqueleto" />
        <span className="esqueleto esqueleto-curto" />
      </div>
    );
  } else if (carga.tipo === "travado") {
    corpo = (
      <div className="card-nota-vazio">
        <Lock className="icone-lg" strokeWidth={1.75} aria-hidden />
        <p className="card-nota-vazio-titulo">Cofre travado</p>
        <p className="legenda">Destrave os segredos para ver as variáveis desta nota.</p>
        <button type="button" className="botao botao-primario" onClick={aoDestravar}>
          Destravar segredos
        </button>
      </div>
    );
  } else if (carga.tipo === "erro") {
    corpo = (
      <div className="card-nota-vazio">
        <TriangleAlert className="icone-lg" strokeWidth={1.75} aria-hidden />
        <p className="legenda" role="alert">
          {carga.mensagem}
        </p>
        <button type="button" className="botao" onClick={recarregar}>
          Tentar de novo
        </button>
      </div>
    );
  } else if (grupo === null) {
    corpo = (
      <div className="card-nota-vazio">
        <Layers className="icone-lg" strokeWidth={1.75} aria-hidden />
        <p className="card-nota-vazio-titulo">Nenhum agrupamento ainda</p>
        <p className="legenda">Crie um agrupamento para usar variáveis como {"{{Grupo.campo}}"} nas notas.</p>
        <button type="button" className="botao" onClick={aoGerenciar}>
          <Layers className="icone-sm" strokeWidth={1.75} aria-hidden />
          Criar agrupamento
        </button>
      </div>
    );
  } else {
    const semValor = resumoTotal.semValor;
    const plural = totalReferencias === 1 ? "referência" : "referências";
    const resumoTexto =
      previa !== null
        ? frasePrevia(previa.trocadas, previa.mantidas)
        : totalReferencias === 0
          ? "Esta nota ainda não usa variáveis."
          : semValor.length > 0
            ? `${totalReferencias} ${plural} nesta nota, ${semValor.length} sem valor cadastrado`
            : `${totalReferencias} ${plural} nesta nota, todas com valor cadastrado`;
    corpo = (
      <>
        <p className={semValor.length > 0 && previa === null ? "card-nota-resumo card-nota-resumo-aviso" : "card-nota-resumo"} role="status">
          {resumoTexto}
        </p>
        {previa !== null ? (
          <p className="card-nota-previa" role="status">
            <Eye className="icone-sm" strokeWidth={1.75} aria-hidden />
            {previa.comToken ? "Prévia ativa. A nota não foi alterada." : "Prévia ativa. A nota não foi alterada e o token continua como referência."}
          </p>
        ) : null}

        {grupo.campos.length === 0 ? (
          <p className="legenda">Este agrupamento ainda não tem variáveis.</p>
        ) : (
          <ul className="variaveis" aria-label={`Variáveis de ${grupo.nome}`}>
            {grupo.campos.map((campo) => {
              const referencia = referenciaDoCampo(grupo.nome, campo.chave);
              const chave = `${grupo.nome}.${campo.chave}`;
              const valor = valorExibido(campo);
              const foiCopiado = copiado?.chave === chave && copiado.ok;
              const classeValor = valor.vazio
                ? "variavel-valor variavel-valor-vazio"
                : valor.mascarado
                  ? "variavel-valor mono variavel-valor-mascarado"
                  : "variavel-valor";
              return (
                <li key={campo.chave} className="variavel" data-copiado={foiCopiado ? "true" : undefined}>
                  <div className="variavel-linha">
                    <button
                      type="button"
                      className="variavel-nome mono"
                      title={foiCopiado ? "Copiado" : `Copiar ${referencia}`}
                      aria-label={`Copiar a referência ${referencia}`}
                      onClick={() => void copiarReferencia(chave, referencia)}
                    >
                      {campo.chave}
                    </button>
                    <span className={`selo-sensibilidade selo-sensibilidade-${campo.sensibilidade}`}>{ROTULO_SENSIBILIDADE[campo.sensibilidade]}</span>
                    <span className="variavel-acoes">
                      <button
                        type="button"
                        className="variavel-acao"
                        title="Inserir na nota"
                        aria-label={`Inserir ${referencia} na nota`}
                        disabled={previa !== null || !editor?.inserirNoCursor}
                        onClick={() => inserirNaNota(referencia)}
                      >
                        <CornerDownLeft className="icone-sm" strokeWidth={1.75} aria-hidden />
                      </button>
                      <button
                        type="button"
                        className="variavel-acao"
                        title={foiCopiado ? "Copiado" : "Copiar referência"}
                        aria-label={`Copiar ${referencia}`}
                        onClick={() => void copiarReferencia(chave, referencia)}
                      >
                        {foiCopiado ? (
                          <Check className="icone-sm variavel-copiado" strokeWidth={1.75} aria-hidden />
                        ) : (
                          <Copy className="icone-sm" strokeWidth={1.75} aria-hidden />
                        )}
                      </button>
                    </span>
                  </div>
                  <div className={classeValor}>{valor.texto}</div>
                </li>
              );
            })}
          </ul>
        )}
        <span className="visualmente-oculto" role="status">
          {copiado === null ? "" : copiado.ok ? "Referência copiada." : "Não consegui copiar."}
        </span>

        <button type="button" className="adicionar-variavel" disabled={previa !== null} onClick={() => setJanela("adicionar")}>
          <Plus className="icone-sm" strokeWidth={1.75} aria-hidden />
          Adicionar variável
        </button>

        <div className="card-nota-botoes">
          {previa !== null ? (
            <button type="button" className="botao botao-previa-ativa" onClick={encerrarPrevia}>
              <EyeOff className="icone-sm" strokeWidth={1.75} aria-hidden />
              Encerrar prévia
            </button>
          ) : (
            <button
              type="button"
              className="botao"
              disabled={gerandoPdf}
              onClick={() => setJanela("previa")}
            >
              <Eye className="icone-sm" strokeWidth={1.75} aria-hidden />
              {gerandoPdf ? "Gerando PDF…" : "Prévia visual"}
            </button>
          )}
          <button
            type="button"
            className="botao botao-primario"
            disabled={semValor.length > 0 || totalReferencias === 0}
            onClick={() => setJanela("exportar")}
          >
            <Download className="icone-sm" strokeWidth={1.75} aria-hidden />
            Exportar…
          </button>
        </div>
        {semValor.length > 0 ? (
          <p className="legenda card-nota-motivo">
            Exportar fica desabilitado: {semValor.length === 1 ? "a referência" : "as referências"} {semValor.join(", ")}{" "}
            {semValor.length === 1 ? "está" : "estão"} sem valor.
          </p>
        ) : null}
        {erro !== null ? (
          <p className="erro-campo" role="alert">
            {erro}
          </p>
        ) : null}
      </>
    );
  }

  return (
    <>
      <CardRecolhivel id="agrupamento" titulo="Agrupamento" acao={acao}>
        {corpo}
      </CardRecolhivel>
      {janela === "previa" && grupo !== null ? (
        <JanelaPrevia
          texto={texto}
          agrupamentos={lista}
          aoConfirmar={(t, f) => void iniciarPrevia(t, f)}
          aoFechar={() => setJanela(null)}
        />
      ) : null}
      {previaPdf !== null ? (
        <JanelaPreviaPdf
          nomeNota={caminho.split(/[/\\]/).pop()?.replace(/\.md$/i, "") || caminho}
          bytes={previaPdf.bytes}
          trocadas={previaPdf.trocadas}
          mantidas={previaPdf.mantidas}
          aoFechar={() => setPreviaPdf(null)}
        />
      ) : null}
      {janela === "adicionar" && grupo !== null ? (
        <JanelaAdicionarVariavel
          grupo={grupo}
          podeInserir={obterEditor(caminho)?.inserirNoCursor !== undefined}
          aoCriada={(referencia, inserir) => {
            setJanela(null);
            recarregar();
            if (inserir) inserirNaNota(referencia);
          }}
          aoFechar={() => setJanela(null)}
        />
      ) : null}
      {janela === "exportar" && grupo !== null ? (
        <JanelaExportar
          caminhoNota={caminho}
          texto={obterEditor(caminho)?.lerTexto?.() ?? texto}
          agrupamentos={lista}
          grupo={grupo.nome}
          aoFechar={() => setJanela(null)}
        />
      ) : null}
    </>
  );
}
