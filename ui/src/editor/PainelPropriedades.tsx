import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import {
  Braces,
  Calendar,
  ChevronDown,
  ChevronRight,
  Clock,
  Hash,
  List,
  Minus,
  Plus,
  SquareCheck,
  Trash2,
  Type,
  X,
  type LucideIcon,
} from "lucide-react";
import { mensagemDeErro } from "../api";
import { useSugestoesReferencia } from "./SugestoesReferencia";
import {
  propriedadesConhecidas,
  propriedadesLer,
  type PropriedadeConhecida,
  type EdicaoPropriedade,
  type Propriedade,
  type Propriedades,
  type ValorPropriedade,
} from "./apiNotas";
import {
  TIPOS_ESCOLHIVEIS,
  converterValor,
  ehChaveValida,
  rotuloDoTipo,
  valorPadrao,
  type TipoEscolhivel,
} from "./propriedades";

const CHAVE_RECOLHIDO = "aie2.editor.propriedades.recolhido";

function lerRecolhido(): boolean {
  try {
    return localStorage.getItem(CHAVE_RECOLHIDO) === "1";
  } catch {
    return false;
  }
}

function gravarRecolhido(recolhido: boolean): void {
  try {
    localStorage.setItem(CHAVE_RECOLHIDO, recolhido ? "1" : "0");
  } catch {
    // Sem armazenamento: o estado vale só nesta sessão.
  }
}

/** Ícone de cada tipo de valor. */
const ICONES_DE_TIPO: Record<ValorPropriedade["tipo"], LucideIcon> = {
  texto: Type,
  lista: List,
  numero: Hash,
  booleano: SquareCheck,
  data: Calendar,
  data_hora: Clock,
  complexo: Braces,
  nulo: Minus,
};

/** Data de hoje no formato AAAA-MM-DD, calculada na hora do uso. */
function hojeIso(): string {
  return new Date().toISOString().slice(0, 10);
}

/** Campo de texto que confirma ao sair do campo ou com Enter. */
function CampoConfirmavel({
  valorInicial,
  tipoCampo = "text",
  rotulo,
  desabilitado,
  aoConfirmar,
  placeholder = "Sem valor",
}: {
  placeholder?: string;
  valorInicial: string;
  tipoCampo?: "text" | "number";
  rotulo: string;
  desabilitado: boolean;
  aoConfirmar: (texto: string) => void;
}) {
  const [rascunho, setRascunho] = useState(valorInicial);
  const campoRef = useRef<HTMLInputElement>(null);
  // Referências do Environment Keys ({{secret:...}}, {{group:...}}) também nos valores de texto.
  const referencias = useSugestoesReferencia({
    campoRef,
    valor: rascunho,
    aoMudar: setRascunho,
    desabilitado: desabilitado || tipoCampo !== "text",
  });

  function confirmar() {
    if (rascunho !== valorInicial) aoConfirmar(rascunho);
  }

  return (
    <>
      <input
        ref={campoRef}
        className="propriedades-campo"
        type={tipoCampo}
        aria-label={rotulo}
        placeholder={placeholder}
        value={rascunho}
        disabled={desabilitado}
        onChange={(e) => setRascunho(e.target.value)}
        onBlur={confirmar}
        onKeyDown={(e) => {
          if (referencias.aoTeclar(e)) return;
          if (e.key === "Enter") {
            e.preventDefault();
            confirmar();
          }
        }}
      />
      {referencias.menu}
    </>
  );
}

