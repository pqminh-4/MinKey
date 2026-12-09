import { useId } from "react";

interface MinKeyLogoProps {
  size?: number;
  variant?: "app" | "ai";
  lite?: boolean;
  className?: string;
}

/**
 * MinKey Official Brand Emblem — Sculpted Keycap `M` (by Quốc Minh).
 * Adapts to `--accent` and skips `<feDropShadow>` filter passes in Lite mode.
 */
export function MinKeyLogo({
  size = 28,
  variant = "app",
  lite = false,
  className = "",
}: MinKeyLogoProps) {
  const uid = useId().replace(/:/g, "");
  const bgId = `mk-bg-${uid}`;
  const mShadowId = `mk-sh-${uid}`;

  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 64 64"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      className={`shrink-0 ${className}`}
      aria-label="MinKey Logo"
    >
      <defs>
        {!lite && (
          <>
            <linearGradient
              id={bgId}
              x1="4"
              y1="4"
              x2="60"
              y2="60"
              gradientUnits="userSpaceOnUse"
            >
              <stop offset="0%" stopColor="var(--accent)" />
              <stop
                offset="100%"
                stopColor={variant === "ai" ? "var(--accent-hover)" : "var(--accent-hover)"}
              />
            </linearGradient>
            <filter id={mShadowId} x="-15%" y="-15%" width="130%" height="135%">
              <feDropShadow
                dx="0"
                dy="1.5"
                stdDeviation="1.4"
                floodColor="#090D16"
                floodOpacity="0.32"
              />
            </filter>
          </>
        )}
      </defs>

      {/* Outer Squircle */}
      <rect
        x="2"
        y="2"
        width="60"
        height="60"
        rx="16"
        fill={lite ? "var(--accent)" : `url(#${bgId})`}
      />
      <rect
        x="2.75"
        y="2.75"
        width="58.5"
        height="58.5"
        rx="15.25"
        stroke="#FFFFFF"
        strokeOpacity="0.22"
        strokeWidth="1.5"
      />

      {/* Sculpted Keycap Surface + Monogram M */}
      <g filter={lite ? undefined : `url(#${mShadowId})`}>
        <rect
          x="12"
          y="12"
          width="40"
          height="40"
          rx="10.5"
          fill="#FFFFFF"
          fillOpacity={lite ? "0.18" : "0.20"}
          stroke="#FFFFFF"
          strokeOpacity="0.48"
          strokeWidth="1.5"
        />

        <path
          d="M23.5 41.2V23.2C23.5 22.1 24.4 21.4 25.4 21.6C26 21.7 26.5 22.1 26.8 22.7L32 33.4L37.2 22.7C37.5 22.1 38 21.7 38.6 21.6C39.6 21.4 40.5 22.1 40.5 23.2V41.2"
          stroke="#FFFFFF"
          strokeWidth="4.6"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </g>
    </svg>
  );
}
