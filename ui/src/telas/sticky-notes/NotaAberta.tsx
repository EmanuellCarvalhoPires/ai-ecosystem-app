// Corpo do módulo na visão Nota aberta: trilha, cabeçalho (título, indicador de salvamento, cor,
// Destacar em janela e menu ⋯), avisos (arquivada, conflito com o disco), editor Markdown e o
// painel com Arquivo, Janela flutuante e Atalhos.
import { useEffect, useRef, useState, type ReactNode } from "react";
import {
  AlertTriangle,
  Archive,
  ArrowLeft,
  Check,
  ChevronRight,
  CircleAlert,
  Copy,
  FileText,
  Keyboard,
  LoaderCircle,
  Pin,
  PinOff,
  PictureInPicture2,
  RefreshCw,
  ShieldCheck,
  ShieldOff,
} from "lucide-react";
import { linkResolver } from "../../editor/apiNotas";
import type { DestinoNota } from "../../editor/registroEditores";
import { arquivarNota, destacarNota, mudarCorNota, pedirExclusao } from "./acoesSticky";
import {
  janelaFlutuanteFixar,
  janelaFlutuanteProteger,
  type CorNota,
  type EstadoJanela,
  type NotaAdesiva,
} from "./apiSticky";
import { abrirMural, janelaDaNota, useJanelas } from "./estadoSticky";
import { EditorSticky } from "./EditorSticky";
import { itensMenuCabecalho, MenuAcoes } from "./MenuNota";
import { dataHoraLocal, horaLocal, resumoTarefas } from "./notasLogica";
import { rotuloSalvamento } from "./salvamentoSticky";
import { classeDaCor, SeletorCor } from "./SeletorCor";
import { useEdicaoNota, type EdicaoNota } from "./useEdicaoNota";
import { avisar } from "../comum/avisos";
import { mensagemDeErro } from "../../api";

type AoAbrirNota = (caminho: string, destino?: DestinoNota, novaAba?: boolean) => void;

function IndicadorSalvamento({ edicao }: { edicao: EdicaoNota }) {
  const { situacao, atualizadaEm } = edicao;
  const classe = `sn-salvo${situacao === "salvando" || situacao === "sujo" ? " salvando" : ""}${situacao === "erro" ? " falhou" : ""}`;
  return (
    <span className={classe} role="status" aria-live="polite">
      {situacao === "salvando" || situacao === "sujo" ? (
        <LoaderCircle className="icone-sm" strokeWidth={1.75} aria-hidden />
      ) : situacao === "erro" || situacao === "conflito" ? (
        <CircleAlert className="icone-sm" strokeWidth={1.75} aria-hidden />
      ) : (
        <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
      )}
      {rotuloSalvamento(situacao, atualizadaEm)}
    </span>
  );
}

function Chave({
  rotulo,
  estadoLigado,
  estadoDesligado,
  icone,
  marcada,
  desabilitada,
  aoMudar,
  legenda,
}: {
  rotulo: string;
  estadoLigado: string;
  estadoDesligado: string;
  icone: [ReactNode, ReactNode];
  marcada: boolean;
  desabilitada: boolean;
  aoMudar: (marcada: boolean) => void;
  legenda: string;
}) {
  return (
    <div className="sn-chave">
      <label className={`sn-sw${desabilitada ? " desabilitada" : ""}`}>
        <span className="nome">
          {marcada ? icone[0] : icone[1]}
          {rotulo}
        </span>
        <span className="estado-txt">{marcada ? estadoLigado : estadoDesligado}</span>
        <input
          type="checkbox"
          role="switch"
          checked={marcada}
          disabled={desabilitada}
          aria-label={rotulo}
          onChange={(e) => aoMudar(e.target.checked)}
        />
      </label>
      <p className="legenda">{legenda}</p>
    </div>
  );
}

