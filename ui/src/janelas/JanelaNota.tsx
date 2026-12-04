// Nota flutuante (tela nota-flutuante do artefato aprovado): barra de arraste com o título e os
// botões Cor, Fixar no topo, Proteção de captura, Mais opções e Fechar; o editor Markdown da nota;
// aviso quando o Windows não suporta a proteção de captura; rodapé com o salvamento e o contador.
import { useEffect, useRef, useState } from "react";
import {
  AlertTriangle,
  Archive,
  ArchiveRestore,
  Check,
  CircleAlert,
  Eye,
  EyeOff,
  LoaderCircle,
  Palette,
  Pin,
  PinOff,
  RefreshCw,
  X,
} from "lucide-react";
import {
  janelaFlutuanteFechar,
  janelaFlutuanteFixar,
  janelaFlutuanteProteger,
  stickyArquivar,
  stickyDefinirCor,
  type CorNota,
  type EstadoJanela,
  type NotaAdesiva,
} from "../telas/sticky-notes/apiSticky";
import { EditorSticky } from "../telas/sticky-notes/EditorSticky";
import { useNotas } from "../telas/sticky-notes/estadoNotas";
import { MenuAcoes, usePopoverAncorado, usePosicaoPopover, type ItemAcao } from "../telas/sticky-notes/MenuNota";
import { resumoTarefas } from "../telas/sticky-notes/notasLogica";
import { rotuloSalvamento } from "../telas/sticky-notes/salvamentoSticky";
import { classeDaCor, SeletorCor } from "../telas/sticky-notes/SeletorCor";
import { useEdicaoNota } from "../telas/sticky-notes/useEdicaoNota";
import { BotaoMini } from "./BotaoMini";
import {
  textoDeErro,
  useEstadoJanela,
  useSalvarAntesDeSair,
  useSalvarAoPerderFoco,
} from "./usarJanela";

const AVISO_SEM_PROTECAO =
  "Este Windows não permite esconder a janela ao compartilhar a tela. Ela vai aparecer para quem estiver vendo.";
const DICA_SEM_PROTECAO =
  "Indisponível neste Windows: a proteção precisa do Windows 10 versão 2004 ou mais novo";

/** Popover de cor da barra: as 7 amostras com a legenda. */
function BotaoCor({
  cor,
  aoEscolher,
  desabilitado,
}: {
  cor: CorNota;
  aoEscolher: (cor: CorNota) => void;
  desabilitado: boolean;
}) {
  const [aberto, setAberto] = useState(false);
  const botao = useRef<HTMLButtonElement>(null);
  const raiz = usePopoverAncorado(aberto, () => setAberto(false), botao);
  usePosicaoPopover(aberto, raiz, botao, "esquerda");
  return (
    <span className="sn-ancora">
      <BotaoMini
        ref={botao}
        icone={Palette}
        rotulo="Cor da nota"
        expandido={aberto}
        temPopover
        desabilitado={desabilitado}
        aoClicar={() => setAberto((a) => !a)}
      />
      {aberto && (
        <div ref={raiz} className="sn-popover fl-pop-cor" role="dialog" aria-label="Cor da nota">
          <span className="legenda">Cor da nota</span>
          <SeletorCor
            valor={cor}
            aoEscolher={(nova) => {
              setAberto(false);
              aoEscolher(nova);
            }}
          />
        </div>
      )}
    </span>
  );
}

