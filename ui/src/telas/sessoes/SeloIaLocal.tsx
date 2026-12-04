import { Brain, CircleSlash, TriangleAlert } from "lucide-react";
import { ehLimiteIlimitado, formatarTokens, seloDaLista, type InfoListaIaLocal } from "./iaLocal";
import "./iaLocal.css";

/** Selo de uma sessão da IA local na lista: raciocínio e limite, sem raciocínio ou falha no log. */
export function SeloIaLocalLista({ info }: { info: InfoListaIaLocal }) {
  const selo = seloDaLista(info);
  if (selo === null) return null;
  const Icone = selo.tipo === "raciocinio" ? Brain : selo.tipo === "sem_raciocinio" ? CircleSlash : TriangleAlert;
  const titulo =
    selo.tipo === "raciocinio"
      ? ehLimiteIlimitado(info.raciocinio_limite)
        ? "Raciocínio completo (sem limite)"
        : `Raciocínio de ${formatarTokens(info.raciocinio_limite)} tokens por pergunta`
      : selo.tipo === "sem_raciocinio"
        ? "Este modelo não expõe raciocínio"
        : "Falha ao gravar o log desta conversa";
  return (
    <span className={`sessao-selo-ia sessao-selo-ia-${selo.tipo}`} title={titulo}>
      <Icone size={11} strokeWidth={1.75} aria-hidden />
      {selo.texto}
    </span>
  );
}
