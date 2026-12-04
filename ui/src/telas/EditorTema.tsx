import { useEffect, useState, type CSSProperties } from "react";
import { FileText, Search, Settings } from "lucide-react";
import {
  listarTemas,
  mensagemDeErro,
  salvarTema,
  variaveisTema,
  type MapaVariaveis,
  type TemaListado,
} from "../api";
import { CONTRASTE_MINIMO, contraste, formatarContraste, normalizarHex } from "../tema/cores";
import {
  CORES_EDITAVEIS,
  FONTES_INTERFACE,
  FONTES_NOTA,
  PARES_CONTRASTE,
  cantoDosRaios,
  estiloDePrevia,
  raiosDoCanto,
  tracoDosIcones,
  type OpcaoFonte,
} from "../tema/variaveis";

type ModoEditado = "claro" | "escuro";

/** Mesma regra do núcleo: minúsculas, sem acentos, não [a-z0-9] vira "-", colapsa e apara. */
function gerarSlug(nome: string): string {
  return nome
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
}

function SeletorFonte({
  rotulo,
  opcoes,
  valor,
  aoMudar,
}: {
  rotulo: string;
  opcoes: OpcaoFonte[];
  valor: string;
  aoMudar: (valor: string) => void;
}) {
  const conhecida = opcoes.some((o) => o.valor === valor);
  return (
    <label className="grupo-campo">
      <span className="rotulo">{rotulo}</span>
      <select className="campo" value={valor} onChange={(e) => aoMudar(e.target.value)}>
        {!conhecida && <option value={valor}>Personalizada</option>}
        {opcoes.map((o) => (
          <option key={o.valor} value={o.valor}>
            {o.rotulo}
          </option>
        ))}
      </select>
    </label>
  );
}

