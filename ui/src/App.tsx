import { useEffect, useState } from "react";
import { EVENTO_ESTADO, lerEstado, mensagemDeErro, type EstadoServico } from "./api";
import { useEventoTauri } from "./estado/armazem";
import { Casca } from "./casca/Casca";
import { BarraTituloJanela } from "./componentes/BarraTituloJanela";
import { ModalCodigoPendente } from "./componentes/ModalCodigoPendente";
import { ConfiguracaoInicial } from "./telas/ConfiguracaoInicial";
import { Destravar } from "./telas/Destravar";
import { ModalPedidoSegredo } from "./telas/ModalPedidoSegredo";
import { deveExibirAssistente } from "./telas/entrada";

export function App() {
  const [estado, setEstado] = useState<EstadoServico | null>(null);
  const [erro, setErro] = useState<string | null>(null);

  useEffect(() => {
    let ativo = true;
    lerEstado()
      .then((e) => {
        if (ativo) setEstado(e);
      })
      .catch((e: unknown) => {
        if (ativo) setErro(mensagemDeErro(e));
      });
    return () => {
      ativo = false;
    };
  }, []);

  useEventoTauri<EstadoServico>(EVENTO_ESTADO, setEstado);

  if (erro) {
    return (
      <div className="tela">
        <BarraTituloJanela />
        <div className="centro">
          <p className="erro" role="alert">
            {erro}
          </p>
        </div>
      </div>
    );
  }

  if (estado === null) {
    return (
      <div className="tela">
        <BarraTituloJanela />
        <div className="centro">
          <p className="legenda">Carregando...</p>
        </div>
      </div>
    );
  }

  if (deveExibirAssistente(estado)) {
    return <ConfiguracaoInicial estadoInicial={estado} aoConcluir={setEstado} />;
  }
  if (!estado.destravado) return <Destravar aoDestravar={setEstado} />;
  return (
    <>
      <Casca estado={estado} aoMudar={setEstado} />
      <ModalPedidoSegredo />
      <ModalCodigoPendente />
    </>
  );
}
