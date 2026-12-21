import { useCallback, useEffect, useId, useState } from "react";
import { ArrowRightLeft, FolderGit2, Pencil, Plus, ShieldCheck, Trash2, User, Globe, Loader2 } from "lucide-react";
import {
  aprendizadoAplicarMigracao,
  aprendizadoDefinirOrcamentos,
  aprendizadoDefinirSsot,
  aprendizadoEstadoArquivoMemoria,
  aprendizadoMemoriasProjetos,
  aprendizadoMutarMemoria,
  aprendizadoOrcamentos,
  aprendizadoPreviaMigracao,
  aprendizadoSituacaoSsot,
  mensagemDeErro,
  type EstadoEscopoMemoria,
  type MemoriaProjeto,
  type OperacaoMemoria,
  type OrcamentosMemoria,
  type PreviaMigracao,
  type RelatorioSsot,
  type ResultadoMutacaoMemoria,
  type SituacaoSsot,
} from "../../api";
import { ModalConfirmacao } from "../comum/Modal";
import { avisar } from "../comum/avisos";
import { BarraUso } from "./BarraUso";
import { usoAoVivo } from "./logicaAprendizado";

/** Arquivos fixos da Memória curada. */
export const RELATIVO_USUARIO = "Knowledge/Memoria/USER.md";
export const RELATIVO_GLOBAL = "Knowledge/Memoria/MEMORY.md";

const ICONE = { className: "icone-sm", strokeWidth: 1.75, "aria-hidden": true } as const;

type Retorno = { tipo: "sucesso" | "erro" | "info"; texto: string } | null;

/** Texto do resultado de uma gravação na Memória curada. */
function textoDoResultado(r: ResultadoMutacaoMemoria): Retorno {
  if (r.resultado === "aplicada") return { tipo: "sucesso", texto: "Memória curada atualizada e registrada no Registro de mutações." };
  if (r.resultado === "sem_mudanca") return { tipo: "info", texto: "Nada mudou: o texto já estava na memória." };
  return {
    tipo: "erro",
    texto: `Não coube no orçamento: passaria de ${r.orcamento.toLocaleString("pt-BR")} caracteres em ${r.excesso.toLocaleString("pt-BR")}. Nada foi gravado.`,
  };
}

function nomeDoProjeto(m: MemoriaProjeto): string {
  if (m.projeto) return m.projeto;
  if (m.repositorio) return m.repositorio.split(/[\\/]/).filter(Boolean).pop() ?? m.repositorio;
  return m.relativo;
}

/** Editor de uma entrada (nova ou existente) com a barra de uso ao vivo. */
function EditorEntrada({
  estado,
  original,
  aoSalvar,
  aoCancelar,
  ocupado,
}: {
  estado: EstadoEscopoMemoria;
  original: string | null;
  aoSalvar: (texto: string) => void;
  aoCancelar?: () => void;
  ocupado: boolean;
}) {
  const id = useId();
  const [rascunho, setRascunho] = useState(original ?? "");
  const uso = usoAoVivo(estado.caracteres, estado.orcamento, estado.entradas, original, rascunho);
  const vazio = rascunho.trim() === "";
  const igual = original !== null && rascunho.trim() === original.trim();
  return (
    <div className="apr-editor">
      <label className="rotulo" htmlFor={id}>
        {original === null ? "Nova entrada" : "Editar entrada"}
      </label>
      <textarea
        id={id}
        className="campo apr-editor-texto"
        value={rascunho}
        rows={original === null ? 2 : 3}
        placeholder="Um fato durável e curto (preferência, convenção, caminho confirmado)."
        onChange={(e) => setRascunho(e.target.value)}
      />
      <BarraUso caracteres={uso.caracteres} orcamento={uso.orcamento} rotulo="Uso do orçamento com o rascunho" />
      <div className="linha-botoes">
        <button
          type="button"
          className="botao botao-primario"
          disabled={ocupado || vazio || igual || uso.faixa === "estouro"}
          onClick={() => aoSalvar(rascunho.trim())}
        >
          {original === null ? <Plus {...ICONE} /> : null}
          {original === null ? "Adicionar" : "Salvar"}
        </button>
        {aoCancelar ? (
          <button type="button" className="botao" onClick={aoCancelar} disabled={ocupado}>
            Cancelar
          </button>
        ) : null}
      </div>
    </div>
  );
}