/** Editor das etiquetas de uma propriedade do tipo lista. */
function EditorLista({
  chave,
  itens,
  desabilitado,
  aoMudar,
}: {
  chave: string;
  itens: string[];
  desabilitado: boolean;
  aoMudar: (novos: string[]) => void;
}) {
  const [novo, setNovo] = useState("");

  function adicionar() {
    const texto = novo.trim();
    if (texto === "") return;
    setNovo("");
    aoMudar([...itens, texto]);
  }

  function aoTeclar(e: KeyboardEvent<HTMLInputElement>) {
    if (e.key === "Enter" || e.key === ",") {
      e.preventDefault();
      adicionar();
    }
  }

  return (
    <div className="propriedades-lista">
      {itens.map((item, indice) => (
        <span key={`${indice}-${item}`} className="propriedades-chip">
          {item}
          <button
            type="button"
            className="propriedades-chip-remover"
            aria-label={`Remover ${item}`}
            title={`Remover ${item}`}
            disabled={desabilitado}
            onClick={() => aoMudar(itens.filter((_, i) => i !== indice))}
          >
            <X className="lucide" aria-hidden />
          </button>
        </span>
      ))}
      <input
        className="propriedades-novo-item"
        aria-label={`Novo item de ${chave}`}
        placeholder="Novo item"
        value={novo}
        disabled={desabilitado}
        onChange={(e) => setNovo(e.target.value)}
        onKeyDown={aoTeclar}
      />
    </div>
  );
}

/** Linha de uma propriedade: chave, valor, tipo e remoção. */
function LinhaPropriedade({
  item,
  somenteLeitura,
  executar,
}: {
  item: Propriedade;
  somenteLeitura: boolean;
  executar: (edicao: EdicaoPropriedade) => void;
}) {
  const { chave, valor } = item;
  const [chaveRascunho, setChaveRascunho] = useState(chave);

  function definir(novo: ValorPropriedade) {
    executar({ acao: "definir", chave, valor: novo });
  }

  function confirmarChave() {
    if (chaveRascunho === chave) return;
    if (!ehChaveValida(chaveRascunho)) {
      setChaveRascunho(chave);
      return;
    }
    executar({ acao: "renomear", de: chave, para: chaveRascunho });
  }

  let editor;
  switch (valor.tipo) {
    case "texto":
      editor = (
        <CampoConfirmavel
          valorInicial={valor.valor}
          rotulo={`Valor de ${chave}`}
          desabilitado={somenteLeitura}
          aoConfirmar={(t) => definir({ tipo: "texto", valor: t })}
        />
      );
      break;
    case "numero":
      editor = (
        <CampoConfirmavel
          valorInicial={String(valor.valor)}
          tipoCampo="number"
          rotulo={`Valor de ${chave}`}
          desabilitado={somenteLeitura}
          aoConfirmar={(t) => {
            const n = parseFloat(t);
            if (Number.isFinite(n)) definir({ tipo: "numero", valor: n });
          }}
        />
      );
      break;
    case "booleano":
      editor = (
        <input
          type="checkbox"
          aria-label={`Valor de ${chave}`}
          checked={valor.valor}
          disabled={somenteLeitura}
          onChange={(e) => definir({ tipo: "booleano", valor: e.target.checked })}
        />
      );
      break;
    case "data":
      editor = (
        <input
          className="propriedades-campo"
          type="date"
          aria-label={`Valor de ${chave}`}
          value={valor.valor}
          disabled={somenteLeitura}
          onChange={(e) => {
            if (e.target.value !== "") {
              definir({ tipo: "data", valor: e.target.value });
            }
          }}
        />
      );
      break;
    case "data_hora":
      editor = (
        <input
          className="propriedades-campo"
          type="datetime-local"
          aria-label={`Valor de ${chave}`}
          value={valor.valor.slice(0, 16)}
          disabled={somenteLeitura}
          onChange={(e) => {
            if (e.target.value !== "") {
              definir({ tipo: "data_hora", valor: e.target.value });
            }
          }}
        />
      );
      break;
    case "lista":
      editor = (
        <EditorLista
          chave={chave}
          itens={valor.valor}
          desabilitado={somenteLeitura}
          aoMudar={(novos) => definir({ tipo: "lista", valor: novos })}
        />
      );
      break;
    case "nulo":
      editor = (
        <CampoConfirmavel
          valorInicial=""
          rotulo={`Valor de ${chave}`}
          desabilitado={somenteLeitura}
          aoConfirmar={(t) => definir({ tipo: "texto", valor: t })}
        />
      );
      break;
    case "complexo":
      editor = (
        <span className="propriedades-complexo">
          <code className="mono">{JSON.stringify(valor.valor)}</code>
          <span className="legenda"> Edite no modo Fonte.</span>
        </span>
      );
      break;
  }

  const ehEscolhivel = (TIPOS_ESCOLHIVEIS as readonly string[]).includes(
    valor.tipo,
  );

  const IconeTipo = ICONES_DE_TIPO[valor.tipo];

  return (
    <div className="propriedades-linha">
      <div className="propriedades-nome" title={chave}>
        <span
          className="propriedades-tipo"
          title={`Tipo: ${rotuloDoTipo(valor.tipo)}`}
        >
          <IconeTipo className="lucide" aria-hidden />
          <select
            className="propriedades-tipo-select"
            aria-label={`Tipo de ${chave}`}
            value={valor.tipo}
            disabled={somenteLeitura}
            onChange={(e) =>
              definir(
                converterValor(valor, e.target.value as TipoEscolhivel, hojeIso()),
              )
            }
          >
            {!ehEscolhivel && (
              <option value={valor.tipo} disabled>
                {rotuloDoTipo(valor.tipo)}
              </option>
            )}
            {TIPOS_ESCOLHIVEIS.map((tipo) => (
              <option key={tipo} value={tipo}>
                {rotuloDoTipo(tipo)}
              </option>
            ))}
          </select>
        </span>
        <input
          className="propriedades-chave"
          title={chave}
          aria-label={`Nome da propriedade ${chave}`}
          value={chaveRascunho}
          disabled={somenteLeitura}
          onChange={(e) => setChaveRascunho(e.target.value)}
          onBlur={confirmarChave}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              confirmarChave();
            }
          }}
        />
      </div>
      <div className="propriedades-valor">{editor}</div>
      <button
        type="button"
        className="propriedades-remover"
        aria-label={`Remover propriedade ${chave}`}
        title={`Remover propriedade ${chave}`}
        disabled={somenteLeitura}
        onClick={() => executar({ acao: "remover", chave })}
      >
        <Trash2 className="lucide" aria-hidden />
      </button>
    </div>
  );
}

