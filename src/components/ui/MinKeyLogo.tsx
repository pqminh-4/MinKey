import { useId } from "react";

interface MinKeyLogoProps {
  size?: number;
  variant?: "app" | "ai";
  className?: string;
}

/**
 * MinKey Official Brand Emblem — Frosted Aurora Glass Keycap `M` (by Quốc Minh).
 * Pure geometric vector SVG synchronized with the Windows desktop app icon.
 */
export function MinKeyLogo({
  size = 28,
  variant = "app",
  className = "",
}: MinKeyLogoProps) {
  const uid = useId().replace(/:/g, "");
  const bgId = `mk-bg-${uid}`;
  const keyFillId = `mk-key-${uid}`;
  const keyRimId = `mk-rim-${uid}`;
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
        {/* Diagonal Aurora Indigo -> Violet -> Cyber Cyan Squircle Backdrop */}
        <linearGradient
          id={bgId}
          x1="4"
          y1="4"
          x2="60"
          y2="60"
          gradientUnits="userSpaceOnUse"
        >
          <stop offset="0%" stopColor={variant === "ai" ? "#312E81" : "#3730A3"} />
          <stop offset="50%" stopColor={variant === "ai" ? "#6366F1" : "#5B4CF5"} />
          <stop offset="100%" stopColor="#06B6D4" />
        </linearGradient>

        {/* Translucent Frosted Glass Keycap Body */}
        <linearGradient
          id={keyFillId}
          x1="14"
          y1="13"
          x2="50"
          y2="52"
          gradientUnits="userSpaceOnUse"
        >
          <stop offset="0%" stopColor="#FFFFFF" stopOpacity="0.34" />
          <stop offset="48%" stopColor="#C7D2FE" stopOpacity="0.18" />
          <stop offset="100%" stopColor="#67E8F9" stopOpacity="0.26" />
        </linearGradient>

        {/* Specular Glass Rim Highlight */}
        <linearGradient
          id={keyRimId}
          x1="16"
          y1="12"
          x2="48"
          y2="52"
          gradientUnits="userSpaceOnUse"
        >
          <stop offset="0%" stopColor="#FFFFFF" stopOpacity="0.88" />
          <stop offset="45%" stopColor="#E0E7FF" stopOpacity="0.38" />
          <stop offset="100%" stopColor="#A5F3FC" stopOpacity="0.65" />
        </linearGradient>

        {/* Soft Keycap & Letter Elevation Shadow */}
        <filter id={mShadowId} x="-15%" y="-15%" width="130%" height="135%">
          <feDropShadow
            dx="0"
            dy="1.8"
            stdDeviation="1.6"
            floodColor="#0F172A"
            floodOpacity="0.38"
          />
        </filter>
      </defs>

      {/* Outer Aurora Squircle */}
      <rect
        x="2"
        y="2"
        width="60"
        height="60"
        rx="16"
        fill={`url(#${bgId})`}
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

      {/* Sculpted Frosted Glass Keycap Outer Shell */}
      <g filter={`url(#${mShadowId})`}>
        <rect
          x="12"
          y="12"
          width="40"
          height="40"
          rx="10.5"
          fill={`url(#${keyFillId})`}
          stroke={`url(#${keyRimId})`}
          strokeWidth="1.6"
        />

        {/* Inner Keycap Dish Top Highlight */}
        <rect
          x="15.5"
          y="15.5"
          width="33"
          height="33"
          rx="7.5"
          fill="#FFFFFF"
          fillOpacity="0.08"
          stroke="#FFFFFF"
          strokeOpacity="0.32"
          strokeWidth="1"
        />

        {/* Pure-White Rounded Geometric 'M' */}
        <path
          d="M23.5 41.2V23.2C23.5 22.1 24.4 21.4 25.4 21.6C26 21.7 26.5 22.1 26.8 22.7L32 33.4L37.2 22.7C37.5 22.1 38 21.7 38.6 21.6C39.6 21.4 40.5 22.1 40.5 23.2V41.2"
          stroke="#FFFFFF"
          strokeWidth="4.5"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </g>
    </svg>
  );
}