/** Painel do arquivo escolhido: barra de uso, entradas editáveis e entrada nova. */
function PainelArquivo({
  relativo,
  versao,
  aoMudar,
}: {
  relativo: string;
  /** Muda quando outra seção altera a memória ou os orçamentos: recarrega o arquivo. */
  versao: number;
  aoMudar: () => void;
}) {
  const [estado, setEstado] = useState<EstadoEscopoMemoria | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [editando, setEditando] = useState<number | null>(null);
  const [removendo, setRemovendo] = useState<string | null>(null);
  const [ocupado, setOcupado] = useState(false);
  const [retorno, setRetorno] = useState<Retorno>(null);
  const [versaoNova, setVersaoNova] = useState(0);

  const carregar = useCallback(async () => {
    try {
      setEstado(await aprendizadoEstadoArquivoMemoria(relativo));
      setErro(null);
    } catch (e) {
      setErro(mensagemDeErro(e));
    }
  }, [relativo]);

  useEffect(() => {
    setEditando(null);
    setRetorno(null);
  }, [relativo]);

  useEffect(() => {
    void carregar();
  }, [carregar, versao]);

  async function gravar(operacao: OperacaoMemoria) {
    setOcupado(true);
    try {
      const r = await aprendizadoMutarMemoria(relativo, [operacao]);
      const texto = textoDoResultado(r);
      setRetorno(texto);
      if (texto) avisar(texto.texto, { tipo: texto.tipo === "erro" ? "erro" : texto.tipo === "sucesso" ? "sucesso" : "info" });
      if (r.resultado === "aplicada") {
        setEditando(null);
        setVersaoNova((v) => v + 1);
        aoMudar();
      }
    } catch (e) {
      setRetorno({ tipo: "erro", texto: mensagemDeErro(e) });
    } finally {
      setOcupado(false);
    }
  }

  if (erro) return <p className="erro" role="alert">{erro}</p>;
  if (!estado) return <p className="apr-carregando"><Loader2 className="icone-sm sessoes-girando" strokeWidth={1.75} aria-hidden /> Carregando a memória…</p>;
  const lista = estado.lista ?? [];
  return (
    <section className="apr-arquivo" aria-label={`Memória ${estado.alvo.relativo}`}>
      <header className="apr-arquivo-cabecalho">
        <h3 className="apr-arquivo-titulo mono">{estado.alvo.relativo}</h3>
        <BarraUso caracteres={estado.caracteres} orcamento={estado.orcamento} rotulo="Uso do orçamento" />
      </header>
      {retorno ? (
        <p className={retorno.tipo === "erro" ? "erro" : retorno.tipo === "sucesso" ? "texto-sucesso" : "apr-info"} role="status">
          {retorno.texto}
        </p>
      ) : null}
      {lista.length === 0 ? (
        <p className="apr-vazio">Nenhuma entrada ainda. Adicione fatos duráveis abaixo ou deixe o Revisor em segundo plano aprender com as sessões.</p>
      ) : (
        <ol className="apr-entradas">
          {lista.map((entrada) => (
            <li key={`${entrada.indice}-${entrada.texto}`} className="apr-entrada">
              {editando === entrada.indice ? (
                <EditorEntrada
                  estado={estado}
                  original={entrada.texto}
                  ocupado={ocupado}
                  aoCancelar={() => setEditando(null)}
                  aoSalvar={(texto) => void gravar({ action: "patch", old_text: entrada.texto, new_text: texto })}
                />
              ) : (
                <>
                  <p className="apr-entrada-texto texto-quebra-linhas">{entrada.texto}</p>
                  <div className="apr-entrada-acoes">
                    <span className="apr-entrada-meta">{entrada.caracteres} caracteres</span>
                    <button
                      type="button"
                      className="botao-icone"
                      aria-label={`Editar a entrada ${entrada.indice}`}
                      title="Editar"
                      onClick={() => setEditando(entrada.indice)}
                    >
                      <Pencil {...ICONE} />
                    </button>
                    <button
                      type="button"
                      className="botao-icone"
                      aria-label={`Remover a entrada ${entrada.indice}`}
                      title="Remover"
                      onClick={() => setRemovendo(entrada.texto)}
                    >
                      <Trash2 {...ICONE} />
                    </button>
                  </div>
                </>
              )}
            </li>
          ))}
        </ol>
      )}
      <EditorEntrada
        key={`nova-${versaoNova}-${relativo}`}
        estado={estado}
        original={null}
        ocupado={ocupado}
        aoSalvar={(texto) => void gravar({ action: "add", content: texto })}
      />
      {removendo !== null ? (
        <ModalConfirmacao
          titulo="Remover esta entrada?"
          texto={`"${removendo.slice(0, 200)}" sai da Memória curada. A remoção fica no Registro de mutações e pode ser desfeita em Histórico & Rollback.`}
          rotuloConfirmar="Remover"
          perigo
          aoCancelar={() => setRemovendo(null)}
          aoConfirmar={() => {
            const trecho = removendo;
            setRemovendo(null);
            void gravar({ action: "remove", old_text: trecho });
          }}
        />
      ) : null}
    </section>
  );
}