/** Tipo da interface para o texto que veio do cofre ("texto" se não for um dos escolhíveis). */
function tipoEscolhivel(tipo: string): TipoEscolhivel {
  return (TIPOS_ESCOLHIVEIS as readonly string[]).includes(tipo) ? (tipo as TipoEscolhivel) : "texto";
}

/**
 * Linha de uma propriedade nova, no lugar do botão (como no Obsidian): o ícone
 * do tipo à esquerda, o campo do nome com sugestões e "Sem valor" no valor.
 * Enter (ou sair do campo) cria a propriedade; Esc cancela.
 */
function FormularioAdicionar({
  existentes,
  executar,
  carregarConhecidas,
}: {
  existentes: string[];
  executar: (edicao: EdicaoPropriedade) => void;
  carregarConhecidas: () => Promise<PropriedadeConhecida[]>;
}) {
  const [aberto, setAberto] = useState(false);
  const [nome, setNome] = useState("");
  const [tipo, setTipo] = useState<TipoEscolhivel>("texto");
  const [destaque, setDestaque] = useState(-1);
  const [conhecidas, setConhecidas] = useState<PropriedadeConhecida[]>([]);
  const linha = useRef<HTMLDivElement>(null);
  const campoNome = useRef<HTMLInputElement>(null);
  const valido = ehChaveValida(nome) && !existentes.includes(nome);
  const termo = nome.trim().toLowerCase();
  // Todas as propriedades do cofre que a nota ainda não tem, filtradas pelo que se digita.
  const sugestoes = conhecidas.filter(
    (c) => !existentes.includes(c.chave) && c.chave.toLowerCase().includes(termo),
  );

  useEffect(() => {
    if (!aberto) return;
    campoNome.current?.focus();
    let ativo = true;
    carregarConhecidas().then(
      (lista) => {
        if (ativo) setConhecidas(lista);
      },
      () => {
        // Sem a lista do cofre, só o nome digitado vale.
      },
    );
    return () => {
      ativo = false;
    };
  }, [aberto, carregarConhecidas]);

  function fechar() {
    setNome("");
    setTipo("texto");
    setDestaque(-1);
    setAberto(false);
  }

  function adicionar(chave: string, tipoEscolhido: TipoEscolhivel) {
    if (!ehChaveValida(chave) || existentes.includes(chave)) return;
    executar({ acao: "definir", chave, valor: valorPadrao(tipoEscolhido, hojeIso()) });
    fechar();
  }

  if (!aberto) {
    return (
      <div className="propriedades-rodape">
        <button
          type="button"
          className="propriedades-adicionar"
          onClick={() => setAberto(true)}
        >
          <Plus className="lucide" aria-hidden /> Adicionar propriedade
        </button>
      </div>
    );
  }

  const IconeTipo = ICONES_DE_TIPO[tipo];

  return (
    <div
      ref={linha}
      className="propriedades-linha propriedades-linha-nova"
      role="group"
      aria-label="Adicionar propriedade"
      onBlur={(e) => {
        // O foco ficou dentro da linha (campo, tipo, sugestão): nada a fazer.
        if (e.relatedTarget instanceof Node && linha.current?.contains(e.relatedTarget)) return;
        if (valido) adicionar(nome, tipo);
        else fechar();
      }}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          fechar();
        }
      }}
    >
      <div className="propriedades-nome">
        <span className="propriedades-tipo" title={`Tipo: ${rotuloDoTipo(tipo)}`}>
          <IconeTipo className="lucide" aria-hidden />
          <select
            className="propriedades-tipo-select"
            aria-label="Tipo da nova propriedade"
            value={tipo}
            onChange={(e) => setTipo(e.target.value as TipoEscolhivel)}
          >
            {TIPOS_ESCOLHIVEIS.map((t) => (
              <option key={t} value={t}>
                {rotuloDoTipo(t)}
              </option>
            ))}
          </select>
        </span>
        <input
          ref={campoNome}
          className="propriedades-chave propriedades-chave-nova"
          aria-label="Nome da nova propriedade"
          aria-invalid={nome !== "" && !valido}
          autoComplete="off"
          value={nome}
          onChange={(e) => {
            setNome(e.target.value);
            setDestaque(-1);
          }}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown" && sugestoes.length > 0) {
              e.preventDefault();
              setDestaque((d) => (d + 1) % sugestoes.length);
            } else if (e.key === "ArrowUp" && sugestoes.length > 0) {
              e.preventDefault();
              setDestaque((d) => (d <= 0 ? sugestoes.length - 1 : d - 1));
            } else if (e.key === "Enter") {
              e.preventDefault();
              const escolhida = sugestoes[destaque];
              const igual = conhecidas.find((c) => c.chave === nome);
              if (escolhida) adicionar(escolhida.chave, tipoEscolhivel(escolhida.tipo));
              else if (valido) adicionar(nome, igual ? tipoEscolhivel(igual.tipo) : tipo);
            }
          }}
        />
      </div>
      <div className="propriedades-valor">
        <span className="propriedades-sem-valor">Sem valor</span>
      </div>
      {sugestoes.length > 0 && (
        <ul className="propriedades-sugestoes" role="listbox" aria-label="Propriedades conhecidas">
          {sugestoes.map((sugestao, indice) => {
            const Icone = ICONES_DE_TIPO[tipoEscolhivel(sugestao.tipo)];
            return (
              <li key={sugestao.chave} role="presentation">
                <button
                  type="button"
                  role="option"
                  aria-selected={indice === destaque}
                  ref={(el) => {
                    if (indice === destaque) el?.scrollIntoView({ block: "nearest" });
                  }}
                  className="propriedades-sugestao"
                  // mouseDown evita tirar o foco do campo antes do clique.
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => adicionar(sugestao.chave, tipoEscolhivel(sugestao.tipo))}
                >
                  <Icone className="lucide" aria-hidden />
                  {sugestao.chave}
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}

/** Painel de propriedades (frontmatter) acima do texto da nota. */
export function PainelPropriedades({
  bloco,
  somenteLeitura,
  aoEditar,
  lerPropriedades = propriedadesLer,
  carregarConhecidas = propriedadesConhecidas,
}: {
  bloco: string;
  somenteLeitura: boolean;
  aoEditar: (edicao: EdicaoPropriedade) => Promise<void>;
  lerPropriedades?: (texto: string) => Promise<Propriedades>;
  carregarConhecidas?: () => Promise<PropriedadeConhecida[]>;
}) {
  const [recolhido, setRecolhido] = useState(lerRecolhido);
  const [propriedades, setPropriedades] = useState<Propriedades | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const contador = useRef(0);

  // Lê as propriedades 120 ms depois de cada mudança do bloco.
  useEffect(() => {
    const numero = ++contador.current;
    const espera = setTimeout(() => {
      lerPropriedades(bloco).then(
        (lidas) => {
          if (numero === contador.current) setPropriedades(lidas);
        },
        () => {
          // Leitura que falhou mantém o que já estava na tela.
        },
      );
    }, 120);
    return () => {
      clearTimeout(espera);
    };
  }, [bloco, lerPropriedades]);

  function alternar() {
    const novo = !recolhido;
    setRecolhido(novo);
    gravarRecolhido(novo);
  }

  function executar(edicao: EdicaoPropriedade) {
    aoEditar(edicao).then(
      () => setErro(null),
      (e: unknown) => setErro(mensagemDeErro(e)),
    );
  }

  const Seta = recolhido ? ChevronRight : ChevronDown;
  const frontmatterInvalido = propriedades !== null && !propriedades.valida;
  const temErro = Boolean(erro) || frontmatterInvalido;
  const totalPropriedades =
    propriedades && propriedades.valida && propriedades.existe ? propriedades.itens.length : 0;

  let corpo = null;
  if (!recolhido && propriedades) {
    if (!propriedades.valida) {
      corpo = (
        <div className="propriedades-corpo">
          <p role="alert" className="propriedades-aviso">
            Não consegui ler o frontmatter: {propriedades.erro}. Edite no modo
            Fonte.
          </p>
        </div>
      );
    } else {
      corpo = (
        <div className="propriedades-corpo">
          {!propriedades.existe && (
            <p className="legenda propriedades-vazio">
              Esta nota não tem propriedades.
            </p>
          )}
          {propriedades.existe && (
            <div className="propriedades-grade">
              {propriedades.itens.map((item) => (
                <LinhaPropriedade
                  key={`${item.chave}:${JSON.stringify(item.valor)}`}
                  item={item}
                  somenteLeitura={somenteLeitura}
                  executar={executar}
                />
              ))}
            </div>
          )}
          {!somenteLeitura && (
            <FormularioAdicionar
              existentes={propriedades.itens.map((item) => item.chave)}
              executar={executar}
              carregarConhecidas={carregarConhecidas}
            />
          )}
        </div>
      );
    }
  }

  return (
    <section className="propriedades" aria-label="Propriedades da nota">
      <div
        className={temErro ? "propriedades-caixa propriedades-caixa-erro" : "propriedades-caixa"}
        data-recolhido={recolhido ? "true" : "false"}
      >
        <button
          type="button"
          className="propriedades-cabecalho"
          aria-expanded={!recolhido}
          onClick={alternar}
        >
          <Seta className="propriedades-cabecalho-seta" strokeWidth={1.75} aria-hidden />
          <span className="propriedades-cabecalho-titulo">Propriedades</span>
          {totalPropriedades > 0 && (
            <span className="propriedades-contagem">{totalPropriedades}</span>
          )}
          {recolhido && frontmatterInvalido && (
            <span className="propriedades-estado-erro">Erro no frontmatter</span>
          )}
        </button>
        {corpo}
        {erro && (
          <p role="alert" className="propriedades-aviso propriedades-aviso-externo">
            {erro}
          </p>
        )}
      </div>
    </section>
  );
}