function CartaoJanela({ janela }: { janela: EstadoJanela | undefined }) {
  async function mudar(acao: () => Promise<unknown>) {
    try {
      await acao();
    } catch (e) {
      avisar(`Não consegui mudar a janela. ${mensagemDeErro(e)}`, { tipo: "erro", duracaoMs: 8000 });
    }
  }
  const aberta = janela !== undefined;
  const protecaoOk = janela?.protecao_suportada !== false;
  return (
    <section className="sn-card" aria-labelledby="sn-c-jan">
      <div className="sn-ct">
        <PictureInPicture2 className="icone-sm" strokeWidth={1.75} aria-hidden />
        <span id="sn-c-jan">Janela flutuante</span>
      </div>
      {aberta ? (
        <span className="sn-selo sn-selo-ok">
          <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
          Aberta na área de trabalho
        </span>
      ) : (
        <span className="sn-selo">Fechada</span>
      )}
      <Chave
        rotulo="Fixar no topo"
        estadoLigado="Ligado"
        estadoDesligado="Desligado"
        icone={[
          <Pin key="a" className="icone-sm" strokeWidth={1.75} aria-hidden />,
          <PinOff key="b" className="icone-sm" strokeWidth={1.75} aria-hidden />,
        ]}
        marcada={janela?.fixada ?? false}
        desabilitada={!aberta}
        aoMudar={(v) => janela && void mudar(() => janelaFlutuanteFixar(janela.rotulo, v))}
        legenda="A janela fica por cima dos outros apps."
      />
      <Chave
        rotulo="Proteção de captura"
        estadoLigado="Ligada"
        estadoDesligado="Desligada"
        icone={[
          <ShieldCheck key="a" className="icone-sm" strokeWidth={1.75} aria-hidden />,
          <ShieldOff key="b" className="icone-sm" strokeWidth={1.75} aria-hidden />,
        ]}
        marcada={janela?.protegida ?? false}
        desabilitada={!aberta || !protecaoOk}
        aoMudar={(v) => janela && void mudar(() => janelaFlutuanteProteger(janela.rotulo, v))}
        legenda="Invisível ao compartilhar a tela no Teams, Meet e OBS."
      />
      {!aberta && <p className="legenda">Destaque a nota em janela para usar estas opções.</p>}
      {aberta && !protecaoOk && (
        <p className="sn-aviso sn-aviso-alerta sn-aviso-compacto" role="status">
          <AlertTriangle className="icone-md" strokeWidth={1.75} aria-hidden />
          <span>
            Seu Windows não suporta a proteção de captura (precisa do Windows 10 versão 2004 ou mais novo). A janela
            aparece para quem estiver vendo a sua tela.
          </span>
        </p>
      )}
    </section>
  );
}

const ATALHOS: readonly [string, string][] = [
  ["Nova nota", "Ctrl+N"],
  ["Marcar caixa", "Ctrl+Enter"],
  ["Fechar menu ou aviso", "Esc"],
];

function PainelDireito({ nota, janela }: { nota: NotaAdesiva; janela: EstadoJanela | undefined }) {
  const [copiado, setCopiado] = useState(false);
  const temporizador = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(temporizador.current), []);

  function copiar() {
    navigator.clipboard
      .writeText(nota.caminho)
      .then(() => {
        setCopiado(true);
        window.clearTimeout(temporizador.current);
        temporizador.current = window.setTimeout(() => setCopiado(false), 1500);
      })
      .catch(() => avisar("Não consegui copiar o caminho.", { tipo: "erro" }));
  }

  return (
    <aside className="sn-direito" aria-label="Detalhes da nota">
      <section className="sn-card" aria-labelledby="sn-c-arq">
        <div className="sn-ct">
          <FileText className="icone-sm" strokeWidth={1.75} aria-hidden />
          <span id="sn-c-arq">Arquivo</span>
        </div>
        <div className="sn-caminho">
          <code className="mono">{nota.caminho}</code>
          <button
            type="button"
            className="sn-btn-icone sn-pequeno"
            aria-label="Copiar caminho do arquivo"
            title="Copiar caminho"
            onClick={copiar}
          >
            {copiado ? (
              <Check className="icone-sm sn-copiado" strokeWidth={1.75} aria-hidden />
            ) : (
              <Copy className="icone-sm" strokeWidth={1.75} aria-hidden />
            )}
          </button>
        </div>
        <dl className="sn-dl">
          <dt>Criada</dt>
          <dd>{dataHoraLocal(nota.criada_em)}</dd>
          <dt>Atualizada</dt>
          <dd>{dataHoraLocal(nota.atualizada_em)}</dd>
        </dl>
      </section>

      <CartaoJanela janela={janela} />

      <section className="sn-card" aria-labelledby="sn-c-at">
        <div className="sn-ct">
          <Keyboard className="icone-sm" strokeWidth={1.75} aria-hidden />
          <span id="sn-c-at">Atalhos</span>
        </div>
        <ul className="sn-atalhos">
          {ATALHOS.map(([nome, tecla]) => (
            <li key={nome}>
              <span>{nome}</span>
              <kbd>{tecla}</kbd>
            </li>
          ))}
        </ul>
      </section>
    </aside>
  );
}

