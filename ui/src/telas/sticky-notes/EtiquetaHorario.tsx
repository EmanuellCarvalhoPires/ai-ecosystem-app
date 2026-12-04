// Etiqueta com o horário do dia de uma tarefa do Foco (ícone Lucide Clock + "15:30"). Não desenha
// nada quando a tarefa não tem horário; o horário é independente do timer.
import { Clock } from "lucide-react";
import { horarioValido } from "./horario";

export function EtiquetaHorario({ horario, classe = "" }: { horario: string | null | undefined; classe?: string }) {
  const valido = horarioValido(horario);
  if (valido === null) return null;
  return (
    <span className={`sn-horario${classe === "" ? "" : ` ${classe}`}`} title={`Horário da tarefa: ${valido}`}>
      <Clock className="icone-sm" strokeWidth={1.75} aria-hidden />
      <time>{valido}</time>
    </span>
  );
}
