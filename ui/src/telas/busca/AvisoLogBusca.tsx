import { useState } from "react";
import { RotateCcw, TriangleAlert } from "lucide-react";
import { mensagemDeErro } from "../../api";
import { avisar } from "../comum/avisos";
import { iaLocalLogRegravar, type InfoLogBusca } from "./apiBusca";

/**
 * Erro ao gravar o log de uma pergunta da IA local (AIE-71). A resposta apareceu normalmente; só o
 * registro ficou pendente. "Tentar de novo" grava o que faltou.
 */
export function AvisoLogBusca({ log }: { log: InfoLogBusca }) {
  const [info, setInfo] = useState(log);
  const [gravando, setGravando] = useState(false);
  if (info.erro_gravacao === null) return null;

  async function tentarDeNovo() {
    setGravando(true);
    try {
      const novo = await iaLocalLogRegravar(info.id);
      setInfo(novo);
      if (novo.erro_gravacao === null) avisar("Log gravado.", { tipo: "sucesso" });
    } catch (e: unknown) {
      setInfo({ ...info, erro_gravacao: mensagemDeErro(e) });
    } finally {
      setGravando(false);
    }
  }

  return (
    <div className="busca-erro" role="alert">
      <p className="busca-erro-titulo erro">
        <TriangleAlert className="icone-sm" aria-hidden />
        {info.erro_gravacao}
      </p>
      <p className="legenda">
        A resposta apareceu normalmente, mas esta pergunta ficou sem registro. Libere espaço e tente de novo.
      </p>
      <button type="button" className="botao busca-botao-acao" disabled={gravando} onClick={() => void tentarDeNovo()}>
        <RotateCcw className="icone-sm" aria-hidden />
        Tentar de novo
      </button>
    </div>
  );
}
