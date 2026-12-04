import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { Ban, Check, Pencil, Plus, ShieldQuestion, Trash2, X } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import {
  adicionarRegra,
  catalogoApiResumo,
  editarRegra,
  listarRegras,
  mensagemDeErro,
  removerRegra,
  usoPorTool,
  type AcaoPolitica,
  type Regra,
} from "../../api";
import { Campo } from "../../componentes/Campo";
import { confirmar } from "../../componentes/DialogoConfirmacao";
import { Retorno, useRetorno } from "../../componentes/Retorno";
import { rotuloAcao } from "../../formatos";
import { avisoRegraAmpla, validarCamposRegra } from "../valoresConfig";
import { Carregando } from "./comum";

const ACOES: AcaoPolitica[] = ["permitir", "aprovar", "negar"];

/** Ação nova começa em "Pedir aprovação": é a escolha mais segura para uma regra recém-criada. */
const ACAO_PADRAO: AcaoPolitica = "aprovar";

/** Tools fixas da suíte e curingas habituais para sugerir no autocompletar. */
const TOOLS_SUGERIDAS_PADRAO: readonly string[] = [
  "*",
  "jira_*",
  "bitbucket_*",
  "confluence_*",
  "kanban_*",
  "app_*",
  "git_*",
  "script_*",
  "tools_find",
  "tools_describe",
  "tools_run",
  "search",
  "find",
  "get_section",
  "read_table",
  "list_files",
  "list_folders",
  "list_tags",
  "recent_notes",
  "get_note",
  "propor_edicao_nota",
  "list_templates",
  "get_template_schema",
  "preview_template",
  "create_note_from_template",
  "create_template",
  "ecosystem_list_scripts",
  "ecosystem_run_script",
  "list_ai_scripts",
  "get_script_schema",
  "run_ai_script",
  "kanban_list_boards",
  "kanban_get_board",
  "kanban_create_ticket",
  "kanban_update_ticket",
  "kanban_move_card",
  "kanban_archive_card",
  "http_request",
  "list_secrets",
  "request_secret",
  "list_values",
  "set_value",
];

const SELO_ACAO: Record<AcaoPolitica, { classe: string; icone: LucideIcon }> = {
  permitir: { classe: "selo-acao selo-acao-permitir", icone: Check },
  aprovar: { classe: "selo-acao selo-acao-aprovar", icone: ShieldQuestion },
  negar: { classe: "selo-acao selo-acao-negar", icone: Ban },
};

function SeloAcao({ acao }: { acao: AcaoPolitica }) {
  const { classe, icone: Icone } = SELO_ACAO[acao];
  return (
    <span className={classe}>
      <Icone className="icone-sm" strokeWidth={1.75} aria-hidden />
      {rotuloAcao(acao)}
    </span>
  );
}

