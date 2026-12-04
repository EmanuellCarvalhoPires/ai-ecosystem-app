import { useEffect, useState } from "react";
import { AlertCircle, CheckCircle2, Info, Loader2, TriangleAlert, X } from "lucide-react";
import { inscrever, lerAvisos, remover, type Aviso, type TipoAviso } from "./avisos";

function IconeDoAviso({ tipo }: { tipo: TipoAviso }) {
  switch (tipo) {
    case "sucesso":
      return <CheckCircle2 className="icone-md" strokeWidth={1.75} aria-hidden />;
    case "aviso":
      return <TriangleAlert className="icone-md" strokeWidth={1.75} aria-hidden />;
    case "erro":
      return <AlertCircle className="icone-md" strokeWidth={1.75} aria-hidden />;
    case "progresso":
      return <Loader2 className="icone-md aviso-girando" strokeWidth={1.75} aria-hidden />;
    default:
      return <Info className="icone-md" strokeWidth={1.75} aria-hidden />;
  }
}

/** Container fixo no canto inferior que exibe os avisos enfileirados pela interface. */
export function ContainerAvisos() {
  const [lista, setLista] = useState<readonly Aviso[]>(() => lerAvisos());

  useEffect(() => {
    setLista(lerAvisos());
    return inscrever(() => setLista(lerAvisos()));
  }, []);

  return (
    <div className="container-avisos" role="status" aria-live="polite" aria-relevant="additions text">
      {lista.map((aviso) => (
        <div key={aviso.id} className={`aviso-item aviso-item-${aviso.tipo}`}>
          <span className="aviso-icone">
            <IconeDoAviso tipo={aviso.tipo} />
          </span>
          <div className="aviso-conteudo">
            <p className="aviso-texto">{aviso.texto}</p>
            {aviso.progresso !== undefined && (
              <div className="aviso-progresso" aria-hidden>
                <span className="aviso-progresso-barra" style={{ width: `${aviso.progresso}%` }} />
              </div>
            )}
          </div>
          <button
            type="button"
            className="aviso-fechar"
            aria-label="Fechar aviso"
            title="Fechar aviso"
            onClick={() => remover(aviso.id)}
          >
            <X className="icone-sm" strokeWidth={1.75} aria-hidden />
          </button>
        </div>
      ))}
    </div>
  );
}
