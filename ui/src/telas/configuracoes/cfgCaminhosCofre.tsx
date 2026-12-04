import { useEffect, useState } from "react";
import { RotateCcw, Save } from "lucide-react";
import {
  lerCaminhosCofre,
  mensagemDeErro,
  salvarCaminhosCofre,
  type ConfigCaminhosCofre,
} from "../../api";
import { Retorno, useRetorno } from "../../componentes/Retorno";
import { validarCaminhosCofre } from "../../validacao";
import { Carregando } from "./comum";

const PADRAO: ConfigCaminhosCofre = {
  projetos: "Projetos",
  logs: "Knowledge/Logs",
  anexos: "Anexos",
  perfil_pasta: "Sobre mim",
  perfil_moc: "MOC - Sobre mim",
  prefixos_jira: "MCP/Jira Instance Access/Prefixos de Projetos Jira.md",
};

interface CampoCaminho {
  chave: keyof ConfigCaminhosCofre;
  rotulo: string;
  ajuda: string;
}

const CAMPOS: CampoCaminho[] = [
  {
    chave: "projetos",
    rotulo: "Pasta de projetos",
    ajuda: "Raiz onde ficam os projetos e subpastas de logs por projeto.",
  },
  {
    chave: "logs",
    rotulo: "Pasta de logs de conversa",
    ajuda: "Destino padrão das notas de histórico das sessões de IA.",
  },
  {
    chave: "anexos",
    rotulo: "Pasta de anexos",
    ajuda: "Onde imagens, PDFs e gráficos gerados pelo app são salvos.",
  },
  {
    chave: "perfil_pasta",
    rotulo: "Pasta do perfil (Sobre mim)",
    ajuda: "Notas de contexto pessoal injetadas no início das sessões quando ativo.",
  },
  {
    chave: "perfil_moc",
    rotulo: "MOC do perfil",
    ajuda: "Nota-índice usada para localizar as notas do perfil pessoal.",
  },
  {
    chave: "prefixos_jira",
    rotulo: "Nota de prefixos Jira",
    ajuda: "Nota opcional que mapeia prefixos de tickets para instâncias Jira.",
  },
];

export function SecaoCaminhosCofre() {
  const [form, setForm] = useState<ConfigCaminhosCofre | null>(null);
  const [salvando, setSalvando] = useState(false);
  const retorno = useRetorno();

  useEffect(() => {
    lerCaminhosCofre()
      .then(setForm)
      .catch((e: unknown) => retorno.mostrarErro(mensagemDeErro(e)));
  }, [retorno]);

  async function aoSalvar() {
    if (!form) return;
    const erroValidacao = validarCaminhosCofre(form);
    if (erroValidacao) {
      retorno.mostrarErro(erroValidacao);
      return;
    }
    retorno.limpar();
    setSalvando(true);
    try {
      const salvo = await salvarCaminhosCofre(form);
      setForm(salvo);
      retorno.mostrarSucesso("Caminhos padrão do cofre salvos.");
    } catch (e) {
      retorno.mostrarErro(mensagemDeErro(e));
    } finally {
      setSalvando(false);
    }
  }

  return (
    <section className="secao-config" id="cfg-caminhos-cofre">
      <Retorno retorno={retorno} />
      {form === null ? (
        <Carregando texto="Carregando caminhos do cofre..." />
      ) : (
        <div className="cartao">
          <p className="legenda">
            Todos os caminhos são relativos à raiz do cofre. Nenhuma pasta é criada antecipadamente: cada módulo cria a
            sua apenas quando o primeiro arquivo é salvo nela.
          </p>
          {CAMPOS.map((campo) => (
            <div className="grupo-campo" key={campo.chave}>
              <label className="rotulo" htmlFor={`caminho-${campo.chave}`}>
                {campo.rotulo}
              </label>
              <input
                id={`caminho-${campo.chave}`}
                className="campo mono"
                type="text"
                value={form[campo.chave]}
                disabled={salvando}
                onChange={(e) => setForm({ ...form, [campo.chave]: e.target.value })}
              />
              <p className="legenda">{campo.ajuda}</p>
            </div>
          ))}
          <div className="linha-botoes">
            <button
              className="botao botao-primario"
              type="button"
              disabled={salvando}
              onClick={() => void aoSalvar()}
            >
              <Save className="icone-sm" strokeWidth={1.75} aria-hidden />
              {salvando ? "Salvando..." : "Salvar caminhos"}
            </button>
            <button
              className="botao"
              type="button"
              disabled={salvando}
              onClick={() => {
                setForm(PADRAO);
                retorno.limpar();
              }}
            >
              <RotateCcw className="icone-sm" strokeWidth={1.75} aria-hidden />
              Restaurar padrões
            </button>
          </div>
        </div>
      )}
    </section>
  );
}
