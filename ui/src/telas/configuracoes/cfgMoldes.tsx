import { useCallback, useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import {
  escolherPasta,
  lerConfigTemplates,
  lerEstadoTemplates,
  mensagemDeErro,
  salvarConfigTemplates,
  type EstadoTemplates,
} from "../../api";
import { Campo, CampoOpcao, ListaEditavel } from "../../componentes/Campo";
import { mensagemAtualizado } from "../../componentes/estadoFormulario";
import { FormularioConfig } from "../../componentes/FormularioConfig";
import { Retorno, useRetorno } from "../../componentes/Retorno";
import { useFormularioConfig } from "../../componentes/useFormularioConfig";
import { FORMATO_DATA_PADRAO, IDIOMAS_DATA, IDIOMA_DATAS_PADRAO, formatarData, idiomaPorCodigo } from "../../formatoData";
import { validarConfigTemplates } from "../../validacao";
import {
  ORDEM_CAMPOS_MOLDES,
  VALORES_MOLDES_INICIAIS,
  configDeMoldes,
  validarCamposMoldes,
  valoresDeMoldes,
  type ValoresMoldes,
} from "../valoresConfig";
import { Carregando, useAoMudarEstado } from "./comum";

export function SecaoMoldes({ revisaoRota = 0 }: { revisaoRota?: number }) {
  const [estado, setEstado] = useState<EstadoTemplates | null>(null);
  const [atualizando, setAtualizando] = useState(false);
  const retornoEstado = useRetorno();
  const { mostrarErro } = retornoEstado;

  const formulario = useFormularioConfig<ValoresMoldes>({
    valoresIniciais: VALORES_MOLDES_INICIAIS,
    ordemCampos: ORDEM_CAMPOS_MOLDES,
    validar: validarCamposMoldes,
    salvar: async (valores) => {
      const config = configDeMoldes(valores);
      const problema = validarConfigTemplates(config);
      if (problema) throw new Error(problema);
      return valoresDeMoldes(await salvarConfigTemplates(config));
    },
  });
  const { carregar: aplicarValores, valores: v, definir, campo } = formulario;

  const carregarEstado = useCallback(async () => {
    try {
      setEstado(await lerEstadoTemplates());
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    }
  }, [mostrarErro]);

  useEffect(() => {
    let ativo = true;
    Promise.all([lerEstadoTemplates(), lerConfigTemplates()])
      .then(([est, cfg]) => {
        if (!ativo) return;
        setEstado(est);
        aplicarValores(valoresDeMoldes(cfg));
      })
      .catch((e: unknown) => {
        if (ativo) mostrarErro(mensagemDeErro(e));
      });
    return () => {
      ativo = false;
    };
  }, [aplicarValores, mostrarErro]);

  useAoMudarEstado(() => void carregarEstado());

  useEffect(() => {
    if (revisaoRota > 0) void carregarEstado();
  }, [revisaoRota, carregarEstado]);

  async function atualizar() {
    setAtualizando(true);
    retornoEstado.limpar();
    try {
      setEstado(await lerEstadoTemplates());
      retornoEstado.mostrarSucesso(mensagemAtualizado(new Date()));
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    } finally {
      setAtualizando(false);
    }
  }

  // Prévia com a data de hoje; formato em branco mostra o padrão (YYYY-MM-DD) e idioma em branco, pt-BR.
  const idiomaDaPrevia = idiomaPorCodigo(v.idiomaDatas === "" ? IDIOMA_DATAS_PADRAO : v.idiomaDatas);
  const formatoDaPrevia = v.formatoDataPadrao === "" ? FORMATO_DATA_PADRAO : v.formatoDataPadrao;
  const previaDoFormato =
    idiomaDaPrevia === undefined || formatoDaPrevia.trim() === ""
      ? null
      : formatarData(new Date(), formatoDaPrevia, idiomaDaPrevia);

  return (
    <section className="secao-config" id="cfg-moldes">
      <div className="cartao cartao-agente">
        <h3>Estado</h3>
        {estado ? (
          <>
            <p>
              {estado.moldes} molde{estado.moldes === 1 ? "" : "s"} carregado{estado.moldes === 1 ? "" : "s"}
              {estado.problemas.length === 0
                ? ", sem problemas."
                : `, ${estado.problemas.length} com problema${estado.problemas.length === 1 ? "" : "s"}.`}
            </p>
            <p className="legenda">
              Moldes são as notas-modelo (templates) que o app e a IA usam para criar notas novas.
            </p>
            {estado.ultimo_erro && (
              <p className="erro" role="alert">
                {estado.ultimo_erro}
              </p>
            )}
            {estado.problemas.length > 0 && (
              <div className="bloco-hook">
                <h3>Problemas nos moldes ({estado.problemas.length})</h3>
                <ul className="lista-simples">
                  {estado.problemas.map((p, indice) => (
                    <li key={`${indice}-${p.nota}`}>
                      <span className="mono">{p.nota}</span>: <span className="erro">{p.mensagem}</span>
                    </li>
                  ))}
                </ul>
              </div>
            )}
            <div className="linha-botoes">
              <button className="botao" type="button" disabled={atualizando} onClick={() => void atualizar()}>
                <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
                Atualizar
              </button>
            </div>
            <Retorno retorno={retornoEstado} />
          </>
        ) : (
          <Carregando />
        )}
      </div>

      <FormularioConfig formulario={formulario}>
        <div className="cartao cartao-agente">
          <h3>Pasta e nomes</h3>
          <div className="formulario-campos">
            <Campo
              rotulo="Pasta dos moldes (opcional)"
              ajuda="Caminho dentro do cofre onde ficam os moldes. Vazio usa Templates/AI."
              {...campo("pastaDosMoldes")}
            >
              {(p) => (
                <input
                  className="campo mono"
                  type="text"
                  placeholder="Padrão do app (Templates/AI)"
                  {...p}
                  value={v.pastaDosMoldes}
                  onChange={(e) => definir("pastaDosMoldes", e.target.value)}
                />
              )}
            </Campo>
            <Campo
              rotulo="Se a nota já existir (opcional)"
              ajuda="O que fazer ao criar uma nota com um nome que já está em uso."
              {...campo("regraDeColisao")}
            >
              {(p) => (
                <select
                  className="campo"
                  {...p}
                  value={v.regraDeColisao}
                  onChange={(e) => definir("regraDeColisao", e.target.value)}
                >
                  <option value="">Usar padrão do app</option>
                  <option value="incremental">Numerar (nota 1, nota 2...)</option>
                  <option value="overwrite">Sobrescrever a existente</option>
                  <option value="error">Recusar e avisar</option>
                </select>
              )}
            </Campo>
          </div>
        </div>

        <div className="cartao cartao-agente">
          <h3>Datas</h3>
          <div className="formulario-campos">
            <Campo
              rotulo="Formato de data padrão (opcional)"
              ajuda={
                <>
                  Vale para date_fmt e para {"{% now %}"} sem formato; today e now_iso continuam no padrão
                  internacional (ISO). Letras que você pode usar: YYYY (ano), MM (mês), DD (dia), HH (hora), mm
                  (minuto), ss (segundo), MMMM (nome do mês), dddd (dia da semana). Texto fixo entre colchetes, como [de].
                </>
              }
              {...campo("formatoDataPadrao")}
            >
              {(p) => (
                <>
                  <input
                    className="campo mono"
                    type="text"
                    placeholder={`Padrão (${FORMATO_DATA_PADRAO})`}
                    {...p}
                    value={v.formatoDataPadrao}
                    onChange={(e) => definir("formatoDataPadrao", e.target.value)}
                  />
                  <p className="legenda">
                    Prévia (hoje): <span className="mono">{previaDoFormato ?? "formato inválido"}</span>
                  </p>
                </>
              )}
            </Campo>
            <Campo rotulo="Idioma das datas (opcional)" ajuda="Idioma dos nomes de meses e dias." {...campo("idiomaDatas")}>
              {(p) => (
                <select
                  className="campo"
                  {...p}
                  value={v.idiomaDatas}
                  onChange={(e) => definir("idiomaDatas", e.target.value)}
                >
                  <option value="">Usar padrão (Português (Brasil))</option>
                  {IDIOMAS_DATA.map((idioma) => (
                    <option key={idioma.codigo} value={idioma.codigo}>
                      {idioma.rotulo}
                    </option>
                  ))}
                </select>
              )}
            </Campo>
          </div>
        </div>

        <div className="cartao cartao-agente">
          <h3>Imagens</h3>
          <div className="formulario-campos">
            <Campo
              rotulo="Limite de tamanho da imagem (MB, 0,1 a 50, opcional)"
              ajuda="Imagens maiores que isso não são embutidas na nota. Embutir (base64) é guardar a imagem dentro do próprio texto da nota."
              {...campo("limiteBase64")}
            >
              {(p) => (
                <input
                  className="campo campo-curto"
                  type="text"
                  inputMode="decimal"
                  placeholder="Padrão (2)"
                  {...p}
                  value={v.limiteBase64}
                  onChange={(e) => definir("limiteBase64", e.target.value)}
                />
              )}
            </Campo>
            <Campo
              rotulo="Formato dos links de imagem (opcional)"
              ajuda="Wikilinks usam o formato ![[imagem.png]]. Links clássicos usam ![](imagem.png)."
              {...campo("linksMarkdown")}
            >
              {(p) => (
                <select
                  className="campo"
                  {...p}
                  value={v.linksMarkdown}
                  onChange={(e) => definir("linksMarkdown", e.target.value)}
                >
                  <option value="">Usar padrão do app</option>
                  <option value="nao">Wikilinks</option>
                  <option value="sim">Links Markdown clássicos</option>
                </select>
              )}
            </Campo>
          </div>
          <CampoOpcao
            id={campo("sobrescreverPastasImagem").id}
            rotulo="Definir aqui as pastas de onde as imagens podem ser lidas"
            ajuda="Desmarcado, o app usa as pastas padrão de moldes. Marcado, vale só a lista abaixo."
            marcado={v.sobrescreverPastasImagem}
            aoMudar={(m) => definir("sobrescreverPastasImagem", m)}
          />
          {v.sobrescreverPastasImagem && (
            <ListaEditavel
              id={campo("pastasDeImagem").id}
              erro={campo("pastasDeImagem").erro}
              rotulo="Pastas permitidas para imagens"
              ajuda="Use {tmpdir} para a pasta temporária do sistema."
              itens={v.pastasDeImagem}
              aoMudar={(itens) => definir("pastasDeImagem", itens)}
              vazio="Nenhuma pasta permitida cadastrada."
              placeholder="Ex.: {tmpdir} ou C:\Imagens"
              rotuloAdicionar="Adicionar"
              monoespaco
              aoEscolher={() => escolherPasta("Escolha a pasta permitida para imagens")}
            />
          )}
        </div>
      </FormularioConfig>
    </section>
  );
}