export function EditorTema({
  idOrigem,
  aoFechar,
  aoSalvar,
}: {
  idOrigem: string;
  aoFechar: () => void;
  aoSalvar: (tema: TemaListado) => void;
}) {
  const [origem, setOrigem] = useState<TemaListado | null>(null);
  const [comuns, setComuns] = useState<MapaVariaveis>({});
  const [claro, setClaro] = useState<MapaVariaveis>({});
  const [escuro, setEscuro] = useState<MapaVariaveis>({});
  const [modoEditado, setModoEditado] = useState<ModoEditado>("claro");
  const [nome, setNome] = useState("");
  const [erro, setErro] = useState<string | null>(null);
  const [salvando, setSalvando] = useState(false);
  const [carregando, setCarregando] = useState(true);
  const [rascunhos, setRascunhos] = useState<Record<string, string>>({});

  useEffect(() => {
    let ativo = true;
    Promise.all([variaveisTema(idOrigem), listarTemas()])
      .then(([variaveis, lista]) => {
        if (!ativo) return;
        const tema = lista.temas.find((t) => t.id === idOrigem);
        if (!tema) {
          setErro("Tema de origem não encontrado.");
          setCarregando(false);
          return;
        }
        setOrigem(tema);
        setComuns({ ...variaveis.comuns });
        setClaro({ ...variaveis.claro });
        setEscuro({ ...variaveis.escuro });
        setModoEditado(Object.keys(variaveis.claro).length === 0 ? "escuro" : "claro");
        setNome(tema.origem === "instalado" ? tema.manifesto.nome : `${tema.manifesto.nome} (cópia)`);
        setCarregando(false);
      })
      .catch((e) => {
        if (!ativo) return;
        setErro(mensagemDeErro(e));
        setCarregando(false);
      });
    return () => {
      ativo = false;
    };
  }, [idOrigem]);

  const mapaModo = modoEditado === "claro" ? claro : escuro;

  function definirCor(variavel: string, valor: string) {
    const atualiza = (mapa: MapaVariaveis) => ({ ...mapa, [variavel]: valor });
    if (modoEditado === "claro") setClaro(atualiza);
    else setEscuro(atualiza);
  }

  function chaveRascunho(variavel: string): string {
    return `${modoEditado}:${variavel}`;
  }

  function digitarCor(variavel: string, texto: string) {
    setRascunhos((r) => ({ ...r, [chaveRascunho(variavel)]: texto }));
    const hex = normalizarHex(texto);
    if (hex !== null) definirCor(variavel, hex);
  }

  function escolherCor(variavel: string, hex: string) {
    setRascunhos((r) => ({ ...r, [chaveRascunho(variavel)]: hex }));
    definirCor(variavel, hex);
  }

  async function salvar() {
    if (!origem) return;
    setErro(null);
    setSalvando(true);
    try {
      const sobrescrever = origem.origem === "instalado" && gerarSlug(nome) === idOrigem;
      const tema = await salvarTema({ nome, autor: "", comuns, claro, escuro }, sobrescrever);
      aoSalvar(tema);
    } catch (e) {
      setErro(mensagemDeErro(e));
    } finally {
      setSalvando(false);
    }
  }

  if (carregando) {
    return (
      <div className="conteudo-tela">
        <p className="legenda">Carregando...</p>
      </div>
    );
  }

  if (!origem) {
    return (
      <div className="conteudo-tela">
        {erro && (
          <p className="erro" role="alert">
            {erro}
          </p>
        )}
        <div className="linha-botoes">
          <button className="botao" type="button" onClick={aoFechar}>
            Voltar
          </button>
        </div>
      </div>
    );
  }

  const fonteInterface = comuns["font-sans"] ?? "";
  const fonteNota = comuns["font-note"] ?? "";
  const canto = cantoDosRaios(comuns);
  const traco = tracoDosIcones(comuns);

  return (
    <div className="conteudo-tela">
      <div className="linha-botoes" style={{ justifyContent: "space-between", alignItems: "center" }}>
        <h1>{`Editar "${nome}"`}</h1>
        <button className="botao" type="button" onClick={aoFechar}>
          Voltar
        </button>
      </div>

      {erro && (
        <p className="erro" role="alert">
          {erro}
        </p>
      )}

      <div className="editor-tema">
        <div className="grupo-titulo" style={{ gap: "var(--space-4)" }}>
          <label className="grupo-campo">
            <span className="rotulo">Nome do tema</span>
            <input className="campo" type="text" value={nome} onChange={(e) => setNome(e.target.value)} />
          </label>

          <div className="segmentado" role="group" aria-label="Modo editado">
            <button type="button" aria-pressed={modoEditado === "claro"} onClick={() => setModoEditado("claro")}>
              Claro
            </button>
            <button
              type="button"
              aria-pressed={modoEditado === "escuro"}
              onClick={() => setModoEditado("escuro")}
            >
              Escuro
            </button>
          </div>

          <div className="grupo-campo">
            <span className="rotulo">Cores</span>
            {CORES_EDITAVEIS.map((cor) => {
              const valor = mapaModo[cor.nome] ?? "";
              const rascunho = rascunhos[chaveRascunho(cor.nome)];
              const texto = rascunho ?? valor;
              const invalido = rascunho !== undefined && normalizarHex(rascunho) === null;
              const seletor = normalizarHex(valor) ?? normalizarHex(mapaModo["bg"] ?? "") ?? "";
              return (
                <div key={cor.nome} className="grupo-campo" style={{ gap: "var(--space-1)" }}>
                  <div className="linha-cor">
                    <span className="amostra-cor" style={{ background: valor }} />
                    <span>
                      {cor.rotulo} <span className="mono">--{cor.nome}</span>
                    </span>
                    <span className="linha-botoes" style={{ flexWrap: "nowrap", alignItems: "center" }}>
                      <input
                        type="color"
                        aria-label={`Escolher cor de ${cor.rotulo}`}
                        value={seletor}
                        onChange={(e) => escolherCor(cor.nome, e.target.value)}
                      />
                      <input
                        className="campo campo-hex"
                        type="text"
                        aria-label={`Código da cor de ${cor.rotulo}`}
                        value={texto}
                        onChange={(e) => digitarCor(cor.nome, e.target.value)}
                      />
                    </span>
                  </div>
                  {invalido && <p className="erro">Use #rgb ou #rrggbb.</p>}
                </div>
              );
            })}
          </div>

          <div className="grupo-campo" style={{ gap: "var(--space-1)" }}>
            <span className="rotulo">Contraste</span>
            {PARES_CONTRASTE.map((par) => {
              const frente = normalizarHex(mapaModo[par.frente] ?? "");
              const fundo = normalizarHex(mapaModo[par.fundo] ?? "");
              if (frente === null || fundo === null) return null;
              const razao = contraste(frente, fundo);
              const ok = razao >= CONTRASTE_MINIMO;
              return (
                <p key={`${par.frente}-${par.fundo}`} className={ok ? "contraste-ok" : "contraste-baixo"}>
                  {par.rotulo}: {formatarContraste(razao)}
                  {ok ? "" : " (abaixo de 4,5:1)"}
                </p>
              );
            })}
          </div>

          <SeletorFonte
            rotulo="Fonte da interface"
            opcoes={FONTES_INTERFACE}
            valor={fonteInterface}
            aoMudar={(v) => setComuns((c) => ({ ...c, "font-sans": v }))}
          />
          <SeletorFonte
            rotulo="Fonte das notas"
            opcoes={FONTES_NOTA}
            valor={fonteNota}
            aoMudar={(v) => setComuns((c) => ({ ...c, "font-note": v }))}
          />

          <label className="grupo-campo">
            <span className="rotulo">Cantos: {canto} px</span>
            <input
              type="range"
              min={0}
              max={16}
              step={1}
              value={canto}
              onChange={(e) => {
                const n = Number(e.target.value);
                setComuns((c) => ({ ...c, ...raiosDoCanto(n) }));
              }}
            />
          </label>

          <label className="grupo-campo">
            <span className="rotulo">Traço dos ícones: {traco}</span>
            <input
              type="range"
              min={1}
              max={2.5}
              step={0.25}
              value={traco}
              onChange={(e) => {
                const n = Number(e.target.value);
                setComuns((c) => ({ ...c, "icon-stroke": String(n) }));
              }}
            />
          </label>

          <div className="linha-botoes">
            <button className="botao" type="button" onClick={aoFechar} disabled={salvando}>
              Cancelar
            </button>
            <button
              className="botao botao-primario"
              type="button"
              onClick={() => void salvar()}
              disabled={salvando}
            >
              {salvando ? "Salvando..." : "Salvar como tema"}
            </button>
          </div>
        </div>

        <div className="grupo-campo">
          <span className="rotulo">Prévia</span>
          <div
            className="previa-tema"
            data-theme={modoEditado === "claro" ? "light" : "dark"}
            style={estiloDePrevia(comuns, mapaModo) as CSSProperties}
          >
            <div className="previa-barra">
              <span className="previa-icone previa-icone-ativo">
                <FileText className="icone-sm" aria-hidden />
              </span>
              <span className="previa-icone">
                <Search className="icone-sm" aria-hidden />
              </span>
              <span className="previa-icone">
                <Settings className="icone-sm" aria-hidden />
              </span>
            </div>
            <div className="previa-arvore">
              <span className="previa-item">Clientes</span>
              <span className="previa-item previa-item-sel">Proposta</span>
              <span className="previa-item">Projetos</span>
            </div>
            <div className="previa-tema-nota">
              <strong>Proposta de suporte</strong>
              <p>
                Para <span className="previa-ref">{"{{Cliente A.cnpj}}"}</span> com{" "}
                <span className="previa-link">kickoff</span>.
              </p>
              <div className="linha-botoes">
                <span className="previa-botao">Recusar</span>
                <span className="previa-botao previa-botao-primario">Aceitar</span>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