/** Orçamentos de caracteres de cada escopo. */
function SecaoOrcamentos({ aoMudar }: { aoMudar: () => void }) {
  const [valores, setValores] = useState<OrcamentosMemoria | null>(null);
  const [retorno, setRetorno] = useState<Retorno>(null);
  const idBase = useId();

  useEffect(() => {
    aprendizadoOrcamentos()
      .then(setValores)
      .catch((e: unknown) => setRetorno({ tipo: "erro", texto: mensagemDeErro(e) }));
  }, []);

  if (!valores) return retorno ? <p className="erro">{retorno.texto}</p> : null;
  const campos: { chave: keyof OrcamentosMemoria; rotulo: string }[] = [
    { chave: "usuario", rotulo: "Perfil (USER.md)" },
    { chave: "global", rotulo: "Global (MEMORY.md)" },
    { chave: "projeto", rotulo: "Projeto ou Repositório" },
  ];
  async function salvar() {
    if (!valores) return;
    try {
      setValores(await aprendizadoDefinirOrcamentos(valores));
      setRetorno({ tipo: "sucesso", texto: "Orçamentos salvos." });
      aoMudar();
    } catch (e) {
      setRetorno({ tipo: "erro", texto: mensagemDeErro(e) });
    }
  }
  return (
    <section className="cartao apr-secao" aria-labelledby={`${idBase}-titulo`}>
      <h3 id={`${idBase}-titulo`} className="apr-secao-titulo">Orçamento de caracteres</h3>
      <p className="apr-secao-meta">Limite de cada arquivo, entre 200 e 20.000 caracteres. O Snapshot congelado injeta só o que cabe.</p>
      <div className="apr-orcamentos">
        {campos.map(({ chave, rotulo }) => (
          <label key={chave} className="grupo-campo">
            <span className="rotulo">{rotulo}</span>
            <input
              className="campo campo-curto"
              type="number"
              min={200}
              max={20000}
              step={100}
              value={valores[chave]}
              onChange={(e) => setValores({ ...valores, [chave]: Number(e.target.value) })}
            />
          </label>
        ))}
      </div>
      <div className="linha-botoes">
        <button type="button" className="botao" onClick={() => void salvar()}>
          Salvar orçamentos
        </button>
      </div>
      {retorno ? <p className={retorno.tipo === "erro" ? "erro" : "texto-sucesso"} role="status">{retorno.texto}</p> : null}
    </section>
  );
}

