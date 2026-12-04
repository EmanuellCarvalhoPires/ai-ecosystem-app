import { useEffect, useRef, type ReactNode } from "react";
import { Bell, FolderOpen, PictureInPicture2, RotateCcw, StickyNote, Timer } from "lucide-react";
import { escolherPasta, mensagemDeErro } from "../../api";
import { Campo } from "../../componentes/Campo";
import { FormularioConfig } from "../../componentes/FormularioConfig";
import { useFormularioConfig } from "../../componentes/useFormularioConfig";
import { cofreCaminho } from "../../navegacao/apiNavegacao";
import { stickyConfigLer, stickyConfigSalvar } from "../sticky-notes/apiSticky";
import {
  DURACAO_DE_EXEMPLO_MIN,
  DURACOES_PADRAO,
  ORDEM_CAMPOS_STICKY,
  TAREFA_DE_EXEMPLO,
  TEXTO_NOTIFICACAO_PADRAO,
  VALORES_STICKY_INICIAIS,
  VARIAVEIS_NOTIFICACAO,
  configDeSticky,
  inserirNoTexto,
  validarCamposSticky,
  valoresDeSticky,
  type ValoresSticky,
} from "../sticky-notes/configSticky";
import { aplicarTextoNotificacao, formatarMinutos } from "../sticky-notes/duracao";
import { caminhoRelativoAoCofre } from "../sticky-notes/notasLogica";

/** Interruptor em linha: texto à esquerda, chave à direita; a linha toda é clicável. */
function LinhaChave({
  rotulo,
  legenda,
  marcado,
  desabilitado = false,
  aoMudar,
}: {
  rotulo: string;
  legenda?: ReactNode;
  marcado: boolean;
  desabilitado?: boolean;
  aoMudar: (marcado: boolean) => void;
}) {
  return (
    <label className={`sn-linha-chave${desabilitado ? " desabilitada" : ""}`} aria-disabled={desabilitado || undefined}>
      <span className="sn-texto-chave">
        <span className="rotulo">{rotulo}</span>
        {legenda !== undefined && <span className="legenda">{legenda}</span>}
      </span>
      <input
        type="checkbox"
        role="switch"
        checked={marcado}
        disabled={desabilitado}
        onChange={(e) => aoMudar(e.target.checked)}
      />
      <span className="sn-chave-visual" aria-hidden="true" />
    </label>
  );
}

function TituloCartao({ icone, id, children }: { icone: ReactNode; id: string; children: string }) {
  return (
    <div className="sn-cs-titulo">
      {icone}
      <h3 id={id}>{children}</h3>
    </div>
  );
}

