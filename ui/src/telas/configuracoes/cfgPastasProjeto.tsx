import { useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import {
  aplicarPastasProjetoAgora,
  definirPastasProjeto,
  escolherPasta,
  inspecionarPastaProjeto,
  lerPastasProjeto,
  mensagemDeErro,
  type PastasProjeto,
  type SituacaoPastaProjeto,
} from "../../api";
import { CampoOpcao, ListaEditavel } from "../../componentes/Campo";
import { COMPLEMENTO_PROXIMO_DESTRAVAR } from "../../componentes/estadoFormulario";
import { FormularioConfig } from "../../componentes/FormularioConfig";
import { useFormularioConfig } from "../../componentes/useFormularioConfig";
import {
  descreverSituacaoPastaProjeto,
  ORDEM_CAMPOS_PASTAS,
  validarCamposPastas,
  validarCaminhoAbsoluto,
  type ValoresPastas,
} from "../valoresConfig";
import { Carregando } from "./comum";

const VALORES_PASTAS_INICIAIS: ValoresPastas = { automatico: true, pastas: [] };
const COMPLEMENTO_APLICADO_AGORA = "Aplicadas agora às buscas, sem precisar destravar de novo.";

function valoresDePastas(p: PastasProjeto): ValoresPastas {
  return { automatico: p.automatico, pastas: p.pastas };
}

function SeloSituacaoPasta({ situacao }: { situacao: SituacaoPastaProjeto | undefined }) {
  const desc = descreverSituacaoPastaProjeto(situacao);
  if (desc === null) return null;
  return <span className={desc.classe}>{desc.rotulo}</span>;
}

export function SecaoPastasProjeto() {
  const [emVigor, setEmVigor] = useState<PastasProjeto | null>(null);
  const [situacoes, setSituacoes] = useState<Record<string, SituacaoPastaProjeto>>({});
  const [erroCarga, setErroCarga] = useState<string | null>(null);
  const [revalidando, setRevalidando] = useState(false);
  const [avisoRevalidacao, setAvisoRevalidacao] = useState<string | null>(null);

  function registrarSituacoes(lista: SituacaoPastaProjeto[] | undefined) {
    if (!lista || lista.length === 0) return;
    setSituacoes((atual) => {
      const novo = { ...atual };
      for (const item of lista) novo[item.caminho] = item;
      return novo;
    });
  }

  const aplicadoAgora = emVigor?.aplicado_agora !== false;

  const formulario = useFormularioConfig<ValoresPastas>({
    valoresIniciais: VALORES_PASTAS_INICIAIS,
    ordemCampos: ORDEM_CAMPOS_PASTAS,
    validar: validarCamposPastas,
    salvar: async (valores) => {
      const novo = await definirPastasProjeto(valores.automatico ? null : valores.pastas);
      setEmVigor(novo);
      registrarSituacoes(novo.situacoes);
      setAvisoRevalidacao(null);
      return valoresDePastas(novo);
    },
    complementoSucesso: aplicadoAgora ? COMPLEMENTO_APLICADO_AGORA : COMPLEMENTO_PROXIMO_DESTRAVAR,
  });
  const { carregar: aplicarValores, valores: v, definir, campo } = formulario;

  useEffect(() => {
    let ativo = true;
    lerPastasProjeto()
      .then((p) => {
        if (!ativo) return;
        setEmVigor(p);
        registrarSituacoes(p.situacoes);
        aplicarValores(valoresDePastas(p));
      })
      .catch((e: unknown) => {
        if (ativo) setErroCarga(mensagemDeErro(e));
      });
    return () => {
      ativo = false;
    };
  }, [aplicarValores]);

  // Inspeciona cada pasta adicionada manualmente para exibir se existe, é diretório e tem .git.
  useEffect(() => {
    let ativo = true;
    const faltantes = v.pastas.filter((caminho) => !(caminho in situacoes));
    if (faltantes.length === 0) return;
    for (const caminho of faltantes) {
      inspecionarPastaProjeto(caminho)
        .then((s) => {
          if (!ativo) return;
          setSituacoes((atual) => ({ ...atual, [caminho]: s }));
        })
        .catch(() => undefined);
    }
    return () => {
      ativo = false;
    };
  }, [v.pastas, situacoes]);

  function alternarAutomatico(marcado: boolean) {
    definir("automatico", marcado);
    setAvisoRevalidacao(null);
    // Ao passar para manual, parte das pastas que já estão em uso, em vez de uma lista vazia.
    if (!marcado && v.pastas.length === 0 && emVigor !== null) definir("pastas", emVigor.pastas);
  }

  async function revalidarEAplicar() {
    setRevalidando(true);
    setErroCarga(null);
    setAvisoRevalidacao(null);
    try {
      const [atual, inspecionadas] = await Promise.all([
        aplicarPastasProjetoAgora(),
        Promise.all(v.pastas.map((caminho) => inspecionarPastaProjeto(caminho))),
      ]);
      setEmVigor(atual);
      registrarSituacoes(atual.situacoes);
      registrarSituacoes(inspecionadas);
      const total = v.automatico ? atual.pastas.length : v.pastas.length;
      const sufixoAplicacao = atual.aplicado_agora
        ? "e aplicadas agora às buscas"
        : "(entram em vigor ao destravar o app)";
      setAvisoRevalidacao(
        total === 0
          ? `Pastas conferidas ${sufixoAplicacao}: nenhuma pasta encontrada no disco.`
          : `${total} ${total === 1 ? "pasta conferida" : "pastas conferidas"} no disco ${sufixoAplicacao}.`,
      );
    } catch (e) {
      setErroCarga(mensagemDeErro(e));
    } finally {
      setRevalidando(false);
    }
  }

  return (
    <section className="secao-config" id="cfg-pastas-projeto">
      <p className="legenda">
        Quando uma busca textual (<span className="mono">search</span> ou <span className="mono">find</span>) não acha
        nada nas notas do cofre, o app procura também nestas pastas externas — por exemplo, para localizar código-fonte
        de um projeto citado numa nota. Isso lê arquivos fora do cofre.{" "}
        {aplicadoAgora
          ? "As alterações salvas entram em vigor na hora, sem precisar destravar o app de novo."
          : "Com o app travado, as alterações ficam salvas e entram em vigor assim que você destravar."}
      </p>
      {erroCarga && (
        <p className="erro" role="alert">
          {erroCarga}
        </p>
      )}
      {!formulario.carregado && erroCarga === null && <Carregando />}
      <FormularioConfig formulario={formulario}>
        <div className="cartao cartao-agente">
          <div className="detalhe-chamada-topo">
            <h3>Pastas em uso</h3>
            <button
              type="button"
              className="botao"
              disabled={revalidando}
              onClick={() => void revalidarEAplicar()}
            >
              <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
              {revalidando ? "Aplicando..." : "Revalidar e aplicar agora"}
            </button>
          </div>
          <p className="legenda">
            Revalidar e aplicar agora confere no disco se cada caminho existe e tem <span className="mono">.git</span>,
            e atualiza imediatamente as pastas em uso nas buscas.
          </p>
          {avisoRevalidacao && (
            <p className="legenda" role="status" aria-live="polite">
              {avisoRevalidacao}
            </p>
          )}
          <CampoOpcao
            id={campo("automatico").id}
            rotulo="Automático"
            ajuda="Usa as pastas com .git ao lado do cofre, inclusive as que estão um nível abaixo, dentro de uma pasta sem .git."
            marcado={v.automatico}
            aoMudar={alternarAutomatico}
          />
          {v.automatico ? (
            emVigor?.automatico ? (
              emVigor.pastas.length === 0 ? (
                <p className="legenda">
                  {emVigor.pasta_mae
                    ? `Nenhuma pasta com .git foi encontrada em ${emVigor.pasta_mae}.`
                    : "Nenhuma pasta com .git foi encontrada ao lado do cofre."}
                </p>
              ) : (
                <ul className="lista-simples lista-editavel" aria-label="Pastas encontradas automaticamente">
                  {emVigor.pastas.map((p) => (
                    <li key={p}>
                      <span className="mono" title={p}>
                        {p}
                      </span>
                      <SeloSituacaoPasta situacao={situacoes[p]} />
                    </li>
                  ))}
                </ul>
              )
            ) : (
              <p className="legenda">As pastas serão procuradas automaticamente e aplicadas quando você salvar.</p>
            )
          ) : (
            <ListaEditavel
              id={campo("pastas").id}
              erro={campo("pastas").erro}
              rotulo="Pastas de projeto"
              itens={v.pastas}
              aoMudar={(itens) => definir("pastas", itens)}
              vazio="Nenhuma pasta. Acrescente ao menos uma ou volte para Automático."
              placeholder="Ex.: C:\Projetos\meu-app"
              rotuloAdicionar="Acrescentar pasta"
              monoespaco
              aoEscolher={() => escolherPasta("Escolha a pasta do projeto")}
              validarItem={validarCaminhoAbsoluto}
              detalheItem={(item) => <SeloSituacaoPasta situacao={situacoes[item]} />}
            />
          )}
        </div>
      </FormularioConfig>
    </section>
  );
}
