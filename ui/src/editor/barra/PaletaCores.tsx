// Seletor de cor da barra de edição: botão dividido (reaplica a última cor / abre
// a paleta). A paleta é desenhada num portal em `document.body` (position: fixed)
// para não ser cortada pelo overflow-x da barra.
import { useEffect, useState, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";
import { ChevronDown, type LucideIcon } from "lucide-react";
import { validarCor } from "../htmlSeguro";
import { usePopupAncorado } from "./MenuSuspenso";
import { rotuloDaCor, type GrupoCores } from "./paletasCores";

/** Campo "Outra cor" e botões do rodapé da paleta. */
function RodapePaleta({
  aoAplicarCor,
  aoRemover,
}: {
  aoAplicarCor: (cor: string) => void;
  aoRemover?: () => void;
}) {
  const [texto, setTexto] = useState("");
  const valida = validarCor(texto);

  function aplicar() {
    if (valida !== null) aoAplicarCor(valida);
  }

  return (
    <div className="paleta-cores-rodape">
      <label className="paleta-cores-outra">
        <span className="legenda">Outra cor</span>
        <input
          type="text"
          className="campo"
          placeholder="#rrggbb"
          autoComplete="off"
          spellCheck={false}
          value={texto}
          onChange={(e) => setTexto(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              aplicar();
            }
          }}
        />
      </label>
      <button
        type="button"
        className="botao botao-primario"
        disabled={valida === null}
        onMouseDown={(e) => e.preventDefault()}
        onClick={aplicar}
      >
        Aplicar
      </button>
      {aoRemover && (
        <button
          type="button"
          className="botao"
          onMouseDown={(e) => e.preventDefault()}
          onClick={aoRemover}
        >
          Remover cor
        </button>
      )}
    </div>
  );
}

/** Botão de cor com paleta: o principal reaplica `corAtual`, a seta abre a paleta. */
export function SeletorDeCor({
  rotulo,
  icone: Icone,
  corAtual,
  paleta,
  aoAplicar,
  aoEscolherCor,
  aoRemover,
  desabilitado,
}: {
  rotulo: string;
  icone: LucideIcon;
  corAtual: string;
  paleta: GrupoCores[];
  /** Reaplica a última cor (clique no botão principal). */
  aoAplicar: (cor: string) => void;
  /** Cor escolhida na paleta: o chamador guarda como última cor e aplica. */
  aoEscolherCor: (cor: string) => void;
  aoRemover?: () => void;
  desabilitado?: boolean;
}) {
  const { aberto, setAberto, ancoraRef, popupRef, montarPopup } = usePopupAncorado();
  const corDaBarra = validarCor(corAtual);

  // Ao abrir, o foco vai à primeira amostra.
  useEffect(() => {
    if (!aberto) return;
    popupRef.current?.querySelector<HTMLButtonElement>(".paleta-cores-amostra")?.focus({
      preventScroll: true,
    });
  }, [aberto, popupRef]);

  function escolher(cor: string) {
    setAberto(false);
    aoEscolherCor(cor);
  }

  function remover() {
    setAberto(false);
    aoRemover?.();
  }

  /** Setas movem o foco pela grade de amostras (linha a linha, coluna a coluna). */
  function aoTeclarPaleta(evento: KeyboardEvent<HTMLDivElement>) {
    const { key } = evento;
    if (key === "Escape") {
      evento.preventDefault();
      evento.stopPropagation();
      setAberto(false);
      ancoraRef.current?.querySelector<HTMLButtonElement>(".seletor-cor-seta")?.focus();
      return;
    }
    if (key !== "ArrowDown" && key !== "ArrowUp" && key !== "ArrowLeft" && key !== "ArrowRight") return;
    const atual = document.activeElement;
    if (!(atual instanceof HTMLElement) || !atual.classList.contains("paleta-cores-amostra")) return;
    const grades = Array.from(
      popupRef.current?.querySelectorAll<HTMLElement>(".paleta-cores-grade") ?? [],
    );
    const linhas = grades.map((grade) => Array.from(grade.children) as HTMLElement[]);
    const linha = linhas.findIndex((amostras) => amostras.includes(atual));
    if (linha < 0) return;
    const coluna = linhas[linha].indexOf(atual);
    let novaLinha = linha;
    let novaColuna = coluna;
    if (key === "ArrowDown") novaLinha = Math.min(linha + 1, linhas.length - 1);
    else if (key === "ArrowUp") novaLinha = Math.max(linha - 1, 0);
    else if (key === "ArrowRight") novaColuna = Math.min(coluna + 1, linhas[linha].length - 1);
    else novaColuna = Math.max(coluna - 1, 0);
    novaColuna = Math.min(novaColuna, linhas[novaLinha].length - 1);
    evento.preventDefault();
    linhas[novaLinha][novaColuna]?.focus({ preventScroll: true });
  }

  return (
    <div
      className="seletor-cor"
      role="group"
      aria-label={rotulo}
      ref={(elemento) => {
        ancoraRef.current = elemento;
      }}
    >
      <button
        type="button"
        className="botao-edicao seletor-cor-principal"
        aria-label={`${rotulo}: aplicar a última cor`}
        title={rotulo}
        disabled={desabilitado}
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => aoAplicar(corAtual)}
      >
        <Icone aria-hidden />
        {corDaBarra !== null && (
          <span className="seletor-cor-barra" style={{ backgroundColor: corDaBarra }} />
        )}
      </button>
      <button
        type="button"
        className="botao-edicao seletor-cor-seta"
        aria-label={`${rotulo}: escolher a cor`}
        title="Escolher a cor"
        aria-haspopup="dialog"
        aria-expanded={aberto}
        disabled={desabilitado}
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => setAberto((atual) => !atual)}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" && !aberto) {
            e.preventDefault();
            setAberto(true);
          }
        }}
      >
        <ChevronDown aria-hidden />
      </button>
      {aberto &&
        createPortal(
          <div
            ref={montarPopup}
            className="paleta-cores"
            role="dialog"
            aria-label={`Paleta de cores: ${rotulo}`}
            onKeyDown={aoTeclarPaleta}
          >
            {paleta.map((grupo) => (
              <div key={grupo.titulo} className="paleta-cores-grupo">
                <span className="legenda">{grupo.titulo}</span>
                {grupo.linhas.map((linha, indice) => (
                  <div key={indice} className="paleta-cores-grade">
                    {linha.map((cor) => {
                      const valida = validarCor(cor);
                      if (valida === null) return null;
                      return (
                        <button
                          key={cor}
                          type="button"
                          className="paleta-cores-amostra"
                          aria-label={rotuloDaCor(cor)}
                          title={rotuloDaCor(cor)}
                          style={{ backgroundColor: valida }}
                          onMouseDown={(e) => e.preventDefault()}
                          onClick={() => escolher(valida)}
                        />
                      );
                    })}
                  </div>
                ))}
              </div>
            ))}
            <RodapePaleta aoAplicarCor={escolher} aoRemover={aoRemover ? remover : undefined} />
          </div>,
          document.body,
        )}
    </div>
  );
}