/** Migração assistida do perfil "Sobre mim" para o USER.md, com prévia e seleção. */
function SecaoMigracao({ aoMudar }: { aoMudar: () => void }) {
  const [previa, setPrevia] = useState<PreviaMigracao | null>(null);
  const [escolhidas, setEscolhidas] = useState<Set<string>>(new Set());
  const [ocupado, setOcupado] = useState(false);
  const [retorno, setRetorno] = useState<Retorno>(null);

  async function verPrevia() {
    setOcupado(true);
    setRetorno(null);
    try {
      const p = await aprendizadoPreviaMigracao();
      setPrevia(p);
      setEscolhidas(new Set(p.selecionadas));
    } catch (e) {
      setRetorno({ tipo: "erro", texto: mensagemDeErro(e) });
    } finally {
      setOcupado(false);
    }
  }

  async function migrar() {
    if (!previa) return;
    setOcupado(true);
    try {
      const ordem = [...previa.selecionadas, ...previa.excedentes].filter((t) => escolhidas.has(t));
      const r = await aprendizadoAplicarMigracao(ordem);
      const texto = textoDoResultado(r);
      setRetorno(texto);
      if (r.resultado === "aplicada") {
        setPrevia(null);
        avisar("Sobre mim migrado para o USER.md.", { tipo: "sucesso" });
        aoMudar();
      }
    } catch (e) {
      setRetorno({ tipo: "erro", texto: mensagemDeErro(e) });
    } finally {
      setOcupado(false);
    }
  }

  function alternar(texto: string) {
    setEscolhidas((atual) => {
      const nova = new Set(atual);
      if (nova.has(texto)) nova.delete(texto);
      else nova.add(texto);
      return nova;
    });
  }

  const todas = previa ? [...previa.selecionadas, ...previa.excedentes] : [];
  const escolhidasCaracteres = todas
    .filter((t) => escolhidas.has(t))
    .reduce((soma, t, i) => soma + Array.from(t).length + (i > 0 || (previa?.caracteres_atuais ?? 0) > 0 ? 3 : 0), 0);
  return (
    <section className="cartao apr-secao" aria-label="Migração do Sobre mim">
      <h3 className="apr-secao-titulo">
        <ArrowRightLeft {...ICONE} /> Migração do Sobre mim
      </h3>
      <p className="apr-secao-meta">Copia o perfil para o USER.md dentro do orçamento. As notas de origem não são alteradas.</p>
      {previa === null ? (
        <div className="linha-botoes">
          <button type="button" className="botao" disabled={ocupado} onClick={() => void verPrevia()}>
            Ver prévia da migração
          </button>
        </div>
      ) : (
        <div className="apr-previa">
          <p className="apr-secao-meta">
            {previa.fontes.length === 0
              ? "Nenhuma nota de perfil encontrada."
              : `Fontes: ${previa.fontes.map((f) => `${f.relativo} (${f.entradas})`).join(", ")}.`}{" "}
            {previa.duplicadas > 0 ? `${previa.duplicadas} já estão no USER.md. ` : ""}
            {previa.recusadas > 0 ? `${previa.recusadas} recusadas pela varredura de segurança.` : ""}
          </p>
          {todas.length === 0 ? (
            <p className="apr-vazio">Nada novo para migrar.</p>
          ) : (
            <ul className="apr-previa-lista">
              {todas.map((texto) => (
                <li key={texto}>
                  <label className="apr-previa-item">
                    <input type="checkbox" checked={escolhidas.has(texto)} onChange={() => alternar(texto)} />
                    <span className="texto-quebra-linhas">{texto}</span>
                    {previa.excedentes.includes(texto) ? <span className="selo-situacao">não cabe</span> : null}
                  </label>
                </li>
              ))}
            </ul>
          )}
          <BarraUso
            caracteres={previa.caracteres_atuais + escolhidasCaracteres}
            orcamento={previa.orcamento}
            rotulo="Uso do USER.md após a migração"
          />
          <div className="linha-botoes">
            <button
              type="button"
              className="botao botao-primario"
              disabled={ocupado || escolhidas.size === 0}
              onClick={() => void migrar()}
            >
              Migrar selecionadas
            </button>
            <button type="button" className="botao" disabled={ocupado} onClick={() => setPrevia(null)}>
              Cancelar
            </button>
          </div>
        </div>
      )}
      {retorno ? (
        <p className={retorno.tipo === "erro" ? "erro" : retorno.tipo === "sucesso" ? "texto-sucesso" : "apr-info"} role="status">
          {retorno.texto}
        </p>
      ) : null}
    </section>
  );
}