export function SecaoPoliticas() {
  const prefixo = useId().replace(/[^A-Za-z0-9_-]/g, "");
  const [regras, setRegras] = useState<Regra[]>([]);
  const [toolsConhecidas, setToolsConhecidas] = useState<string[]>(() => [...TOOLS_SUGERIDAS_PADRAO]);
  const [carregando, setCarregando] = useState(true);
  const [ocupado, setOcupado] = useState(false);
  const [tool, setTool] = useState("");
  const [projeto, setProjeto] = useState("");
  const [acao, setAcao] = useState<AcaoPolitica>(ACAO_PADRAO);
  const [descricao, setDescricao] = useState("");
  const [erroTool, setErroTool] = useState<string | undefined>(undefined);
  const campoTool = useRef<HTMLInputElement>(null);

  // Estado da edição inline de uma regra existente.
  const [editandoId, setEditandoId] = useState<string | null>(null);
  const [toolEdicao, setToolEdicao] = useState("");
  const [projetoEdicao, setProjetoEdicao] = useState("");
  const [acaoEdicao, setAcaoEdicao] = useState<AcaoPolitica>(ACAO_PADRAO);
  const [descricaoEdicao, setDescricaoEdicao] = useState("");
  const [erroToolEdicao, setErroToolEdicao] = useState<string | undefined>(undefined);
  const campoToolEdicao = useRef<HTMLInputElement>(null);

  const retorno = useRetorno();
  const { mostrarErro, limpar } = retorno;

  useEffect(() => {
    let ativo = true;
    listarRegras()
      .then((l) => {
        if (ativo) setRegras(l);
      })
      .catch((e: unknown) => {
        if (ativo) mostrarErro(mensagemDeErro(e));
      })
      .finally(() => {
        if (ativo) setCarregando(false);
      });
    void Promise.allSettled([usoPorTool(90), catalogoApiResumo()]).then(([usoRes, catRes]) => {
      if (!ativo) return;
      const conjunto = new Set<string>(TOOLS_SUGERIDAS_PADRAO);
      if (usoRes.status === "fulfilled") {
        for (const item of usoRes.value) {
          if (item.tool.trim()) conjunto.add(item.tool.trim());
        }
      }
      if (catRes.status === "fulfilled") {
        for (const item of catRes.value.tools) {
          if (item.id.trim()) conjunto.add(item.id.trim());
        }
      }
      setToolsConhecidas(Array.from(conjunto));
    });
    return () => {
      ativo = false;
    };
  }, [mostrarErro]);

  function iniciarEdicao(regra: Regra) {
    limpar();
    setEditandoId(regra.id);
    setToolEdicao(regra.tool);
    setProjetoEdicao(regra.projeto ?? "");
    setAcaoEdicao(regra.acao);
    setDescricaoEdicao(regra.descricao ?? "");
    setErroToolEdicao(undefined);
    requestAnimationFrame(() => campoToolEdicao.current?.focus());
  }

  function cancelarEdicao() {
    setEditandoId(null);
    setErroToolEdicao(undefined);
  }

  async function salvarEdicao(evento: FormEvent, id: string) {
    evento.preventDefault();
    const encontrados = validarCamposRegra({
      tool: toolEdicao,
      projeto: projetoEdicao,
      acao: acaoEdicao,
      descricao: descricaoEdicao,
    });
    if (encontrados.tool) {
      setErroToolEdicao(encontrados.tool);
      campoToolEdicao.current?.focus();
      return;
    }
    setErroToolEdicao(undefined);
    const aviso = avisoRegraAmpla({ tool: toolEdicao, projeto: projetoEdicao, acao: acaoEdicao });
    if (aviso !== null) {
      const confirmado = await confirmar({
        titulo: "Salvar uma regra que nega tudo?",
        mensagem: aviso,
        rotuloConfirmar: "Salvar regra",
        perigosa: true,
      });
      if (!confirmado) return;
    }
    limpar();
    setOcupado(true);
    try {
      setRegras(
        await editarRegra(id, {
          tool: toolEdicao.trim(),
          projeto: projetoEdicao.trim() || null,
          acao: acaoEdicao,
          descricao: descricaoEdicao.trim() || null,
        }),
      );
      setEditandoId(null);
      retorno.mostrarSucesso(`Regra para ${toolEdicao.trim()} atualizada.`);
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    } finally {
      setOcupado(false);
    }
  }

  async function remover(regra: Regra) {
    const confirmado = await confirmar({
      titulo: "Remover regra",
      mensagem: `Remover a regra "${rotuloAcao(regra.acao)}" para ${regra.tool}${
        regra.projeto ? ` no projeto ${regra.projeto}` : " em qualquer projeto"
      }?\nA remoção vale na hora e não pode ser desfeita: para voltar, crie a regra de novo.`,
      rotuloConfirmar: "Remover regra",
      perigosa: true,
    });
    if (!confirmado) return;
    limpar();
    setOcupado(true);
    try {
      setRegras(await removerRegra(regra.id));
      if (editandoId === regra.id) cancelarEdicao();
      retorno.mostrarSucesso(`Regra para ${regra.tool} removida.`);
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    } finally {
      setOcupado(false);
    }
  }

  async function adicionar(evento: FormEvent) {
    evento.preventDefault();
    const encontrados = validarCamposRegra({ tool, projeto, acao, descricao });
    if (encontrados.tool) {
      setErroTool(encontrados.tool);
      campoTool.current?.focus();
      return;
    }
    setErroTool(undefined);
    const aviso = avisoRegraAmpla({ tool, projeto, acao });
    if (aviso !== null) {
      const confirmado = await confirmar({
        titulo: "Criar uma regra que nega tudo?",
        mensagem: aviso,
        rotuloConfirmar: "Criar regra",
        perigosa: true,
      });
      if (!confirmado) return;
    }
    limpar();
    setOcupado(true);
    try {
      setRegras(
        await adicionarRegra({
          tool: tool.trim(),
          projeto: projeto.trim() || null,
          acao,
          descricao: descricao.trim() || null,
        }),
      );
      retorno.mostrarSucesso(`Regra para ${tool.trim()} adicionada.`);
      setTool("");
      setProjeto("");
      setDescricao("");
      setAcao(ACAO_PADRAO);
      campoTool.current?.focus();
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    } finally {
      setOcupado(false);
    }
  }

  return (
    <section className="secao-config" id="cfg-politicas">
      <div className="cartao cartao-agente">
        <h3>Como as regras funcionam</h3>
        <ul className="lista-simples lista-ajuda">
          <li>
            Quando mais de uma regra combina com a mesma chamada, vence a mais restritiva:{" "}
            <strong>Negar</strong> vence <strong>Pedir aprovação</strong>, que vence <strong>Permitir</strong>.
          </li>
          <li>
            O asterisco (*) é o único curinga: <span className="mono">jira_*</span> vale para todas as tools que começam
            com jira_. Maiúsculas e minúsculas não importam.
          </li>
          <li>Sem nenhuma regra, todas as tools são permitidas.</li>
        </ul>
      </div>

      <datalist id={`${prefixo}-lista-tools`}>
        {toolsConhecidas.map((nomeTool) => (
          <option key={nomeTool} value={nomeTool} />
        ))}
      </datalist>

      <form className="cartao cartao-agente" onSubmit={(e) => void adicionar(e)} noValidate>
        <h3>Nova regra</h3>
        <div className="formulario-campos">
          <Campo
            id={`${prefixo}-tool`}
            rotulo="Tool"
            ajuda="Nome da tool. Use * como curinga."
            erro={erroTool}
            aoSair={() => setErroTool(validarCamposRegra({ tool, projeto, acao, descricao }).tool)}
          >
            {(p) => (
              <input
                ref={campoTool}
                className="campo mono"
                type="text"
                list={`${prefixo}-lista-tools`}
                placeholder="Ex.: jira_* ou Clonador*"
                {...p}
                value={tool}
                onChange={(e) => {
                  setTool(e.target.value);
                  setErroTool(undefined);
                }}
              />
            )}
          </Campo>
          <Campo id={`${prefixo}-projeto`} rotulo="Projeto (opcional)" ajuda="Vazio vale para qualquer projeto. * também é curinga.">
            {(p) => (
              <input
                className="campo"
                type="text"
                {...p}
                value={projeto}
                onChange={(e) => setProjeto(e.target.value)}
              />
            )}
          </Campo>
          <Campo id={`${prefixo}-acao`} rotulo="Ação">
            {(p) => (
              <select className="campo" {...p} value={acao} onChange={(e) => setAcao(e.target.value as AcaoPolitica)}>
                {ACOES.map((a) => (
                  <option key={a} value={a}>
                    {rotuloAcao(a)}
                  </option>
                ))}
              </select>
            )}
          </Campo>
          <Campo id={`${prefixo}-descricao`} rotulo="Descrição (opcional)">
            {(p) => (
              <input
                className="campo"
                type="text"
                {...p}
                value={descricao}
                onChange={(e) => setDescricao(e.target.value)}
              />
            )}
          </Campo>
        </div>
        <div className="linha-botoes">
          <button className="botao botao-primario" type="submit" disabled={ocupado}>
            <Plus className="icone-sm" strokeWidth={1.75} aria-hidden />
            Adicionar regra
          </button>
        </div>
        <Retorno retorno={retorno} />
      </form>

      <div className="cartao cartao-agente">
        <h3>Regras ativas ({regras.length})</h3>
        {carregando && <Carregando />}
        {!carregando && regras.length === 0 && (
          <p className="descricao">Nenhuma regra ativa: todas as tools são permitidas.</p>
        )}
        {regras.length > 0 && (
          <ul className="lista-regras">
            {regras.map((r) =>
              editandoId === r.id ? (
                <li key={r.id} className="regra regra-editando">
                  <form className="regra-formulario-edicao" onSubmit={(e) => void salvarEdicao(e, r.id)} noValidate>
                    <div className="formulario-campos">
                      <Campo
                        id={`${prefixo}-editar-tool-${r.id}`}
                        rotulo="Tool"
                        erro={erroToolEdicao}
                        aoSair={() =>
                          setErroToolEdicao(
                            validarCamposRegra({
                              tool: toolEdicao,
                              projeto: projetoEdicao,
                              acao: acaoEdicao,
                              descricao: descricaoEdicao,
                            }).tool,
                          )
                        }
                      >
                        {(p) => (
                          <input
                            ref={campoToolEdicao}
                            className="campo mono"
                            type="text"
                            list={`${prefixo}-lista-tools`}
                            {...p}
                            value={toolEdicao}
                            onChange={(e) => {
                              setToolEdicao(e.target.value);
                              setErroToolEdicao(undefined);
                            }}
                          />
                        )}
                      </Campo>
                      <Campo id={`${prefixo}-editar-projeto-${r.id}`} rotulo="Projeto (opcional)">
                        {(p) => (
                          <input
                            className="campo"
                            type="text"
                            {...p}
                            value={projetoEdicao}
                            onChange={(e) => setProjetoEdicao(e.target.value)}
                          />
                        )}
                      </Campo>
                      <Campo id={`${prefixo}-editar-acao-${r.id}`} rotulo="Ação">
                        {(p) => (
                          <select
                            className="campo"
                            {...p}
                            value={acaoEdicao}
                            onChange={(e) => setAcaoEdicao(e.target.value as AcaoPolitica)}
                          >
                            {ACOES.map((a) => (
                              <option key={a} value={a}>
                                {rotuloAcao(a)}
                              </option>
                            ))}
                          </select>
                        )}
                      </Campo>
                      <Campo id={`${prefixo}-editar-descricao-${r.id}`} rotulo="Descrição (opcional)">
                        {(p) => (
                          <input
                            className="campo"
                            type="text"
                            {...p}
                            value={descricaoEdicao}
                            onChange={(e) => setDescricaoEdicao(e.target.value)}
                          />
                        )}
                      </Campo>
                    </div>
                    <div className="linha-botoes">
                      <button className="botao botao-primario" type="submit" disabled={ocupado}>
                        <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
                        Salvar alterações
                      </button>
                      <button className="botao" type="button" disabled={ocupado} onClick={cancelarEdicao}>
                        <X className="icone-sm" strokeWidth={1.75} aria-hidden />
                        Cancelar
                      </button>
                    </div>
                  </form>
                </li>
              ) : (
                <li key={r.id} className="regra">
                  <div className="regra-texto">
                    <p>
                      <span className="mono">{r.tool}</span>{" "}
                      <span className="legenda">{r.projeto ? `no projeto ${r.projeto}` : "em qualquer projeto"}</span>
                    </p>
                    {r.descricao && <p className="legenda">{r.descricao}</p>}
                  </div>
                  <SeloAcao acao={r.acao} />
                  <div className="linha-botoes">
                    <button
                      className="botao"
                      type="button"
                      disabled={ocupado}
                      aria-label={`Editar a regra para ${r.tool}`}
                      onClick={() => iniciarEdicao(r)}
                    >
                      <Pencil className="icone-sm" strokeWidth={1.75} aria-hidden />
                      Editar
                    </button>
                    <button
                      className="botao"
                      type="button"
                      disabled={ocupado}
                      aria-label={`Remover a regra para ${r.tool}`}
                      onClick={() => void remover(r)}
                    >
                      <Trash2 className="icone-sm" strokeWidth={1.75} aria-hidden />
                      Remover
                    </button>
                  </div>
                </li>
              ),
            )}
          </ul>
        )}
      </div>
    </section>
  );
}
