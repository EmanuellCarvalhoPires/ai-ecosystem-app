import { useId, useState, type CSSProperties, type KeyboardEvent } from "react";
import { Brain, Gauge, Infinity as IconeInfinito, Loader, TriangleAlert } from "lucide-react";
import "../../estilos/raciocinio.css";
import { mensagemDeErro } from "../../api";
import { avisar } from "../comum/avisos";
import { buscaConfigDefinir, buscaRaciocinioMedir, type EstadoBusca } from "./apiBusca";
import {
  acaoDoCard,
  avisoAoMedir,
  avisoAoSalvar,
  avisoDoCard,
  descricaoDoNivel,
  ehIlimitado,
  LIMITE_ILIMITADO,
  LIMITE_PASSO,
  maximoDoSlider,
  nivelMarcado,
  opcoesBloqueadas,
  percentualSlider,
  seloDoCard,
  situacaoDoRaciocinio,
  sliderParaTokens,
  textoBalao,
  textoCusto,
  textoVelocidadeMedida,
  tituloDoNivel,
  tokensParaSlider,
} from "./estadoRaciocinio";

/** Id do card "Motor local", para onde o aviso de "sem GPU" leva. */
export const ID_CARD_MOTOR_LOCAL = "cfg-busca-motor-local";

const TECLAS_SLIDER = new Set(["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End", "PageUp", "PageDown"]);

/**
 * Card "Raciocínio da IA local" (Configurações, Busca com IA): controle deslizante de Desligado
 * até o limite em tokens por pergunta, com a posição máxima liberando o raciocínio completo (sem
 * limitar o agente).
 */