/** Controle explícito da Fonte Única da Verdade (Claude Code e Codex), com backup antes. */
function SecaoSsot() {
  const [situacao, setSituacao] = useState<SituacaoSsot | null>(null);
  const [relatorio, setRelatorio] = useState<RelatorioSsot | null>(null);
  const [pedido, setPedido] = useState<boolean | null>(null);
  const [erro, setErro] = useState<string | null>(null);

  useEffect(() => {
    aprendizadoSituacaoSsot()
      .then(setSituacao)
      .catch((e: unknown) => setErro(mensagemDeErro(e)));
  }, []);

  async function aplicar(ligar: boolean) {
    setPedido(null);
    try {
      const r = await aprendizadoDefinirSsot(ligar);
      setRelatorio(r);
      setSituacao(r.situacao);
      setErro(null);
      avisar(ligar ? "Fonte Única da Verdade ligada." : "Fonte Única da Verdade desligada.", { tipo: "sucesso" });
    } catch (e) {
      setErro(mensagemDeErro(e));
    }
  }

  const ligada = situacao !== null && (situacao.claude.ligado || situacao.codex.ligado);
  const agentes = situacao
    ? ([
        ["Claude Code", situacao.claude],
        ["Codex", situacao.codex],
      ] as const)
    : [];
  return (
    <section className="cartao apr-secao" aria-label="Fonte Única da Verdade">
      <h3 className="apr-secao-titulo">
        <ShieldCheck {...ICONE} /> Fonte Única da Verdade
      </h3>
      <p className="apr-secao-meta">
        Desliga a memória automática do Claude Code e põe a diretriz da Memória curada no AGENTS.md do Codex. Antes de gravar,
        o app faz backup de cada arquivo na pasta de backups do app.
      </p>
      {erro ? <p className="erro" role="alert">{erro}</p> : null}
      {situacao ? (
        <>
          <ul className="apr-ssot-lista">
            {agentes.map(([nome, s]) => (
              <li key={nome} className="apr-ssot-item">
                <strong>{nome}</strong>
                <span className={s.ligado ? "selo-situacao selo-situacao-ok" : "selo-situacao"}>
                  {!s.instalado ? "não instalado" : s.ligado ? "ligada" : "desligada"}
                </span>
                <span className="apr-entrada-meta mono">{s.arquivo}</span>
              </li>
            ))}
          </ul>
          <div className="linha-botoes">
            <button
              type="button"
              className={ligada ? "botao" : "botao botao-primario"}
              role="switch"
              aria-checked={ligada}
              onClick={() => setPedido(!ligada)}
            >
              {ligada ? "Desligar a Fonte Única da Verdade" : "Ligar a Fonte Única da Verdade"}
            </button>
          </div>
        </>
      ) : null}
      {relatorio ? (
        <ul className="apr-relatorio" role="status">
          <li>Claude Code: {relatorio.claude}</li>
          <li>Codex: {relatorio.codex}</li>
        </ul>
      ) : null}
      {pedido !== null ? (
        <ModalConfirmacao
          titulo={pedido ? "Ligar a Fonte Única da Verdade?" : "Desligar a Fonte Única da Verdade?"}
          texto={
            pedido
              ? "O app grava autoMemoryEnabled: false no settings.json do Claude Code e a diretriz no AGENTS.md do Codex, com backup antes de cada arquivo."
              : "O app devolve o valor anterior no Claude Code e retira a diretriz do AGENTS.md do Codex, com backup antes de cada arquivo."
          }
          rotuloConfirmar={pedido ? "Ligar" : "Desligar"}
          aoCancelar={() => setPedido(null)}
          aoConfirmar={() => void aplicar(pedido)}
        />
      ) : null}
    </section>
  );
}

/** Aba Memória: escopos à esquerda, arquivo escolhido, orçamentos, migração e SSOT. */
export function AbaMemoria() {
  const [relativo, setRelativo] = useState(RELATIVO_USUARIO);
  const [projetos, setProjetos] = useState<MemoriaProjeto[]>([]);
  const [versao, setVersao] = useState(0);

  useEffect(() => {
    aprendizadoMemoriasProjetos()
      .then(setProjetos)
      .catch(() => setProjetos([]));
  }, [versao]);

  const mudou = useCallback(() => setVersao((v) => v + 1), []);
  const fixos = [
    { relativo: RELATIVO_USUARIO, rotulo: "Perfil", detalhe: "USER.md", icone: User },
    { relativo: RELATIVO_GLOBAL, rotulo: "Global", detalhe: "MEMORY.md", icone: Globe },
  ];
  return (
    <div className="apr-memoria">
      <nav className="apr-escopos" aria-label="Arquivos da Memória curada">
        {fixos.map(({ relativo: r, rotulo, detalhe, icone: Icone }) => (
          <button
            key={r}
            type="button"
            className="apr-escopo"
            aria-pressed={relativo === r}
            onClick={() => setRelativo(r)}
          >
            <Icone {...ICONE} />
            <span className="apr-escopo-texto">
              <strong>{rotulo}</strong>
              <span className="apr-entrada-meta">{detalhe}</span>
            </span>
          </button>
        ))}
        <p className="apr-escopos-grupo">Projetos e Repositórios</p>
        {projetos.length === 0 ? (
          <p className="apr-entrada-meta apr-escopos-vazio">
            Nenhuma memória de Projeto ainda. Ela nasce quando um agente grava no escopo project.
          </p>
        ) : (
          projetos.map((m) => (
            <button
              key={m.relativo}
              type="button"
              className="apr-escopo"
              aria-pressed={relativo === m.relativo}
              title={m.repositorio ?? m.relativo}
              onClick={() => setRelativo(m.relativo)}
            >
              <FolderGit2 {...ICONE} />
              <span className="apr-escopo-texto">
                <strong>{nomeDoProjeto(m)}</strong>
                <BarraUso caracteres={m.caracteres} orcamento={m.orcamento} rotulo={`Uso de ${nomeDoProjeto(m)}`} compacta />
              </span>
            </button>
          ))
        )}
      </nav>
      <div className="apr-memoria-corpo">
        <PainelArquivo key={relativo} relativo={relativo} versao={versao} aoMudar={mudou} />
        <SecaoOrcamentos aoMudar={mudou} />
        <SecaoMigracao aoMudar={mudou} />
        <SecaoSsot />
      </div>
    </div>
  );
}
