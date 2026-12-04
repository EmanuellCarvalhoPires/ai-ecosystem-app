// Painel "Definir timer" do widget de Foco: atalhos de duração, campo para digitar ("1h30") e o
// botão Definir. Abre dentro do card, abaixo do botão (o card e a janela crescem para baixo), então
// nunca fica fora da janela.
import { useEffect, useRef, useState, type FormEvent } from "react";
import { DURACOES_RAPIDAS, formatarMinutos } from "../telas/sticky-notes/duracao";
import { duracaoDoFormulario } from "../telas/sticky-notes/focoLogica";

const DICA = "Aceita 25, 45min ou 1h30. Enter confirma, Esc fecha.";

export function PopoverTimer({
  aoDefinir,
  aoFechar,
}: {
  /** Recebe os minutos; devolve `true` se deu certo (o popover fecha). */
  aoDefinir: (minutos: number) => Promise<boolean>;
  aoFechar: () => void;
}) {
  const [escolha, setEscolha] = useState<number | null>(null);
  const [texto, setTexto] = useState("");
  const [erro, setErro] = useState<string | null>(null);
  const campo = useRef<HTMLInputElement>(null);
  const fecharRef = useRef(aoFechar);
  useEffect(() => {
    fecharRef.current = aoFechar;
  });

  useEffect(() => {
    campo.current?.focus();
    function aoTeclar(e: KeyboardEvent) {
      if (e.key !== "Escape") return;
      e.stopPropagation();
      fecharRef.current();
    }
    document.addEventListener("keydown", aoTeclar, true);
    return () => document.removeEventListener("keydown", aoTeclar, true);
  }, []);

  async function enviar(e: FormEvent) {
    e.preventDefault();
    const duracao = duracaoDoFormulario(escolha, texto);
    if (!duracao.ok) {
      setErro(duracao.motivo);
      return;
    }
    if (duracao.minutos === null) {
      setErro("Escolha uma duração ou digite uma.");
      return;
    }
    setErro(null);
    if (await aoDefinir(duracao.minutos)) aoFechar();
  }

  return (
    <div className="sn-popover wf-pop" role="dialog" aria-label="Definir timer">
      <h2 className="wf-pop-titulo">Definir timer</h2>
      <div className="wf-chips" role="group" aria-label="Atalhos de duração">
        {DURACOES_RAPIDAS.map((min) => (
          <button
            key={min}
            type="button"
            className="wf-chip"
            aria-pressed={escolha === min}
            onClick={() => {
              setEscolha(escolha === min ? null : min);
              setErro(null);
            }}
          >
            {formatarMinutos(min)}
          </button>
        ))}
      </div>
      <hr className="wf-divisor" />
      <form className="wf-linha-campo" onSubmit={(e) => void enviar(e)}>
        <label className="wf-campo-rotulo">
          <span className="wf-rotulo">Ou digite a duração</span>
          <input
            ref={campo}
            className="sn-campo"
            type="text"
            inputMode="text"
            placeholder="ex.: 1h30"
            value={texto}
            aria-invalid={erro !== null}
            aria-describedby="wf-pop-dica"
            onChange={(e) => {
              setTexto(e.target.value);
              setErro(null);
            }}
          />
        </label>
        <button type="submit" className="sn-botao sn-botao-primario wf-btn">
          Definir
        </button>
      </form>
      <p id="wf-pop-dica" className={`wf-dica-teclas${erro !== null ? " wf-dica-erro" : ""}`} role={erro !== null ? "alert" : undefined}>
        {erro ?? DICA}
      </p>
    </div>
  );
}
