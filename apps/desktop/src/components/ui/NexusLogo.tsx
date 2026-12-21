interface NexusLogoProps {
  size?: number;
  variant?: "mark" | "badge" | "orb";
  className?: string;
}

// The two halves are 180° rotations around the center of the badge.
const splitN = "M19 19H34.5L58.7 35.4V51.8L34.5 35.4V81H19Z M81 81H65.5L41.3 64.6V48.2L65.5 64.6V19H81Z";

export function NexusLogo({ size = 28, variant = "mark", className }: NexusLogoProps) {
  return (
    <svg
      aria-hidden="true"
      className={`nexus-logo nexus-logo--${variant}${className ? ` ${className}` : ""}`}
      width={size}
      height={size}
      viewBox={variant === "mark" ? "19 19 62 62" : "0 0 100 100"}
      fill="currentColor"
    >
      <path d={splitN} />
    </svg>
  );
}
