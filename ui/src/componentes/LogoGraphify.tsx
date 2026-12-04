// Marca vetorial exclusiva do Graphify para árvore de arquivos, abas e cabeçalho.
export function LogoGraphify({
  tamanho = 16,
  classe,
}: {
  tamanho?: number;
  classe?: string;
}) {
  return (
    <svg
      width={tamanho}
      height={tamanho}
      viewBox="0 0 20 20"
      fill="none"
      aria-hidden="true"
      className={classe ? `logo-graphify ${classe}` : "logo-graphify"}
    >
      <rect width="20" height="20" rx="5" fill="var(--accent-soft)" />
      <path
        d="M6 6L14 5M6 6L5 14M6 6L14 14M14 5L14 14M5 14L14 14"
        stroke="var(--accent)"
        strokeWidth="1.5"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <circle cx="6" cy="6" r="2.5" fill="var(--accent)" />
      <circle cx="14" cy="5" r="2" fill="var(--accent)" />
      <circle cx="5" cy="14" r="2" fill="var(--accent)" />
      <circle cx="14" cy="14" r="2.5" fill="var(--accent)" />
    </svg>
  );
}
