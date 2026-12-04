import { useId, useState } from "react";
import { Check, ChevronRight, CircleAlert, Crosshair, LoaderCircle, Send } from "lucide-react";
import { interfaceMostrar } from "../../interfaceIa/apiInterface";
import { mensagemDeErro } from "../../api";
import { avisar } from "../comum/avisos";
import type { PassoAgente } from "./apiBusca";
import { ICONES_TOOL } from "./iconesBusca";
import { argumentosDoPasso, avisoDeCorte, consultaDaChamada, formatarDuracao, podeMostrarDeNovo, rotuloPasso, textoSemExecucao, tipoDaTool } from "./passosBusca";
import { Recolhivel } from "./Recolhivel";

function BlocoDoPasso({ rotulo, texto, vazio }: { rotulo: string; texto: string | null; vazio: string }) {
  const rotuloId = useId();
  return (
    <div className="busca-passo-bloco">
      <span className="busca-passo-rotulo" id={rotuloId}>
        {rotulo}
      </span>
      <pre className="busca-passo-codigo" tabIndex={0} role="region" aria-labelledby={rotuloId}>
        {texto === null || texto === "" ? vazio : texto}
      </pre>
    </div>
  );
}

/**
 * Bloco "Consulta" (AIE-88): o JSON bruto que a IA emitiu e o que o app de fato executou depois de
 * preencher os padrões (escopo, filtros, caminho completo...).
 */
function BlocoConsulta({ passo, executando }: { passo: PassoAgente; executando: boolean }) {
  const rotuloId = useId();
  const iaId = useId();
  const appId = useId();
  const consulta = consultaDaChamada({
    tool: passo.tool,
    argumentos: passo.argumentos,
    consultaIa: passo.consulta_ia,
    consultaApp: passo.consulta_app,
  });
  return (
    <div className="busca-passo-bloco" role="group" aria-labelledby={rotuloId}>
      <span className="busca-passo-rotulo" id={rotuloId}>
        Consulta
      </span>
      <span className="legenda" id={iaId}>
        O que a IA emitiu
      </span>
      <pre className="busca-passo-codigo" tabIndex={0} role="region" aria-labelledby={iaId}>
        {consulta.ia}
      </pre>
      <span className="legenda" id={appId}>
        O que o app executou
      </span>
      <pre className="busca-passo-codigo" tabIndex={0} role="region" aria-labelledby={appId}>
        {consulta.app ?? textoSemExecucao(executando)}
      </pre>
    </div>
  );
}

/**
 * Botão "Mostrar de novo" (AIE-72): repete na tela do app o que a IA mostrou (destaque na árvore,
 * arquivo aberto, Kanban...). O backend confere de novo; o efeito na tela é a confirmação.
 */
function MostrarDeNovo({ passo }: { passo: PassoAgente }) {
  const [mostrando, setMostrando] = useState(false);
  const [feito, setFeito] = useState(false);

  async function mostrar() {
    const args = argumentosDoPasso(passo);
    if (args === null) {
      avisar("Não consegui repetir: os argumentos deste passo não estão inteiros.", { tipo: "erro" });
      return;
    }
    setMostrando(true);
    setFeito(false);
    try {
      await interfaceMostrar(passo.tool, args);
      setFeito(true);
    } catch (e: unknown) {
      avisar(`Não foi possível mostrar de novo: ${mensagemDeErro(e)}`, { tipo: "erro" });
    } finally {
      setMostrando(false);
    }
  }

  return (
    <div className="busca-passo-acoes">
      <button type="button" className="busca-link-botao busca-passo-repetir" disabled={mostrando} aria-busy={mostrando} onClick={() => void mostrar()}>
        {mostrando ? <LoaderCircle className="icone-sm busca-girando" aria-hidden /> : <Crosshair className="icone-sm" aria-hidden />}
        Mostrar de novo
      </button>
      <span className="so-leitor" role="status">
        {feito ? "Mostrado de novo na tela." : ""}
      </span>
    </div>
  );
}

/**
 * Uma tool que o agente chamou (AIE-61): ícone, nome amigável, resumo dos argumentos, estado e
 * duração numa linha; ao abrir, a consulta (o que a IA emitiu e o que o app executou, AIE-88), os
 * argumentos e o resultado exatos, mascarados e com altura máxima.
 */
export function LinhaPassoAgente({ passo }: { passo: PassoAgente }) {
  const [aberto, setAberto] = useState(false);
  const idCorpo = useId();
  const Icone = ICONES_TOOL[tipoDaTool(passo.tool)];
  const tempo = formatarDuracao(passo.duracao_ms);
  const corte = avisoDeCorte(passo);
  const executando = passo.estado === "executando";

  return (
    <li className={`busca-passo busca-passo-${passo.estado}`}>
      <button
        type="button"
        className="busca-passo-cabecalho"
        aria-expanded={aberto}
        aria-controls={idCorpo}
        onClick={() => setAberto((a) => !a)}
      >
        <span className="busca-passo-estado">
          {executando ? (
            <LoaderCircle className="icone-sm busca-girando" aria-hidden />
          ) : passo.estado === "erro" ? (
            <CircleAlert className="icone-sm" aria-hidden />
          ) : (
            <Check className="icone-sm" aria-hidden />
          )}
          <span className="so-leitor">{executando ? "Em andamento" : passo.estado === "erro" ? "Com erro" : "Concluído"}</span>
        </span>
        <Icone className="icone-sm busca-passo-icone" aria-hidden />
        <span className="busca-passo-nome">{rotuloPasso(passo)}</span>
        {passo.resumo !== "" && (
          <span className="busca-passo-resumo" title={passo.resumo}>
            {passo.resumo}
          </span>
        )}
        {passo.externo && (
          <span className="busca-passo-fora" title="O texto da busca saiu do computador">
            <Send className="icone-sm" aria-hidden />
            Fora do computador
          </span>
        )}
        {tempo !== "" && <span className="busca-passo-tempo">{tempo}</span>}
        <ChevronRight className="icone-sm busca-seta" aria-hidden />
      </button>
      {podeMostrarDeNovo(passo) && <MostrarDeNovo passo={passo} />}
      <Recolhivel id={idCorpo} aberto={aberto}>
        <div className="busca-passo-detalhe">
          <BlocoConsulta passo={passo} executando={executando} />
          <BlocoDoPasso rotulo="Argumentos"texto={passo.argumentos} vazio="(sem argumentos)" />
          <BlocoDoPasso
            rotulo="Resultado"
            texto={passo.resultado}
            vazio={executando ? "Aguardando o resultado..." : "(sem texto)"}
          />
          {corte !== null && <p className="legenda busca-passo-corte">{corte} O resto não é guardado.</p>}
          <p className="legenda busca-passo-mascara">Tokens, senhas e chaves aparecem como [REDACTED].</p>
        </div>
      </Recolhivel>
    </li>
  );
}
