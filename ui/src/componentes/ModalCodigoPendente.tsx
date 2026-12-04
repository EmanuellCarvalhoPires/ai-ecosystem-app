import { useCallback, useEffect, useState } from "react";
import { ModalCodigoRecuperacao } from "./ModalCodigoRecuperacao";
import { confirmarCodigoPendente, lerCodigoPendente } from "./codigoPendente";

/**
 * Rede de segurança: se o app entrar na casca com um código pendente ainda não confirmado,
 * exibe o modal e só confirma a retirada no backend após o usuário confirmar que o guardou.
 */
export function ModalCodigoPendente() {
  const [codigo, setCodigo] = useState<string | null>(null);

  useEffect(() => {
    let ativo = true;
    void lerCodigoPendente().then((c) => {
      if (ativo && c) setCodigo(c);
    });
    return () => {
      ativo = false;
    };
  }, []);

  const fechar = useCallback(() => {
    void confirmarCodigoPendente().catch(() => undefined);
    setCodigo(null);
  }, []);

  if (!codigo) return null;
  return <ModalCodigoRecuperacao codigo={codigo} idTitulo="titulo-codigo-pendente" aoFechar={fechar} />;
}
