// Lista de agrupamentos para o painel lateral: carrega ao montar, ao mudar o estado do app (o
// cofre travou, destravou ou um agrupamento mudou) e ao voltar o foco para a janela. Só traz
// nomes, rótulos, sensibilidade e o valor dos campos visíveis, nunca segredos.
import { useCallback, useEffect, useState } from "react";
import { aoMudarEstado, mensagemDeErro } from "../../api";
import { listarAgrupamentos, type AgrupamentoResumo } from "../../telas/segredos/apiAgrupamentos";

export type CargaAgrupamentos =
  | { tipo: "carregando" }
  | { tipo: "travado" }
  | { tipo: "erro"; mensagem: string }
  | { tipo: "pronta"; lista: AgrupamentoResumo[] };

/** Diz se a mensagem de erro do backend é a do cofre travado. */
export function erroEhCofreTravado(mensagem: string): boolean {
  return /travad|destrav|bloquead/i.test(mensagem);
}

export function useAgrupamentos(): { carga: CargaAgrupamentos; recarregar: () => void } {
  const [carga, setCarga] = useState<CargaAgrupamentos>({ tipo: "carregando" });
  const [versao, setVersao] = useState(0);
  const recarregar = useCallback(() => setVersao((v) => v + 1), []);

  useEffect(() => {
    let vivo = true;
    listarAgrupamentos()
      .then((lista) => {
        if (vivo) setCarga({ tipo: "pronta", lista });
      })
      .catch((erro: unknown) => {
        if (!vivo) return;
        const mensagem = mensagemDeErro(erro);
        setCarga(erroEhCofreTravado(mensagem) ? { tipo: "travado" } : { tipo: "erro", mensagem });
      });
    return () => {
      vivo = false;
    };
  }, [versao]);

  useEffect(() => {
    let parar: (() => void) | null = null;
    let vivo = true;
    aoMudarEstado(() => recarregar())
      .then((p) => {
        if (vivo) parar = p;
        else p();
      })
      .catch(() => undefined);
    const aoFocar = () => recarregar();
    window.addEventListener("focus", aoFocar);
    return () => {
      vivo = false;
      parar?.();
      window.removeEventListener("focus", aoFocar);
    };
  }, [recarregar]);

  return { carga, recarregar };
}