export function SecaoSticky() {
  const formulario = useFormularioConfig<ValoresSticky>({
    valoresIniciais: VALORES_STICKY_INICIAIS,
    ordemCampos: ORDEM_CAMPOS_STICKY,
    validar: validarCamposSticky,
    salvar: async (valores) => valoresDeSticky(await stickyConfigSalvar(configDeSticky(valores))),
  });
  const { carregar: aplicarValores, valores: v, definir, campo, retorno } = formulario;
  const { mostrarErro } = retorno;
  const campoTexto = useRef<HTMLInputElement>(null);

  useEffect(() => {
    let ativo = true;
    stickyConfigLer()
      .then((cfg) => {
        if (ativo) aplicarValores(valoresDeSticky(cfg));
      })
      .catch((e: unknown) => {
        if (ativo) mostrarErro(mensagemDeErro(e));
      });
    return () => {
      ativo = false;
    };
  }, [aplicarValores, mostrarErro]);

  async function escolherPastaDasNotas() {
    try {
      const escolhida = await escolherPasta("Escolha a pasta das notas dentro do cofre");
      if (escolhida === null) return;
      const relativa = caminhoRelativoAoCofre(escolhida, await cofreCaminho());
      if (relativa === null) {
        mostrarErro("Escolha uma pasta dentro do cofre (e não o próprio cofre).");
        return;
      }
      definir("pasta", relativa);
    } catch (e) {
      mostrarErro(mensagemDeErro(e));
    }
  }

  function inserirVariavel(variavel: string) {
    const campoEl = campoTexto.current;
    const inicio = campoEl?.selectionStart ?? v.textoNotificacao.length;
    const fim = campoEl?.selectionEnd ?? v.textoNotificacao.length;
    const novo = inserirNoTexto(v.textoNotificacao, inicio, fim, variavel);
    definir("textoNotificacao", novo.texto);
    window.requestAnimationFrame(() => {
      campoEl?.focus();
      campoEl?.setSelectionRange(novo.cursor, novo.cursor);
    });
  }

  const previa = aplicarTextoNotificacao(v.textoNotificacao, TAREFA_DE_EXEMPLO, DURACAO_DE_EXEMPLO_MIN);

  return (
    <section className="secao-config" id="cfg-sticky">
      <FormularioConfig formulario={formulario}>
        <section className="cartao cartao-agente" aria-labelledby="cs-h-pasta">
          <TituloCartao icone={<StickyNote className="icone-md" strokeWidth={1.75} aria-hidden />} id="cs-h-pasta">
            Pasta no cofre
          </TituloCartao>
          <Campo
            rotulo="Pasta das notas"
            ajuda="Um arquivo .md por nota e o Fila de Foco.md ficam aqui. O Vault Search indexa a pasta."
            {...campo("pasta")}
          >
            {(p) => (
              <div className="sn-cs-linha-campo">
                <input className="campo mono" type="text" readOnly {...p} value={v.pasta === "" ? "" : `${v.pasta}/`} />
                <button type="button" className="botao" onClick={() => void escolherPastaDasNotas()}>
                  <FolderOpen className="icone-sm" strokeWidth={1.75} aria-hidden />
                  Escolher pasta
                </button>
              </div>
            )}
          </Campo>
        </section>

        <section className="cartao cartao-agente" aria-labelledby="cs-h-janelas">
          <TituloCartao icone={<PictureInPicture2 className="icone-md" strokeWidth={1.75} aria-hidden />} id="cs-h-janelas">
            Janelas flutuantes
          </TituloCartao>
          <div className="sn-cs-chaves">
            <LinhaChave
              rotulo="Fixar no topo ao abrir"
              legenda="As notas e o widget ficam por cima dos outros apps."
              marcado={v.fixarPadrao}
              aoMudar={(m) => definir("fixarPadrao", m)}
            />
            <LinhaChave
              rotulo="Proteção de captura ligada por padrão"
              legenda="Esconde as janelas quando você compartilha a tela no Teams, Meet ou OBS. Quem vê a transmissão não as enxerga; você continua vendo."
              marcado={v.protecaoPadrao}
              aoMudar={(m) => definir("protecaoPadrao", m)}
            />
            <LinhaChave
              rotulo="Restaurar as janelas abertas ao iniciar o app"
              legenda="As notas destacadas voltam para o mesmo lugar e tamanho."
              marcado={v.restaurarJanelas}
              aoMudar={(m) => definir("restaurarJanelas", m)}
            />
            <LinhaChave
              rotulo="Abrir o widget de Foco junto com o app"
              legenda="O Foco aparece sempre que o app inicia, mesmo que você o tenha fechado na última vez. Posição e bolinha continuam como você deixou."
              marcado={v.abrirFocoAoIniciar}
              aoMudar={(m) => definir("abrirFocoAoIniciar", m)}
            />
          </div>
          <p className="legenda">
            A proteção de captura precisa do Windows 10 versão 2004 ou mais novo. Em versões mais antigas as janelas
            abrem normalmente e aparecem para quem estiver vendo a sua tela; o app avisa na própria janela.
          </p>
        </section>

        <section className="cartao cartao-agente" aria-labelledby="cs-h-timer">
          <TituloCartao icone={<Timer className="icone-md" strokeWidth={1.75} aria-hidden />} id="cs-h-timer">
            Timer do Foco
          </TituloCartao>
          <div className="grupo-campo">
            <span className="rotulo" id="cs-dur-rot">
              Duração padrão de uma tarefa nova
            </span>
            <div className="sn-segmentado" role="radiogroup" aria-labelledby="cs-dur-rot">
              {DURACOES_PADRAO.map((min) => (
                <button
                  key={min ?? "sem"}
                  type="button"
                  role="radio"
                  aria-checked={v.duracaoPadraoMin === min}
                  aria-selected={v.duracaoPadraoMin === min}
                  onClick={() => definir("duracaoPadraoMin", min)}
                >
                  {min === null ? "Sem timer" : formatarMinutos(min)}
                </button>
              ))}
            </div>
            <p className="legenda">Você ainda pode mudar a duração de cada tarefa ao adicioná-la.</p>
          </div>

          <div className="grupo-campo">
            <span className="rotulo">Ao zerar o timer</span>
            <div className="sn-cs-chaves">
              <LinhaChave rotulo="Tocar um som" marcado={v.somAoZerar} aoMudar={(m) => definir("somAoZerar", m)} />
              <LinhaChave
                rotulo="Mostrar notificação do Windows"
                legenda="A notificação não tira o foco do app em que você está."
                marcado={v.notificacaoAoZerar}
                aoMudar={(m) => definir("notificacaoAoZerar", m)}
              />
            </div>
          </div>

          <Campo
            rotulo="Texto da notificação"
            ajuda={
              <>
                {"{tarefa}"} vira o nome da tarefa e {"{duracao}"} o tempo definido para ela.
              </>
            }
            {...campo("textoNotificacao")}
          >
            {(p) => (
              <>
                <div className="sn-cs-linha-campo">
                  <input
                    ref={campoTexto}
                    className="campo"
                    type="text"
                    {...p}
                    value={v.textoNotificacao}
                    disabled={!v.notificacaoAoZerar}
                    onChange={(e) => definir("textoNotificacao", e.target.value)}
                  />
                  <button
                    type="button"
                    className="botao botao-discreto"
                    title="Voltar ao texto original"
                    disabled={!v.notificacaoAoZerar || v.textoNotificacao === TEXTO_NOTIFICACAO_PADRAO}
                    onClick={() => definir("textoNotificacao", TEXTO_NOTIFICACAO_PADRAO)}
                  >
                    <RotateCcw className="icone-sm" strokeWidth={1.75} aria-hidden />
                    Restaurar padrão
                  </button>
                </div>
                <div className="sn-cs-vars" role="group" aria-label="Variáveis disponíveis">
                  <span className="legenda">Clique para inserir:</span>
                  {VARIAVEIS_NOTIFICACAO.map((variavel) => (
                    <button
                      key={variavel}
                      type="button"
                      className="sn-cs-var"
                      title={variavel === "{tarefa}" ? "Insere o nome da tarefa" : "Insere a duração da tarefa"}
                      disabled={!v.notificacaoAoZerar}
                      onClick={() => inserirVariavel(variavel)}
                    >
                      {variavel}
                    </button>
                  ))}
                </div>
                {!v.notificacaoAoZerar && (
                  <p className="legenda sn-cs-motivo">
                    Desativado: ligue "Mostrar notificação do Windows" para editar o texto.
                  </p>
                )}
              </>
            )}
          </Campo>

          <div className="grupo-campo">
            <div className="sn-cs-previa-rot">
              <span className="rotulo">Prévia da notificação</span>
              <span className="legenda">Atualiza enquanto você digita</span>
            </div>
            <div
              className={`sn-cs-notif${v.notificacaoAoZerar ? "" : " desligada"}`}
              role="status"
              aria-live="polite"
            >
              <span className="sn-cs-icone-app" aria-hidden="true">
                <Bell className="icone-md" strokeWidth={1.75} />
              </span>
              <div>
                <strong>AI Ecosystem</strong>
                <p>{previa}</p>
              </div>
            </div>
          </div>
        </section>
      </FormularioConfig>
    </section>
  );
}