function NotaNaJanela({ nota, rotulo, estado }: { nota: NotaAdesiva; rotulo: string; estado: EstadoJanela | undefined }) {
  const edicao = useEdicaoNota(nota);
  const [editandoTitulo, setEditandoTitulo] = useState(false);
  const [aviso, setAviso] = useState<string | null>(null);
  const [fecharSemSalvar, setFecharSemSalvar] = useState(false);
  const tarefas = resumoTarefas(nota.corpo);
  const protecaoOk = estado?.protecao_suportada !== false;
  const { salvarAgora } = edicao;

  useSalvarAntesDeSair();
  useSalvarAoPerderFoco(salvarAgora);

  async function agir(falha: string, acao: () => Promise<unknown>) {
    try {
      await acao();
      setAviso(null);
    } catch (e) {
      setAviso(textoDeErro(falha, e));
    }
  }

  async function aposSalvar(falha: string, acao: () => Promise<unknown>) {
    await salvarAgora();
    await agir(falha, acao);
  }

  async function fechar() {
    const salvou = await salvarAgora();
    if (!salvou && !fecharSemSalvar) {
      setFecharSemSalvar(true);
      setAviso("Não consegui salvar a nota. Clique em fechar de novo para sair sem salvar.");
      return;
    }
    await agir("Não consegui fechar a janela.", () => janelaFlutuanteFechar(rotulo));
  }

  const itensMenu: ItemAcao[] = [
    {
      id: "cor",
      rotulo: "Cor",
      icone: Palette,
      submenuCor: {
        cor: nota.cor,
        aoEscolher: (cor) => void aposSalvar("Não consegui mudar a cor.", () => stickyDefinirCor(nota.id, cor)),
      },
    },
    {
      id: "arquivar",
      rotulo: nota.arquivada ? "Desarquivar" : "Arquivar",
      icone: nota.arquivada ? ArchiveRestore : Archive,
      aoClicar: () =>
        void aposSalvar(
          nota.arquivada ? "Não consegui desarquivar a nota." : "Não consegui arquivar a nota.",
          () => stickyArquivar(nota.id, !nota.arquivada),
        ),
    },
    { id: "fechar", rotulo: "Fechar janela", icone: X, separadorAntes: true, aoClicar: () => void fechar() },
  ];

  const situacao = edicao.situacao;
  const ocupado = situacao === "salvando" || situacao === "sujo";
  const titulo = edicao.titulo.trim() === "" ? "Nota sem título" : edicao.titulo;

  return (
    <section className={`fl-card fl-nota ${classeDaCor(nota.cor)}`} aria-label={`Nota adesiva: ${titulo}`}>
      <div className="fl-barra" data-tauri-drag-region>
        <span className="fl-alca" data-tauri-drag-region title="Arraste para mover · clique duas vezes para renomear">
          {editandoTitulo ? (
            <input
              className="fl-titulo-campo"
              type="text"
              value={edicao.titulo}
              placeholder="Nota sem título"
              aria-label="Título da nota (primeira linha do arquivo)"
              autoFocus
              onChange={(e) => edicao.aoMudarTitulo(e.target.value)}
              onBlur={() => setEditandoTitulo(false)}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === "Escape") {
                  e.preventDefault();
                  setEditandoTitulo(false);
                }
              }}
            />
          ) : (
            <b data-tauri-drag-region onDoubleClick={() => setEditandoTitulo(true)}>
              {titulo}
            </b>
          )}
        </span>
        <BotaoCor
          cor={nota.cor}
          desabilitado={situacao === "conflito"}
          aoEscolher={(cor) => void aposSalvar("Não consegui mudar a cor.", () => stickyDefinirCor(nota.id, cor))}
        />
        <BotaoMini
          icone={estado?.fixada ? Pin : PinOff}
          rotulo={estado?.fixada ? "Fixar no topo: ligado" : "Fixar no topo: desligado"}
          titulo={estado?.fixada ? "Fixar no topo: ligado · clique para soltar" : "Fixar no topo: desligado · clique para fixar"}
          pressionado={estado?.fixada ?? false}
          desabilitado={estado === undefined}
          aoClicar={() =>
            void agir("Não consegui fixar a janela.", () => janelaFlutuanteFixar(rotulo, !(estado?.fixada ?? false)))
          }
        />
        <BotaoMini
          icone={estado?.protegida && protecaoOk ? EyeOff : Eye}
          rotulo={protecaoOk ? (estado?.protegida ? "Proteção de captura: ligada" : "Proteção de captura: desligada") : "Proteção de captura: indisponível neste Windows"}
          titulo={
            protecaoOk
              ? estado?.protegida
                ? "Proteção de captura: ligada · oculta ao compartilhar a tela"
                : "Proteção de captura: desligada · clique para ocultar ao compartilhar a tela"
              : DICA_SEM_PROTECAO
          }
          pressionado={protecaoOk ? (estado?.protegida ?? false) : undefined}
          desabilitado={estado === undefined || !protecaoOk}
          aoClicar={() =>
            void agir("Não consegui mudar a proteção de captura.", () =>
              janelaFlutuanteProteger(rotulo, !(estado?.protegida ?? false)),
            )
          }
        />
        <MenuAcoes
          rotuloBotao="Mais opções"
          rotuloMenu="Opções da nota"
          itens={itensMenu}
          classeBotao="fl-mini"
          classeMenu="fl-menu"
          dica="Mais opções"
        />
        <BotaoMini
          icone={X}
          classe="fechar"
          rotulo="Fechar janela"
          titulo="Fechar janela (a nota continua salva)"
          aoClicar={() => void fechar()}
        />
      </div>

      <div className="fl-nota-corpo">
        {!protecaoOk && (
          <p className="sn-aviso sn-aviso-alerta sn-aviso-compacto" role="status">
            <AlertTriangle className="icone-md" strokeWidth={1.75} aria-hidden />
            <span>{AVISO_SEM_PROTECAO}</span>
          </p>
        )}
        {aviso !== null && (
          <p className="sn-aviso sn-aviso-erro sn-aviso-compacto" role="alert">
            <CircleAlert className="icone-md" strokeWidth={1.75} aria-hidden />
            <span>{aviso}</span>
          </p>
        )}
        {situacao === "conflito" && (
          <div className="sn-aviso sn-aviso-alerta sn-aviso-compacto" role="alert">
            <AlertTriangle className="icone-md" strokeWidth={1.75} aria-hidden />
            <div className="sn-aviso-corpo">
              <strong>Esta nota mudou no disco</strong>
              <div className="sn-aviso-acoes">
                <button type="button" className="sn-botao" onClick={() => void edicao.recarregar()}>
                  <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
                  Recarregar
                </button>
                <button type="button" className="sn-botao" onClick={() => void edicao.manterMinha()}>
                  Manter a minha
                </button>
              </div>
            </div>
          </div>
        )}
        <div className="fl-nota-editor">
          <EditorSticky
            textoInicial={edicao.textoInicial}
            revisao={edicao.revisao}
            aoMudar={edicao.aoMudarTexto}
            rotulo="Texto da nota, em Markdown"
          />
        </div>
      </div>

      <div className="fl-rodape">
        <span className={`sn-salvo${ocupado ? " salvando" : ""}${situacao === "erro" ? " falhou" : ""}`} role="status" aria-live="polite">
          {ocupado ? (
            <LoaderCircle className="icone-sm" strokeWidth={1.75} aria-hidden />
          ) : situacao === "erro" || situacao === "conflito" ? (
            <CircleAlert className="icone-sm" strokeWidth={1.75} aria-hidden />
          ) : (
            <Check className="icone-sm" strokeWidth={1.75} aria-hidden />
          )}
          {rotuloSalvamento(situacao, edicao.atualizadaEm)}
        </span>
        {nota.arquivada && <span>· Arquivada</span>}
        {tarefas.total > 0 && (
          <span className="fl-contagem">
            {tarefas.feitas} de {tarefas.total}
          </span>
        )}
      </div>
    </section>
  );
}

