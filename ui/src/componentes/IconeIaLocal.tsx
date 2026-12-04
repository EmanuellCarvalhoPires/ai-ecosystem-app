/**
 * Ícone próprio da IA local (AIE-71): chip hexagonal com pinos laterais e um núcleo no centro, na
 * grade 24x24 com traço 1,75 e pontas arredondadas, em `currentColor`. É o desenho aprovado de
 * Design/Protótipos/ia-local-icone.svg; substitui o `cpu` do Lucide no selo da IA local.
 */
export function IconeIaLocal({ size = 24, className }: { size?: number; className?: string }) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.75}
      strokeLinecap="round"
      strokeLinejoin="round"
      className={className}
      aria-hidden
      focusable="false"
    >
      <path d="M12 2.5L20.2 7.25V16.75L12 21.5L3.8 16.75V7.25Z" />
      <path d="M3.8 12H1.6" />
      <path d="M20.2 12H22.4" />
      <circle cx="12" cy="12" r="2.5" />
    </svg>
  );
}
