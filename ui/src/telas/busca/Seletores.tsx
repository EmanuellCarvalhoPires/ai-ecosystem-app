import { FolderSearch } from "lucide-react";
import { AgentBadge } from "../../componentes/AgentBadge";
import type { Escopo, EstadoBusca, Motor } from "./apiBusca";
import { disponibilidadeMotor, ESCOPOS, infoEscopo, infoMotor, MOTORES } from "./estadoBusca";
import { IconeBuscaIa } from "./IconeBuscaIa";
import { MenuSeletor, type OpcaoMenu } from "./MenuSeletor";

/** Ícone do motor: o da busca para a IA local, o logo oficial para as CLIs. */
function IconeMotor({ motor }: { motor: Motor }) {
  if (motor === "local") return <IconeBuscaIa className="icone-sm" aria-hidden />;
  return <AgentBadge agente={motor === "claude" ? "claude" : "antigravity"} tamanho={16} decorativo />;
}

/**
 * Onde a busca procura (quatro opções), como menu compacto do compositor. O botão mostra o escopo
 * atual e a explicação dele fica no tooltip; a lista explica cada opção.
 */
export function SeletorEscopo({
  escopo,
  aoMudar,
  desabilitado,
}: {
  escopo: Escopo;
  aoMudar: (escopo: Escopo) => void;
  desabilitado?: boolean;
}) {
  const info = infoEscopo(escopo);
  const opcoes: OpcaoMenu<Escopo>[] = ESCOPOS.map((e) => ({ id: e.id, rotulo: e.rotulo, descricao: e.explicacao }));
  return (
    <MenuSeletor
      rotuloAcessivel="Onde buscar"
      valor={escopo}
      opcoes={opcoes}
      aoMudar={aoMudar}
      desabilitado={desabilitado}
      icone={<FolderSearch className="icone-sm" aria-hidden />}
      textoBotao={info.rotuloCurto}
      dica={info.explicacao}
    />
  );
}

/** Quem responde: IA local, Claude Code ou Antigravity. O que não está instalado fica desabilitado com o motivo. */
export function SeletorMotor({
  motor,
  estado,
  aoMudar,
  desabilitado,
}: {
  motor: Motor;
  estado: EstadoBusca;
  aoMudar: (motor: Motor) => void;
  desabilitado?: boolean;
}) {
  const opcoes: OpcaoMenu<Motor>[] = MOTORES.map((m) => {
    const disp = disponibilidadeMotor(m.id, estado);
    // A IA local continua escolhível sem modelo: o chat mostra a instalação.
    const bloqueado = !disp.disponivel && m.id !== "local";
    return {
      id: m.id,
      rotulo: m.rotulo,
      descricao: m.explicacao,
      desabilitada: bloqueado,
      motivo: bloqueado ? disp.motivo : null,
      icone: <IconeMotor motor={m.id} />,
    };
  });
  const info = infoMotor(motor);
  return (
    <MenuSeletor
      rotuloAcessivel="Quem responde"
      valor={motor}
      opcoes={opcoes}
      aoMudar={aoMudar}
      desabilitado={desabilitado}
      icone={<IconeMotor motor={motor} />}
      textoBotao={info.rotulo}
      dica={info.explicacao}
    />
  );
}