/** Cartão simples para os casos sem nota (carregando, erro, nota que não existe mais). */
function EstadoDaJanela({ rotulo, texto, detalhe, aoTentar }: { rotulo: string | null; texto: string; detalhe?: string; aoTentar?: () => void }) {
  return (
    <section className="fl-card fl-nota" aria-label="Nota adesiva">
      <div className="fl-barra" data-tauri-drag-region>
        <span className="fl-alca" data-tauri-drag-region>
          <b data-tauri-drag-region>Nota adesiva</b>
        </span>
        <BotaoMini
          icone={X}
          classe="fechar"
          rotulo="Fechar janela"
          desabilitado={rotulo === null}
          aoClicar={() => rotulo !== null && void janelaFlutuanteFechar(rotulo).catch(() => undefined)}
        />
      </div>
      <div className="fl-estado-janela" role="status">
        <strong>{texto}</strong>
        {detalhe !== undefined && <p>{detalhe}</p>}
        {aoTentar !== undefined && (
          <button type="button" className="sn-botao" onClick={aoTentar}>
            <RefreshCw className="icone-sm" strokeWidth={1.75} aria-hidden />
            Tentar de novo
          </button>
        )}
      </div>
    </section>
  );
}

export function JanelaNota({ notaId, rotuloUrl, rotuloJanela }: { notaId: string | null; rotuloUrl: string | null; rotuloJanela: string | null }) {
  const rotulo = rotuloJanela ?? rotuloUrl;
  const { estado, carregada: janelasCarregadas } = useEstadoJanela(rotulo);
  const { notas, carregada, erro, recarregar } = useNotas();
  const id = notaId ?? estado?.nota_id ?? null;
  const nota = id === null ? undefined : notas.find((n) => n.id === id);

  // O contêiner da janela fica transparente: a nota desenha o próprio cartão.
  useEffect(() => {
    document.title = nota === undefined ? "Nota adesiva" : nota.titulo;
  }, [nota]);

  if (nota !== undefined) {
    return <NotaNaJanela key={nota.id} nota={nota} rotulo={rotulo ?? ""} estado={estado} />;
  }
  if (!carregada || (id === null && !janelasCarregadas)) {
    return <EstadoDaJanela rotulo={rotulo} texto="Carregando a nota…" />;
  }
  if (erro !== null) {
    return <EstadoDaJanela rotulo={rotulo} texto="Não consegui ler as notas" detalhe={erro} aoTentar={() => void recarregar()} />;
  }
  if (id === null) {
    return <EstadoDaJanela rotulo={rotulo} texto="Não sei qual é a nota desta janela" detalhe="Feche a janela e abra a nota de novo." />;
  }
  return (
    <EstadoDaJanela
      rotulo={rotulo}
      texto="Esta nota não existe mais"
      detalhe="O arquivo foi excluído ou movido. Feche a janela."
    />
  );
}