export function CardRaciocinio({
  estado,
  aoAtualizar,
}: {
  estado: EstadoBusca;
  aoAtualizar: (e: EstadoBusca) => void;
}) {
  const id = useId();
  const r = estado.raciocinio;
  const [medindo, setMedindo] = useState(false);
  const [erroTeste, setErroTeste] = useState<string | null>(null);
  const [salvando, setSalvando] = useState(false);
  const [valorArraste, setValorArraste] = useState<number | null>(null);

  const situacao = situacaoDoRaciocinio(r, medindo, erroTeste);
  const bloqueadas = opcoesBloqueadas(situacao);
  const marcado = nivelMarcado(r);
  const aviso = avisoDoCard(situacao, r, erroTeste);
  const acao = acaoDoCard(situacao);
  const velocidade = textoVelocidadeMedida(r);
  const tokensPorSegundo = r.medicao?.tokens_por_segundo ?? null;
  const ocupado = salvando || medindo;
  const desabilitado = ocupado || bloqueadas;

  const passo = r.passo ?? LIMITE_PASSO;
  const maxSlider = maximoDoSlider(r);
  const valorIlimitado = r.ilimitado ?? LIMITE_ILIMITADO;
  const valorAtual = bloqueadas ? 0 : (valorArraste ?? marcado);
  const posSlider = tokensParaSlider(valorAtual, r);
  const pct = percentualSlider(posSlider, maxSlider);
  const completo = ehIlimitado(valorAtual);

  const marcas = [
    { tokens: 0, rotulo: "Desligado" },
    { tokens: r.sugerido, rotulo: "1.500", sugerido: true },
    { tokens: 3000, rotulo: "3.000" },
    { tokens: 6000, rotulo: "6.000" },
    { tokens: valorIlimitado, rotulo: "Completo", ilimitado: true },
  ];

  async function escolher(tokens: number) {
    if (tokens === marcado || desabilitado) return;
    setSalvando(true);
    try {
      aoAtualizar(await buscaConfigDefinir({ raciocinio_tokens: tokens }));
      avisar(avisoAoSalvar(tokens), { tipo: "sucesso" });
    } catch (e: unknown) {
      avisar(`Não foi possível salvar: ${mensagemDeErro(e)}`, { tipo: "erro" });
    } finally {
      setSalvando(false);
      setValorArraste(null);
    }
  }

  function confirmarArraste() {
    if (valorArraste === null) return;
    const alvo = valorArraste;
    if (alvo === marcado) {
      setValorArraste(null);
      return;
    }
    void escolher(alvo);
  }

  function aoSoltarTecla(e: KeyboardEvent<HTMLInputElement>) {
    if (TECLAS_SLIDER.has(e.key)) confirmarArraste();
  }

  async function medir() {
    setMedindo(true);
    setErroTeste(null);
    try {
      const novo = await buscaRaciocinioMedir();
      aoAtualizar(novo);
      avisar(avisoAoMedir(novo.raciocinio), { tipo: "sucesso" });
    } catch (e: unknown) {
      setErroTeste(mensagemDeErro(e));
    } finally {
      setMedindo(false);
    }
  }

  function aoClicarAcao() {
    if (acao === null) return;
    if (acao.tipo === "medir") {
      void medir();
      return;
    }
    const alvo = document.getElementById(ID_CARD_MOTOR_LOCAL);
    alvo?.scrollIntoView({ behavior: "smooth", block: "center" });
    alvo?.focus({ preventScroll: true });
  }

  const estiloSlider = { "--slider-pct": pct } as CSSProperties;

  return (
    <div className="cartao cartao-agente raciocinio-card" aria-busy={medindo}>
      <div className="raciocinio-cabecalho">
        <h3>Raciocínio da IA local</h3>
        <span className={`raciocinio-selo raciocinio-selo-${situacao}`} role="status">
          {situacao === "medindo" ? (
            <Loader className="icone-sm raciocinio-girando" strokeWidth={1.75} aria-hidden />
          ) : situacao === "sem_gpu" || situacao === "nao_expoe" || situacao === "erro_teste" ? (
            <TriangleAlert className="icone-sm" strokeWidth={1.75} aria-hidden />
          ) : (
            <Brain className="icone-sm" strokeWidth={1.75} aria-hidden />
          )}
          {seloDoCard(situacao)}
        </span>
      </div>
      <p className="descricao">
        A IA pensa antes de responder e guarda esse raciocínio no log. O raciocínio não aparece na resposta. Arraste para
        ajustar o limite de tokens por pergunta ou leve ao máximo para liberar o raciocínio completo.
      </p>

      <div className={`raciocinio-slider-bloco${desabilitado ? " is-indisponivel" : ""}`}>
        <div className="raciocinio-slider-area" style={estiloSlider}>
          <div className={`raciocinio-balao${completo ? " is-completo" : ""}`} aria-hidden="true">
            {completo && <IconeInfinito size={13} strokeWidth={1.75} aria-hidden />}
            <span>{textoBalao(valorAtual)}</span>
          </div>
          <input
            id={`${id}-slider`}
            className="raciocinio-slider"
            type="range"
            min={0}
            max={maxSlider}
            step={passo}
            value={posSlider}
            disabled={desabilitado}
            aria-label="Limite de raciocínio por pergunta"
            aria-valuetext={tituloDoNivel(valorAtual)}
            onChange={(e) => {
              const tokens = sliderParaTokens(Number(e.target.value), r);
              setValorArraste(tokens);
            }}
            onPointerUp={confirmarArraste}
            onTouchEnd={confirmarArraste}
            onKeyUp={aoSoltarTecla}
            onBlur={confirmarArraste}
          />
        </div>

        <div className="raciocinio-marcas" role="group" aria-label="Atalhos de limite de raciocínio">
          {marcas.map((m) => {
            const ativo = m.ilimitado ? completo : valorAtual === m.tokens;
            return (
              <button
                key={m.tokens}
                type="button"
                className={`raciocinio-marca${ativo ? " is-ativa" : ""}`}
                disabled={desabilitado}
                onClick={() => void escolher(m.tokens)}
              >
                {m.ilimitado && <IconeInfinito size={12} strokeWidth={1.75} aria-hidden />}
                <span>{m.rotulo}</span>
              </button>
            );
          })}
        </div>

        <div className={`raciocinio-resumo${valorAtual > 0 ? " is-ativo" : ""}`}>
          <span className="raciocinio-opcao-texto">
            <span className="raciocinio-opcao-titulo">
              {tituloDoNivel(valorAtual)}
              {valorAtual === r.sugerido && !bloqueadas && <span className="raciocinio-sugerido">Sugerido</span>}
              {completo && !bloqueadas && <span className="raciocinio-sugerido">Sem limite</span>}
            </span>
            <span className="legenda">{descricaoDoNivel(valorAtual)}</span>
          </span>
          <span className="raciocinio-custo">{textoCusto(situacao, valorAtual, tokensPorSegundo)}</span>
        </div>
      </div>

      <p className="legenda">
        {completo
          ? "No modo completo, o agente pensa livremente em cada chamada, sem limite de tokens nem de tempo. Use o botão Parar no chat se quiser interromper."
          : "A cota recomeça a cada pergunta, é dividida entre as chamadas ao modelo daquela pergunta e sempre guarda uma parte para o resumo final."}
      </p>
      {situacao === "pronto" && tokensPorSegundo !== null && !completo && (
        <p className="legenda">
          Raciocinar deixa a IA mais lenta e usa mais a GPU enquanto ela pensa. O tempo ao lado é o máximo de espera extra
          por pergunta, estimado a {Math.round(tokensPorSegundo)} tokens por segundo, a velocidade medida neste computador.
        </p>
      )}

      {aviso !== null && (
        <p className={`raciocinio-aviso raciocinio-aviso-${situacao}`} role={situacao === "erro_teste" ? "alert" : "note"}>
          {aviso}
        </p>
      )}

      <div className="raciocinio-rodape">
        {velocidade !== null && situacao !== "medindo" && (
          <span className="raciocinio-velocidade legenda">
            <Gauge className="icone-sm" strokeWidth={1.75} aria-hidden />
            {velocidade}
          </span>
        )}
        {acao !== null && (
          <button type="button" className="botao" disabled={ocupado} onClick={aoClicarAcao}>
            {acao.rotulo}
          </button>
        )}
      </div>

      <p className="legenda">
        O raciocínio, as mensagens e as ferramentas ficam no log até você apagar. Segredos e valores de grupos aparecem
        mascarados.
      </p>
    </div>
  );
}
