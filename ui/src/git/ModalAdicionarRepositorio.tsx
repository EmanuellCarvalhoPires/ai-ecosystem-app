import { useEffect, useState } from "react";
import { open as abrirDialogo } from "@tauri-apps/plugin-dialog";
import { AlertCircle, CheckCircle2, FolderOpen, GitBranch, RefreshCw, X } from "lucide-react";
import {
  gitClonarRepositorio,
  gitIniciarRepositorio,
  gitInspecionarPasta,
  gitSalvarRepositorio,
  gitSecretsDisponiveis,
  gitValidarUrlRemoto,
  type InspecaoPasta,
  type RepositorioCadastrado,
  type ResultadoConferenciaAcesso,
} from "./apiGit";
import { validarSintaxeUrlRemota } from "./validarUrlGit";
import { avisar } from "../telas/comum/avisos";
import { Modal } from "../componentes/Modal";

type AbaAdicionar = "existente" | "iniciar" | "clonar";

export function ModalAdicionarRepositorio({
  aoFechar,
  aoCadastrar,
}: {
  aoFechar: () => void;
  aoCadastrar: (repo: RepositorioCadastrado) => void;
}) {
  const [aba, setAba] = useState<AbaAdicionar>("existente");
  const [pasta, setPasta] = useState("");
  const [nome, setNome] = useState("");
  const [url, setUrl] = useState("");
  const [branch, setBranch] = useState("main");
  const [secret, setSecret] = useState("");
  const [limitarAPasta, setLimitarAPasta] = useState(false);
  const [secrets, setSecrets] = useState<string[]>([]);
  const [inspecao, setInspecao] = useState<InspecaoPasta | null>(null);
  const [inspecionando, setInspecionando] = useState(false);
  const [validandoUrl, setValidandoUrl] = useState(false);
  const [resultadoUrl, setResultadoUrl] = useState<ResultadoConferenciaAcesso | null>(null);
  const [enviando, setEnviando] = useState(false);
  const [erro, setErro] = useState<string | null>(null);

  const erroSintaxeUrl = url.trim() ? validarSintaxeUrlRemota(url) : null;

  useEffect(() => {
    void gitSecretsDisponiveis().then(setSecrets).catch(() => setSecrets([]));
  }, []);

  async function validarUrlAgora() {
    setErro(null);
    setResultadoUrl(null);
    const erroLocal = validarSintaxeUrlRemota(url);
    if (erroLocal) {
      setResultadoUrl({
        ok: false,
        credencial_usada: "",
        mensagem: erroLocal,
        branches_remotas: [],
        url_remoto: url.trim() || null,
      });
      return;
    }
    setValidandoUrl(true);
    try {
      const res = await gitValidarUrlRemoto(url.trim(), secret || null);
      setResultadoUrl(res);
    } catch (e) {
      setResultadoUrl({
        ok: false,
        credencial_usada: "",
        mensagem: typeof e === "string" ? e : "Não foi possível confirmar o repositório remoto.",
        branches_remotas: [],
        url_remoto: url.trim(),
      });
    } finally {
      setValidandoUrl(false);
    }
  }

  async function escolherPasta() {
    setErro(null);
    const escolhida = await abrirDialogo({ directory: true, multiple: false });
    if (typeof escolhida === "string" && escolhida.trim()) {
      setPasta(escolhida);
      if (aba === "existente") {
        void rodarInspecao(escolhida);
      }
    }
  }

  async function rodarInspecao(caminho: string) {
    if (!caminho.trim()) {
      setInspecao(null);
      return;
    }
    setInspecionando(true);
    setErro(null);
    try {
      const info = await gitInspecionarPasta(caminho.trim());
      setInspecao(info);
      if (!nome.trim()) setNome(info.nome_sugerido);
      if (info.branch) setBranch(info.branch);
      setLimitarAPasta(info.eh_subpasta);
    } catch (e) {
      setInspecao(null);
      setErro(typeof e === "string" ? e : "Não foi possível inspecionar a pasta.");
    } finally {
      setInspecionando(false);
    }
  }

  async function confirmar() {
    setErro(null);
    setEnviando(true);
    try {
      if (aba === "existente") {
        if (!pasta.trim()) {
          setErro("Escolha a pasta do repositório.");
          setEnviando(false);
          return;
        }
        const info = inspecao ?? (await gitInspecionarPasta(pasta.trim()));
        if (!info.eh_repositorio) {
          setErro("Esta pasta não é um repositório Git. Use a aba Iniciar repositório para criar um.");
          setEnviando(false);
          return;
        }
        const novo: RepositorioCadastrado = {
          id: "",
          nome: nome.trim() || info.nome_sugerido,
          pasta: info.pasta,
          limitar_a_pasta: limitarAPasta,
          remoto: info.remoto ?? "origin",
          provedor: info.provedor,
          secret: secret || null,
          branch: branch.trim() || info.branch || "main",
          estrategia_pull: "merge",
          preparar_tudo_se_vazio: true,
          sync: {
            ativo: false,
            modo: "intervalo",
            minutos: 5,
            pull_ao_abrir: false,
            fazer_pull: true,
            fazer_push: true,
          },
          filtros: { modo: "excluir", globs: [] },
          modelo_mensagem: "Sync {{repositorio}} — {{data}} ({{arquivos}})",
          submodulos: false,
        };
        const salvo = await gitSalvarRepositorio(novo);
        avisar(`Repositório "${salvo.nome}" cadastrado.`, { tipo: "sucesso" });
        aoCadastrar(salvo);
        return;
      }

      if (aba === "iniciar") {
        if (!pasta.trim()) {
          setErro("Escolha a pasta onde iniciar o repositório.");
          setEnviando(false);
          return;
        }
        if (url.trim()) {
          const erroLocal = validarSintaxeUrlRemota(url);
          if (erroLocal) {
            setErro(erroLocal);
            setEnviando(false);
            return;
          }
        }
        const salvo = await gitIniciarRepositorio({
          pasta: pasta.trim(),
          nome: nome.trim() || null,
          branch_inicial: branch.trim() || "main",
          url_remoto: url.trim() || null,
          secret: secret || null,
        });
        avisar(
          url.trim()
            ? `Repositório "${salvo.nome}" iniciado com remoto confirmado e .gitignore de proteção.`
            : `Repositório "${salvo.nome}" iniciado com .gitignore de proteção.`,
          { tipo: "sucesso" },
        );
        aoCadastrar(salvo);
        return;
      }

      // Clonar
      if (!url.trim() || !pasta.trim()) {
        setErro("Informe a URL do repositório e uma pasta vazia de destino.");
        setEnviando(false);
        return;
      }
      const erroUrlClone = validarSintaxeUrlRemota(url);
      if (erroUrlClone) {
        setErro(erroUrlClone);
        setEnviando(false);
        return;
      }
      const salvo = await gitClonarRepositorio({
        url: url.trim(),
        pasta_destino: pasta.trim(),
        nome: nome.trim() || null,
        secret: secret || null,
        branch: branch.trim() || null,
      });
      avisar(`Repositório "${salvo.nome}" clonado e cadastrado.`, { tipo: "sucesso" });
      aoCadastrar(salvo);
    } catch (e) {
      setErro(typeof e === "string" ? e : e instanceof Error ? e.message : "Erro ao cadastrar repositório.");
    } finally {
      setEnviando(false);
    }
  }

  return (
    <Modal rotulo="Adicionar repositório Git" aoFechar={aoFechar} classeModal="git-modal">
      <div className="git-modal-cab">
        <h3 className="git-cartao-titulo">
          <GitBranch size={16} strokeWidth={1.75} aria-hidden />
          Adicionar repositório
        </h3>
        <button type="button" className="git-btn-icone" aria-label="Fechar" onClick={aoFechar}>
          <X size={16} strokeWidth={1.75} aria-hidden />
        </button>
      </div>

        <div className="git-abas-seg" role="tablist">
          <button
            type="button"
            role="tab"
            aria-selected={aba === "existente"}
            className={`git-aba-seg${aba === "existente" ? " git-aba-seg-ativa" : ""}`}
            onClick={() => {
              setAba("existente");
              setErro(null);
              setResultadoUrl(null);
            }}
          >
            Apontar pasta existente
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={aba === "iniciar"}
            className={`git-aba-seg${aba === "iniciar" ? " git-aba-seg-ativa" : ""}`}
            onClick={() => {
              setAba("iniciar");
              setErro(null);
              setResultadoUrl(null);
            }}
          >
            Iniciar repositório
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={aba === "clonar"}
            className={`git-aba-seg${aba === "clonar" ? " git-aba-seg-ativa" : ""}`}
            onClick={() => {
              setAba("clonar");
              setErro(null);
              setResultadoUrl(null);
            }}
          >
            Clonar
          </button>
        </div>

        {aba === "clonar" && (
          <div className="git-campo">
            <label htmlFor="git-add-url">URL do repositório</label>
            <div className="git-linha-input-btn">
              <input
                id="git-add-url"
                type="text"
                placeholder="https://github.com/dono/repositorio.git"
                value={url}
                onChange={(e) => {
                  setUrl(e.target.value);
                  setResultadoUrl(null);
                  setErro(null);
                }}
              />
              <button
                type="button"
                className="botao"
                disabled={validandoUrl || enviando || !url.trim() || Boolean(erroSintaxeUrl)}
                onClick={() => void validarUrlAgora()}
              >
                <RefreshCw size={14} strokeWidth={1.75} aria-hidden />
                {validandoUrl ? "Validando..." : "Validar URL"}
              </button>
            </div>
            {erroSintaxeUrl && (
              <div className="git-aviso git-aviso-erro" role="alert">
                <AlertCircle size={15} strokeWidth={1.75} aria-hidden />
                <span>{erroSintaxeUrl}</span>
              </div>
            )}
            {!erroSintaxeUrl && resultadoUrl && (
              <div
                className={`git-aviso ${resultadoUrl.ok ? "git-aviso-ok" : "git-aviso-erro"}`}
                role={resultadoUrl.ok ? "status" : "alert"}
              >
                {resultadoUrl.ok ? (
                  <CheckCircle2 size={15} strokeWidth={1.75} aria-hidden />
                ) : (
                  <AlertCircle size={15} strokeWidth={1.75} aria-hidden />
                )}
                <span>{resultadoUrl.mensagem}</span>
              </div>
            )}
          </div>
        )}

        <div className="git-campo">
          <label htmlFor="git-add-pasta">
            {aba === "clonar" ? "Pasta vazia de destino" : "Pasta no computador"}
          </label>
          <div className="git-linha-input-btn">
            <input
              id="git-add-pasta"
              type="text"
              placeholder="C:\Users\...\meu-repositorio"
              value={pasta}
              onChange={(e) => setPasta(e.target.value)}
              onBlur={() => {
                if (aba === "existente" && pasta.trim()) void rodarInspecao(pasta);
              }}
            />
            <button type="button" className="botao" onClick={() => void escolherPasta()}>
              <FolderOpen size={14} strokeWidth={1.75} aria-hidden />
              Escolher
            </button>
          </div>
        </div>

        {aba === "existente" && inspecionando && (
          <div className="git-aviso git-aviso-info">Analisando repositório...</div>
        )}

        {aba === "existente" && inspecao && inspecao.eh_repositorio && (
          <div className="git-aviso git-aviso-ok">
            <div>
              <strong>Repositório detectado.</strong> Branch: <span className="git-mono">{inspecao.branch ?? "(sem commits)"}</span>
              {inspecao.remoto && (
                <>
                  {" · "}Remoto: <span className="git-mono">{inspecao.remoto}</span>
                  {inspecao.url_remoto ? ` (${inspecao.url_remoto})` : ""}
                </>
              )}
            </div>
          </div>
        )}

        {aba === "existente" && inspecao?.eh_subpasta && (
          <label className="git-checkbox">
            <input
              type="checkbox"
              checked={limitarAPasta}
              onChange={(e) => setLimitarAPasta(e.target.checked)}
            />
            <span>
              Limitar status, preparar e descartar apenas a esta subpasta (pull e push continuam no repositório inteiro).
            </span>
          </label>
        )}

        <div className="git-linha-form">
          <div className="git-campo">
            <label htmlFor="git-add-nome">Nome de exibição</label>
            <input
              id="git-add-nome"
              type="text"
              placeholder="Opcional (usa o nome da pasta)"
              value={nome}
              onChange={(e) => setNome(e.target.value)}
            />
          </div>
          <div className="git-campo">
            <label htmlFor="git-add-branch">Branch principal</label>
            <input
              id="git-add-branch"
              type="text"
              placeholder="main"
              value={branch}
              onChange={(e) => setBranch(e.target.value)}
            />
          </div>
        </div>

        {aba === "iniciar" && (
          <div className="git-campo">
            <label htmlFor="git-add-url-init">URL do remoto origin (opcional)</label>
            <div className="git-linha-input-btn">
              <input
                id="git-add-url-init"
                type="text"
                placeholder="https://github.com/dono/repositorio.git"
                value={url}
                onChange={(e) => {
                  setUrl(e.target.value);
                  setResultadoUrl(null);
                  setErro(null);
                }}
              />
              <button
                type="button"
                className="botao"
                disabled={validandoUrl || enviando || !url.trim() || Boolean(erroSintaxeUrl)}
                onClick={() => void validarUrlAgora()}
              >
                <RefreshCw size={14} strokeWidth={1.75} aria-hidden />
                {validandoUrl ? "Validando..." : "Validar URL"}
              </button>
            </div>
            {erroSintaxeUrl && (
              <div className="git-aviso git-aviso-erro" role="alert">
                <AlertCircle size={15} strokeWidth={1.75} aria-hidden />
                <span>{erroSintaxeUrl}</span>
              </div>
            )}
            {!erroSintaxeUrl && resultadoUrl && (
              <div
                className={`git-aviso ${resultadoUrl.ok ? "git-aviso-ok" : "git-aviso-erro"}`}
                role={resultadoUrl.ok ? "status" : "alert"}
              >
                {resultadoUrl.ok ? (
                  <CheckCircle2 size={15} strokeWidth={1.75} aria-hidden />
                ) : (
                  <AlertCircle size={15} strokeWidth={1.75} aria-hidden />
                )}
                <span>{resultadoUrl.mensagem}</span>
              </div>
            )}
            <span className="git-campo-ajuda">
              Se informada, a URL é confirmada no servidor antes de iniciar (pronta para ligar o sync). Um arquivo .gitignore com exclusões de credenciais (.env, segredos.enc, chaves) será criado automaticamente.
            </span>
          </div>
        )}

        <div className="git-campo">
          <label htmlFor="git-add-secret">Credencial (Environment Keys)</label>
          <select
            id="git-add-secret"
            value={secret}
            onChange={(e) => {
              setSecret(e.target.value);
              setResultadoUrl(null);
            }}
          >
            <option value="">Usar as credenciais do Git deste PC (GCM / SSH)</option>
            {secrets.map((s) => (
              <option key={s} value={s}>
                Secret: {s}
              </option>
            ))}
          </select>
          <span className="git-campo-ajuda">
            O valor do segredo nunca é exibido nem gravado na URL ou no .git/config.
          </span>
        </div>

        {erro && (
          <div className="git-aviso git-aviso-erro" role="alert">
            <AlertCircle size={15} strokeWidth={1.75} aria-hidden />
            <span>{erro}</span>
          </div>
        )}

        <div className="git-modal-rodape">
          <button type="button" className="botao" onClick={aoFechar} disabled={enviando}>
            Cancelar
          </button>
          <button
            type="button"
            className="botao botao-primario"
            onClick={() => void confirmar()}
            disabled={enviando || validandoUrl || ((aba === "iniciar" || aba === "clonar") && Boolean(erroSintaxeUrl))}
          >
            {enviando
              ? aba === "clonar"
                ? "Clonando..."
                : aba === "iniciar" && url.trim()
                  ? "Confirmando repositório..."
                  : "Salvando..."
              : aba === "clonar"
                ? "Clonar e cadastrar"
                : aba === "iniciar"
                  ? "Iniciar e cadastrar"
                  : "Cadastrar repositório"}
          </button>
        </div>
    </Modal>
  );
}
