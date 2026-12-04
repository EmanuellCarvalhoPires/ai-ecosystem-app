import { useEffect, useState } from "react";
import { AlertCircle, CheckCircle2, RefreshCw, ShieldCheck, Trash2 } from "lucide-react";
import {
  gitConferirAcesso,
  gitRemoverRepositorio,
  gitSalvarRepositorio,
  gitSecretsDisponiveis,
  type EstrategiaPull,
  type ProvedorRepo,
  type RepositorioCadastrado,
  type ResultadoConferenciaAcesso,
} from "./apiGit";
import { recarregarRepositoriosGit } from "./estadoGit";
import { Modal } from "../componentes/Modal";
import { avisar } from "../telas/comum/avisos";

const PLACEHOLDERS = ["{{data}}", "{{arquivos}}", "{{maquina}}", "{{repositorio}}"] as const;

function previaMensagem(modelo: string, nomeRepo: string): string {
  const agora = new Date();
  const data = agora.toLocaleString("pt-BR", {
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
  return (modelo || "Sync {{repositorio}} — {{data}} ({{arquivos}})")
    .replaceAll("{{data}}", data)
    .replaceAll("{{arquivos}}", "3 arquivos")
    .replaceAll("{{maquina}}", "este-pc")
    .replaceAll("{{repositorio}}", nomeRepo || "Repositório");
}

export function ConfigRepositorio({ repo }: { repo: RepositorioCadastrado }) {
  const [form, setForm] = useState<RepositorioCadastrado>(repo);
  const [secrets, setSecrets] = useState<string[]>([]);
  const [salvando, setSalvando] = useState(false);
  const [conferindo, setConferindo] = useState(false);
  const [acesso, setAcesso] = useState<ResultadoConferenciaAcesso | null>(null);
  const [confirmandoDescadastrar, setConfirmandoDescadastrar] = useState(false);
  const [erro, setErro] = useState<string | null>(null);

  useEffect(() => {
    setForm(repo);
    setAcesso(null);
    setErro(null);
  }, [repo.id, repo.acesso_conferido_em, repo.sync.ativo]);

  useEffect(() => {
    void gitSecretsDisponiveis().then(setSecrets).catch(() => setSecrets([]));
  }, []);

  async function salvar() {
    setErro(null);
    setSalvando(true);
    try {
      const salvo = await gitSalvarRepositorio(form);
      setForm(salvo);
      avisar(`Configurações de "${salvo.nome}" salvas.`, { tipo: "sucesso" });
      await recarregarRepositoriosGit(salvo.id);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Falha ao salvar configurações.");
    } finally {
      setSalvando(false);
    }
  }

  async function testarAcesso() {
    setConferindo(true);
    setAcesso(null);
    setErro(null);
    try {
      const res = await gitConferirAcesso(form);
      setAcesso(res);
      if (res.ok) {
        await recarregarRepositoriosGit(form.id);
      }
    } catch (e) {
      setErro(typeof e === "string" ? e : "Erro ao conferir acesso ao remoto.");
    } finally {
      setConferindo(false);
    }
  }

  async function descadastrar() {
    setSalvando(true);
    try {
      await gitRemoverRepositorio(form.id);
      avisar(`Repositório "${form.nome}" descadastrado (arquivos mantidos no disco).`, { tipo: "info" });
      setConfirmandoDescadastrar(false);
      await recarregarRepositoriosGit(null);
    } catch (e) {
      setErro(typeof e === "string" ? e : "Falha ao descadastrar repositório.");
    } finally {
      setSalvando(false);
    }
  }

  const estrategias: Array<{ id: EstrategiaPull; titulo: string; desc: string; recomendado?: boolean }> = [
    {
      id: "merge",
      titulo: "Juntar (merge)",
      desc: "Combina suas mudanças com as do remoto em um commit de junção. Mais seguro no dia a dia.",
      recomendado: true,
    },
    {
      id: "rebase",
      titulo: "Reaplicar por cima (rebase)",
      desc: "Mantém o histórico linear reaplicando seus commits locais sobre os do remoto.",
    },
    {
      id: "ff-only",
      titulo: "Só avançar (ff-only)",
      desc: "Só traz quando não há divergência; se houver commits dos dois lados, para sem alterar.",
    },
  ];

  return (
    <div className="git-tela">
      <header className="git-cabecalho">
        <div className="git-cabecalho-info">
          <h2 className="git-cabecalho-titulo">Configuração do repositório</h2>
          <span className="git-cabecalho-meta git-mono" title={form.pasta}>
            {form.pasta}
          </span>
        </div>
        <div className="git-acoes-cab">
          <button
            type="button"
            className="botao botao-primario"
            disabled={salvando}
            onClick={() => void salvar()}
          >
            {salvando ? "Salvando..." : "Salvar alterações"}
          </button>
        </div>
      </header>

      <div className="git-corpo-principal">
        <div className="git-coluna-leitura">
          {erro && (
            <div className="git-aviso git-aviso-erro" role="alert">
              <AlertCircle size={15} strokeWidth={1.75} aria-hidden />
              <span>{erro}</span>
            </div>
          )}

      {/* Identificação */}
      <section className="git-cartao">
        <h3 className="git-cartao-titulo">Identificação</h3>
        <div className="git-linha-form">
          <div className="git-campo">
            <label htmlFor="cfg-git-nome">Nome de exibição</label>
            <input
              id="cfg-git-nome"
              type="text"
              value={form.nome}
              onChange={(e) => setForm({ ...form, nome: e.target.value })}
            />
          </div>
          <div className="git-campo">
            <label htmlFor="cfg-git-pasta">Pasta</label>
            <input
              id="cfg-git-pasta"
              type="text"
              value={form.pasta}
              onChange={(e) => setForm({ ...form, pasta: e.target.value })}
            />
          </div>
        </div>
        <label className="git-checkbox">
          <input
            type="checkbox"
            checked={form.limitar_a_pasta}
            onChange={(e) => setForm({ ...form, limitar_a_pasta: e.target.checked })}
          />
          <span>
            Limitar status, preparar e descartar a esta pasta (útil quando o cofre fica dentro de um repositório maior; pull e push continuam globais).
          </span>
        </label>
      </section>

      {/* Remoto e acesso */}
      <section className="git-cartao">
        <h3 className="git-cartao-titulo">
          <ShieldCheck size={15} strokeWidth={1.75} aria-hidden />
          Remoto e credencial
        </h3>
        <div className="git-linha-form">
          <div className="git-campo">
            <label htmlFor="cfg-git-remoto">Nome do remoto</label>
            <input
              id="cfg-git-remoto"
              type="text"
              value={form.remoto}
              onChange={(e) => setForm({ ...form, remoto: e.target.value })}
            />
          </div>
          <div className="git-campo">
            <label htmlFor="cfg-git-provedor">Provedor</label>
            <select
              id="cfg-git-provedor"
              value={form.provedor}
              onChange={(e) => setForm({ ...form, provedor: e.target.value as ProvedorRepo })}
            >
              <option value="github">GitHub</option>
              <option value="bitbucket">Bitbucket</option>
              <option value="outro">Outro</option>
            </select>
          </div>
        </div>

        <div className="git-campo">
          <label htmlFor="cfg-git-secret">Credencial (Environment Keys)</label>
          <select
            id="cfg-git-secret"
            value={form.secret ?? ""}
            onChange={(e) => setForm({ ...form, secret: e.target.value || null })}
          >
            <option value="">Usar as credenciais do Git deste PC (GCM / SSH)</option>
            {secrets.map((s) => (
              <option key={s} value={s}>
                Secret: {s}
              </option>
            ))}
          </select>
          <span className="git-campo-ajuda">
            A credencial vai para o Git por askpass local de uso único; o valor nunca aparece em URL, log ou erro.
          </span>
        </div>

        <div className="git-acoes-cab">
          <button
            type="button"
            className="botao"
            disabled={conferindo}
            onClick={() => void testarAcesso()}
          >
            <RefreshCw size={14} strokeWidth={1.75} aria-hidden />
            {conferindo ? "Conferindo acesso..." : "Conferir acesso"}
          </button>
          {form.acesso_conferido_em && !acesso && (
            <span className="git-campo-ajuda">
              Última conferência: {new Date(form.acesso_conferido_em).toLocaleString("pt-BR")}
            </span>
          )}
        </div>

        {acesso && (
          <div className={`git-aviso ${acesso.ok ? "git-aviso-ok" : "git-aviso-erro"}`}>
            {acesso.ok ? (
              <CheckCircle2 size={15} strokeWidth={1.75} aria-hidden />
            ) : (
              <AlertCircle size={15} strokeWidth={1.75} aria-hidden />
            )}
            <div>
              <div>
                <strong>{acesso.mensagem}</strong>
              </div>
              <div className="git-campo-ajuda">Credencial usada: {acesso.credencial_usada}</div>
              {acesso.branches_remotas.length > 0 && (
                <div className="git-campo-ajuda">
                  Branches no remoto: <span className="git-mono">{acesso.branches_remotas.slice(0, 8).join(", ")}</span>
                </div>
              )}
            </div>
          </div>
        )}
      </section>

      {/* Branch e estratégia de pull */}
      <section className="git-cartao">
        <h3 className="git-cartao-titulo">Branch e integração (pull)</h3>
        <div className="git-campo">
          <label htmlFor="cfg-git-branch">Branch do sync</label>
          <input
            id="cfg-git-branch"
            type="text"
            value={form.branch}
            onChange={(e) => setForm({ ...form, branch: e.target.value })}
          />
        </div>
        <div className="git-campo">
          <label>Estratégia ao trazer alterações (pull)</label>
          <div className="git-opcoes-radio" role="radiogroup" aria-label="Estratégia de pull">
            {estrategias.map((opt) => (
              <button
                key={opt.id}
                type="button"
                role="radio"
                aria-checked={form.estrategia_pull === opt.id}
                className={`git-cartao-opcao${form.estrategia_pull === opt.id ? " git-cartao-opcao-ativo" : ""}`}
                onClick={() => setForm({ ...form, estrategia_pull: opt.id })}
              >
                <strong>
                  {opt.titulo}
                  {opt.recomendado ? " · Recomendado" : ""}
                </strong>
                <span className="git-campo-ajuda">{opt.desc}</span>
              </button>
            ))}
          </div>
        </div>
      </section>

      {/* Commits e submódulos */}
      <section className="git-cartao">
        <h3 className="git-cartao-titulo">Commits e submódulos</h3>
        <label className="git-checkbox">
          <input
            type="checkbox"
            checked={form.preparar_tudo_se_vazio}
            onChange={(e) => setForm({ ...form, preparar_tudo_se_vazio: e.target.checked })}
          />
          <span>
            Preparar todas as alterações automaticamente ao commitar quando nada estiver em Preparados (arquivos de credencial continuam excluídos).
          </span>
        </label>

        <div className="git-campo">
          <label htmlFor="cfg-git-modelo">Modelo de mensagem de commit</label>
          <input
            id="cfg-git-modelo"
            type="text"
            value={form.modelo_mensagem}
            onChange={(e) => setForm({ ...form, modelo_mensagem: e.target.value })}
          />
          <div className="git-chips">
            {PLACEHOLDERS.map((ph) => (
              <button
                key={ph}
                type="button"
                className="git-chip"
                title={`Inserir ${ph}`}
                onClick={() =>
                  setForm({
                    ...form,
                    modelo_mensagem: `${form.modelo_mensagem}${form.modelo_mensagem.endsWith(" ") ? "" : " "}${ph}`,
                  })
                }
              >
                {ph}
              </button>
            ))}
          </div>
          <span className="git-campo-ajuda">
            Prévia: <span className="git-mono">{previaMensagem(form.modelo_mensagem, form.nome)}</span>
          </span>
        </div>

        <label className="git-checkbox">
          <input
            type="checkbox"
            checked={form.submodulos}
            onChange={(e) => setForm({ ...form, submodulos: e.target.checked })}
          />
          <span>Atualizar submódulos automaticamente durante o sync.</span>
        </label>
      </section>

      {/* Descadastrar */}
      <section className="git-cartao">
        <h3 className="git-cartao-titulo">Descadastrar repositório</h3>
        <p className="git-cartao-desc">
          Remove este repositório da lista do app e desliga o sync automático. Nenhum arquivo e nenhuma pasta .git serão apagados do disco.
        </p>
        <div>
          <button
            type="button"
            className="botao botao-perigo"
            onClick={() => setConfirmandoDescadastrar(true)}
          >
            <Trash2 size={14} strokeWidth={1.75} aria-hidden />
            Descadastrar
          </button>
        </div>
      </section>
        </div>
      </div>

      {confirmandoDescadastrar && (
        <Modal
          papel="alertdialog"
          rotulo="Confirmar descadastro"
          classeModal="git-modal"
          aoFechar={() => {
            if (!salvando) setConfirmandoDescadastrar(false);
          }}
        >
          <div className="git-modal-cab">
            <h3 className="git-cartao-titulo">Descadastrar "{form.nome}"?</h3>
          </div>
          <div className="git-modal-corpo">
            <p className="git-cartao-desc">
              O app deixará de acompanhar e sincronizar esta pasta. Os arquivos e o histórico Git no seu computador continuam intactos.
            </p>
          </div>
          <div className="git-modal-rodape">
            <button
              type="button"
              className="botao"
              disabled={salvando}
              onClick={() => setConfirmandoDescadastrar(false)}
            >
              Cancelar
            </button>
            <button
              type="button"
              className="botao botao-perigo"
              disabled={salvando}
              onClick={() => void descadastrar()}
            >
              {salvando ? "Descadastrando..." : "Descadastrar"}
            </button>
          </div>
        </Modal>
      )}
    </div>
  );
}