export function NotaAberta({
  nota,
  pastaRaiz,
  pedidoFocoTitulo,
  aoAbrirNota,
}: {
  nota: NotaAdesiva;
  /** Nome do módulo na trilha. */
  pastaRaiz: string;
  pedidoFocoTitulo: number;
  aoAbrirNota: AoAbrirNota;
}) {
  const edicao = useEdicaoNota(nota);
  const { janelas } = useJanelas();
  const janela = janelaDaNota(janelas, nota.id);
  const campoTitulo = useRef<HTMLInputElement>(null);
  const focoAtendido = useRef(0);
  const tarefas = resumoTarefas(nota.corpo);

  // Nota recém-criada: o cursor começa no título.
  useEffect(() => {
    if (pedidoFocoTitulo > focoAtendido.current) {
      focoAtendido.current = pedidoFocoTitulo;
      campoTitulo.current?.focus();
    }
  }, [pedidoFocoTitulo]);

  // Ctrl+Shift+A arquiva e Ctrl+Shift+D destaca, de qualquer ponto da nota.
  useEffect(() => {
    function aoTeclar(e: KeyboardEvent) {
      if (!e.ctrlKey || !e.shiftKey || e.altKey || e.metaKey) return;
      const tecla = e.key.toLowerCase();
      if (tecla === "a") {
        e.preventDefault();
        void salvarEAgir(() => arquivarNota(nota.id, !nota.arquivada));
      } else if (tecla === "d") {
        e.preventDefault();
        void destacarNota(nota.id);
      }
    }
    window.addEventListener("keydown", aoTeclar);
    return () => window.removeEventListener("keydown", aoTeclar);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [nota.id, nota.arquivada]);

  /** Grava o que está pendente antes de uma ação que reescreve o arquivo (cor, arquivar). */
  async function salvarEAgir(acao: () => Promise<void>) {
    await edicao.salvarAgora();
    await acao();
  }

  function abrirLink(alvo: string, novaAba?: boolean) {
    linkResolver(alvo, nota.caminho)
      .then((caminho) => {
        if (caminho === null) avisar(`Não achei a nota "${alvo}".`, { tipo: "aviso" });
        else aoAbrirNota(caminho, undefined, novaAba);
      })
      .catch((e: unknown) => avisar(mensagemDeErro(e), { tipo: "erro" }));
  }

  const itensMenu = itensMenuCabecalho(nota, {
    aoArquivar: () => void salvarEAgir(() => arquivarNota(nota.id, !nota.arquivada)),
    aoAbrirNoEditor: () => aoAbrirNota(nota.caminho, undefined, true),
    aoExcluir: () => pedirExclusao(nota),
  });

  return (
    <div className="sn-nota-aberta">
      <nav className="sn-trilha" aria-label="Trilha">
        <button type="button" className="sn-btn-icone" aria-label="Voltar para todas as notas" title="Voltar" onClick={abrirMural}>
          <ArrowLeft aria-hidden strokeWidth={1.75} />
        </button>
        <button type="button" className="sn-raiz-link" onClick={abrirMural}>
          {pastaRaiz}
        </button>
        <ChevronRight className="icone-sm" strokeWidth={1.75} aria-hidden />
        <b aria-current="page">{nota.titulo}</b>
      </nav>

      <header className="screen-header sn-cab">
        <div className="sn-cab-esq">
          <h1 className="sn-h1">
            <input
              ref={campoTitulo}
              className="sn-titulo"
              type="text"
              value={edicao.titulo}
              placeholder="Nota sem título"
              aria-label="Título da nota (primeira linha do arquivo)"
              onChange={(e) => edicao.aoMudarTitulo(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  document.querySelector<HTMLElement>(".sn-editor .cm-content")?.focus();
                }
              }}
            />
          </h1>
          <p className="sn-meta">
            <IndicadorSalvamento edicao={edicao} />
            {edicao.situacao === "erro" && (
              <button type="button" className="sn-botao sn-botao-discreto" onClick={() => void edicao.salvarAgora()}>
                Tentar de novo
              </button>
            )}
            <span aria-hidden="true">·</span>
            <span>Salvamento automático</span>
          </p>
        </div>
        <div className="sn-acoes">
          <SeletorCor
            valor={nota.cor}
            aoEscolher={(cor: CorNota) => void salvarEAgir(() => mudarCorNota(nota.id, cor))}
          />
          <span className="sn-sep" aria-hidden="true" />
          <button
            type="button"
            className="sn-botao sn-botao-primario"
            title={janela ? "Traz a janela da nota para a frente" : "Abre a nota numa janela flutuante (Ctrl+Shift+D)"}
            onClick={() => void destacarNota(nota.id)}
          >
            <PictureInPicture2 className="icone-sm" strokeWidth={1.75} aria-hidden />
            {janela ? "Trazer janela para frente" : "Destacar em janela"}
          </button>
          <MenuAcoes
            rotuloBotao="Mais ações da nota"
            rotuloMenu="Mais ações da nota"
            itens={itensMenu}
            classeMenu="sn-menu-direita"
          />
        </div>
      </header>

      <div className="sn-nota-corpo">
        <div className="sn-nota-grade">
        <div className="sn-nota-coluna">
          {nota.arquivada && (
            <div className="sn-aviso sn-aviso-arquivada" role="status">
              <Archive className="icone-md" strokeWidth={1.75} aria-hidden />
              <div className="sn-aviso-corpo">
                <strong>Esta nota está arquivada</strong>
                <span>Ela fica fora da lista principal e não aparece no mural.</span>
                <div className="sn-aviso-acoes">
                  <button type="button" className="sn-botao" onClick={() => void salvarEAgir(() => arquivarNota(nota.id, false))}>
                    <Archive className="icone-sm" strokeWidth={1.75} aria-hidden />
                    Desarquivar
                  </button>
                </div>
              </div>
            </div>
          )}

          {edicao.situacao === "conflito" && (
            <div className="sn-aviso sn-aviso-alerta" role="alert">
              <AlertTriangle className="icone-md" strokeWidth={1.75} aria-hidden />
              <div className="sn-aviso-corpo">
                <strong>Esta nota mudou no disco enquanto você editava</strong>
                <span>
                  {edicao.conflitoDisco !== null && horaLocal(edicao.conflitoDisco.atualizada_em) !== ""
                    ? `O arquivo foi alterado fora do app às ${horaLocal(edicao.conflitoDisco.atualizada_em)}, por exemplo no Obsidian. `
                    : "O arquivo foi alterado fora do app, por exemplo no Obsidian. "}
                  Recarregar mostra a versão do disco; manter a sua substitui o arquivo no próximo salvamento.
                </span>
                <div className="sn-aviso-acoes">
                  <button type="button" className="sn-botao" onClick={() => void edicao.recarregar()}>
                    <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
                    Recarregar
                  </button>
                  <button type="button" className="sn-botao" onClick={() => void edicao.manterMinha()}>
                    Manter a minha versão
                  </button>
                </div>
              </div>
            </div>
          )}

          <section className={`sn-pagina ${classeDaCor(nota.cor)}`} aria-label="Nota aberta">
            <EditorSticky
              textoInicial={edicao.textoInicial}
              revisao={edicao.revisao}
              aoMudar={edicao.aoMudarTexto}
              aoAbrirLink={abrirLink}
              autoFoco={false}
            />
            <div className="sn-rodape">
              {tarefas.total > 0 && (
                <>
                  <span className="sn-contador-feitos">
                    {tarefas.feitas} de {tarefas.total} feitos
                  </span>
                  <span aria-hidden="true">·</span>
                </>
              )}
              <span>Markdown ao vivo</span>
              <span className="sn-rodape-dir">
                <kbd>Ctrl</kbd> + <kbd>Enter</kbd> marca a caixa da linha
              </span>
            </div>
          </section>
        </div>

        <PainelDireito nota={nota} janela={janela} />
        </div>
      </div>
    </div>
  );
}
